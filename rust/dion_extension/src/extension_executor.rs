use std::time::Duration;

use boa_engine::Context as JSContext;
use futures_lite::StreamExt;
use tokio::{
    runtime::Builder,
    sync::{
        mpsc::{UnboundedSender, unbounded_channel},
        oneshot,
    },
    task::LocalSet,
};

use anyhow::{Context, Result};

use crate::js_loop::{JsLoop, LocalBoxFuture};

const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);

#[async_trait::async_trait(?Send)]
pub trait JSExecutor<T> {
    async fn init(&self) -> Result<JSContext>;
    /// Runs beside the other tasks on the same loop.
    async fn handle(&self, value: T, js: &JsLoop<'_>);
}

#[derive(Debug)]
pub struct ThreadedJSContext<T: Send + Sync + 'static> {
    sender: UnboundedSender<T>,
}

impl<T: Send + Sync + 'static> ThreadedJSContext<T> {
    pub(crate) async fn create<E: JSExecutor<T> + Send + Sync + 'static>(
        executor: E,
    ) -> Result<ThreadedJSContext<T>> {
        let (initsend, initresponse) = oneshot::channel();
        let (sender, recv) = unbounded_channel::<T>();
        std::thread::spawn(move || {
            let rt = match Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(err) => {
                    let _ = initsend.send(Err(anyhow::anyhow!("Failed to build runtime: {}", err)));
                    return;
                }
            };
            let local = LocalSet::new();
            let executor = executor;
            local.spawn_local(async move {
                let mut context: JSContext = match executor.init().await {
                    Ok(context) => context,
                    Err(err) => {
                        let _ = initsend.send(Err(err));
                        return;
                    }
                };
                let js = match JsLoop::new(&mut context) {
                    Ok(js) => {
                        let _ = initsend.send(Ok(()));
                        js
                    }
                    Err(err) => {
                        let _ = initsend.send(Err(err));
                        return;
                    }
                };
                let tasks = futures_lite::stream::unfold(recv, async |mut recv| {
                    recv.recv().await.map(|value| (value, recv))
                })
                .map(|value| -> LocalBoxFuture<'_, ()> { executor.handle(value, &js) });
                js.serve(tasks, Some(SHUTDOWN_GRACE)).await;
            });
            rt.block_on(local);
        });
        initresponse
            .await
            .context("Message channel to extension thread failed")?
            .context("Extension failed to startup")?;
        Ok(ThreadedJSContext { sender })
    }

    pub(crate) fn send(&self, value: T) -> Result<()> {
        self.sender.send(value)?;
        Ok(())
    }
}
