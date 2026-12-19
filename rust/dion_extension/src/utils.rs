use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Deref;
use std::rc::Rc;
use std::time::Duration;

use boa_engine::object::builtins::JsPromise;
use boa_engine::{
    Context, JsNativeError, JsResult, JsValue,
    job::{Job, NativeAsyncJob},
};
use boa_gc::GcRefCell;
use tokio::task::JoinHandle;

use boa_engine::Finalize;
use boa_engine::JsData;
use boa_engine::module::{ModuleLoader, ModuleRequest, Referrer};
use boa_engine::{JsError, Module, Trace, js_string};

use anyhow::{Result, anyhow};

pub(crate) fn error_to_reject_value(err: JsError, context: &mut Context) -> JsValue {
    err.into_opaque(context)
        .unwrap_or_else(|err| JsValue::from(js_string!(err.to_string())))
}

#[cfg(not(test))]
pub(crate) const PROMPT_TIMEOUT: Duration = Duration::from_secs(2 * 60);

#[cfg(test)]
pub(crate) const PROMPT_TIMEOUT: Duration = Duration::from_millis(500);

/// Boilerplate shared by the JS modules that need to await Rust async work
/// (permission prompts, file IO, ...) before resolving: enqueues a
/// `NativeAsyncJob` whose future runs `work` with the live
/// `InnerExtension`, then converts the Rust result to a `JsValue` with the
/// context borrowed back, resolving/rejecting the returned promise.
pub(crate) fn enqueue_job<T, WF, F, C>(
    context: &mut Context,
    work: WF,
    convert: C,
) -> JsResult<JsValue>
where
    T: 'static,
    WF: FnOnce(std::sync::Arc<crate::extension::container::InnerExtension>) -> F + 'static,
    F: Future<Output = anyhow::Result<T>> + 'static,
    C: FnOnce(T, &mut Context) -> JsResult<JsValue> + 'static,
{
    let runtime: Option<crate::extension::executor::ExtensionRuntimeDataContainer> =
        context.get_data().cloned();
    let runtime = runtime.ok_or(JsError::from_native(
        JsNativeError::error().with_message("Failed to get runtime data"),
    ))?;
    let Some(inner) = runtime.inner.upgrade() else {
        return Err(JsError::from_native(
            JsNativeError::error().with_message("Runtime container has been dropped"),
        ));
    };
    let (promise, resolve) = JsPromise::new_pending(context);
    let ret = promise.clone();
    context.enqueue_job(<Job>::from(NativeAsyncJob::with_realm(
        async move |context: &RefCell<&mut Context>| {
            let result = work(inner).await;
            let mut guard = context.borrow_mut();
            let ctx: &mut Context = &mut guard;
            match result {
                Ok(value) => match convert(value, ctx) {
                    Ok(val) => resolve.resolve.call(&promise.into(), &[val], ctx)?,
                    Err(err) => resolve.reject.call(
                        &promise.into(),
                        &[error_to_reject_value(err, ctx)],
                        ctx,
                    )?,
                },
                Err(err) => {
                    let err = JsError::from_rust(&*err);
                    resolve
                        .reject
                        .call(&promise.into(), &[error_to_reject_value(err, ctx)], ctx)?
                }
            };
            Ok(JsValue::undefined())
        },
        context.realm().clone(),
    )));
    Ok(ret.into())
}

pub(crate) async fn run_blocking<T, F>(work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|err| anyhow!("Blocking task failed: {err}"))?
}

pub(crate) trait Abortable {
    fn abort(&self);
}

impl<T> Abortable for JoinHandle<T> {
    fn abort(&self) {
        JoinHandle::abort(self);
    }
}

#[derive(Debug)]
pub(crate) struct AbortOnDrop<T: Abortable> {
    handle: T,
}

impl<T: Abortable> AbortOnDrop<T> {
    pub fn new(handle: T) -> Self {
        Self { handle }
    }
}

impl<T: Abortable> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

#[derive(Trace, Finalize, JsData)]
pub struct ReadOnlyUserContextContainer<T> {
    #[unsafe_ignore_trace]
    pub inner: T,
}

impl<T> Default for ReadOnlyUserContextContainer<T>
where
    T: Default,
{
    fn default() -> Self {
        Self {
            inner: Default::default(),
        }
    }
}

impl<T> Clone for ReadOnlyUserContextContainer<T>
where
    T: Clone,
{
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T> Deref for ReadOnlyUserContextContainer<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<T> ReadOnlyUserContextContainer<T> {
    pub fn new(inner: T) -> Self {
        ReadOnlyUserContextContainer { inner }
    }
}

#[derive(Debug)]
pub struct VirtualModuleLoader {
    module_map: GcRefCell<HashMap<String, Module>>,
}

impl VirtualModuleLoader {
    /// Creates a new `SimpleModuleLoader` from a root module path.
    pub fn new() -> JsResult<Self> {
        Ok(Self {
            module_map: GcRefCell::default(),
        })
    }

    /// Inserts a new module onto the module map.
    #[inline]
    pub fn insert(&self, path: String, module: Module) {
        self.module_map.borrow_mut().insert(path, module);
    }

    /// Gets a module from its original path.
    #[inline]
    pub fn get(&self, path: &String) -> Option<Module> {
        self.module_map.borrow().get(path).cloned()
    }
}

impl ModuleLoader for VirtualModuleLoader {
    async fn load_imported_module(
        self: Rc<Self>,
        _referrer: Referrer,
        request: ModuleRequest,
        _context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let specifier = request.specifier();
        let short_path = specifier.to_std_string_escaped();
        if let Some(module) = self.get(&short_path) {
            return Ok(module);
        }
        Err(JsError::from_native(
            JsNativeError::syntax().with_message(format!("no such module `{short_path}`")),
        ))
    }
}

pub trait MapJsResult<T> {
    fn map_anyhow(self) -> Result<T>;
    fn map_anyhow_ctx(self, context: &mut Context) -> Result<T>;
}

impl<T> MapJsResult<T> for JsResult<T> {
    fn map_anyhow_ctx(self, context: &mut Context) -> Result<T> {
        match self {
            Ok(val) => Ok(val),
            Err(jserr) => match jserr.try_native(context) {
                Ok(err) => Err(anyhow!(
                    "Error executing JS[{}]: {}",
                    err.kind(),
                    err.message()
                )),
                Err(err) => Err(anyhow!(
                    "Error executing JS[Failed to get Error - {}]: {}",
                    err,
                    jserr
                )),
            },
        }
    }

    fn map_anyhow(self) -> Result<T> {
        match self {
            Ok(val) => Ok(val),
            Err(jserr) => match jserr.as_native() {
                Some(err) => Err(anyhow!(
                    "Error executing JS[{}]: {}",
                    err.kind(),
                    err.message()
                )),
                None => Err(anyhow!("Error executing JS: {}", jserr)),
            },
        }
    }
}
