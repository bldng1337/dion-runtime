use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::ops::DerefMut;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use anyhow::{Result, anyhow};
use boa_engine::builtins::promise::PromiseState;
use boa_engine::context::time::{JsDuration, JsInstant};
use boa_engine::job::{
    GenericJob, IntervalJob, Job, JobExecutor, NativeAsyncJob, PromiseJob, TimeoutJob,
};
use boa_engine::object::builtins::JsPromise;
use boa_engine::{Context, JsError, JsNativeError, JsResult, JsValue};
use futures_concurrency::future::FutureGroup;
use futures_lite::Stream;
use tokio::sync::Notify;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

pub(crate) type LocalBoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

type Owner = Option<Rc<CancellationToken>>;

fn owned_by(owner: &Owner, task: &Rc<CancellationToken>) -> bool {
    owner.as_ref().is_some_and(|owner| Rc::ptr_eq(owner, task))
}

enum Timer {
    Once(TimeoutJob),
    Interval(IntervalJob),
}

pub struct Queue {
    async_jobs: RefCell<VecDeque<(Owner, NativeAsyncJob)>>,
    promise_jobs: RefCell<VecDeque<(Owner, PromiseJob)>>,
    generic_jobs: RefCell<VecDeque<(Owner, GenericJob)>>,
    timeout_jobs: RefCell<BTreeMap<(JsInstant, u64), (Owner, Timer)>>,
    timer_seq: Cell<u64>,
    current: RefCell<Owner>,
}

impl Queue {
    pub fn new() -> Self {
        Self {
            async_jobs: RefCell::default(),
            promise_jobs: RefCell::default(),
            generic_jobs: RefCell::default(),
            timeout_jobs: RefCell::default(),
            timer_seq: Cell::new(0),
            current: RefCell::default(),
        }
    }

    fn has_runnable_jobs(&self) -> bool {
        !self.promise_jobs.borrow().is_empty()
            || !self.async_jobs.borrow().is_empty()
            || !self.generic_jobs.borrow().is_empty()
    }

    fn current(&self) -> Owner {
        self.current.borrow().clone()
    }

    fn run_as<R>(&self, owner: &Owner, f: impl FnOnce() -> R) -> R {
        let previous = self.current.replace(owner.clone());
        let result = f();
        self.current.replace(previous);
        result
    }

    fn abandon(&self, task: &Rc<CancellationToken>) {
        task.cancel();
        self.async_jobs
            .borrow_mut()
            .retain(|(owner, _)| !owned_by(owner, task));
        self.promise_jobs
            .borrow_mut()
            .retain(|(owner, _)| !owned_by(owner, task));
        self.generic_jobs
            .borrow_mut()
            .retain(|(owner, _)| !owned_by(owner, task));
        self.timeout_jobs
            .borrow_mut()
            .retain(|_, (owner, _)| !owned_by(owner, task));
    }

    fn schedule(&self, deadline: JsInstant, owner: Owner, timer: Timer) {
        let seq = self.timer_seq.get();
        self.timer_seq.set(seq.wrapping_add(1));
        self.timeout_jobs
            .borrow_mut()
            .insert((deadline, seq), (owner, timer));
    }

    fn next_timeout_delay(&self, context: &Context) -> Option<Duration> {
        let timeouts = self.timeout_jobs.borrow();
        let ((deadline, _), _) = timeouts.first_key_value()?;
        let remaining = *deadline - context.clock().now();
        Some(Duration::from_millis(remaining.as_millis()))
    }

    fn drain_timeout_jobs(&self, context: &mut Context) {
        let now = context.clock().now();

        let mut timeouts_borrow = self.timeout_jobs.borrow_mut();
        // `split_off` returns the jobs after (or equal to) the key. So we need to add 1ms to
        // the current time to get the jobs that are due, then swap with the inner timeout
        // tree so that we get the jobs to actually run.
        let jobs_to_keep = timeouts_borrow.split_off(&(now + JsDuration::from_millis(1), 0));
        let jobs_to_run = std::mem::replace(timeouts_borrow.deref_mut(), jobs_to_keep);
        drop(timeouts_borrow);

        for ((_, seq), (owner, timer)) in jobs_to_run {
            match timer {
                Timer::Once(job) => {
                    if job.cancelled() {
                        continue;
                    }
                    if let Err(e) = self.run_as(&owner, || job.call(context)) {
                        log::error!("Uncaught {e}");
                    }
                }
                Timer::Interval(job) => {
                    if job.cancelled() {
                        continue;
                    }
                    if let Err(e) = self.run_as(&owner, || job.call(context)) {
                        log::error!("Uncaught {e}");
                    }
                    if !job.cancelled() {
                        // At least 1ms, so a zero interval cannot re-run within the same drain.
                        let interval = job.interval().as_millis().max(1);
                        let next = context.clock().now() + JsDuration::from_millis(interval);
                        // Keeps the sequence number so the timer stays tied to the point it was created.
                        self.timeout_jobs
                            .borrow_mut()
                            .insert((next, seq), (owner, Timer::Interval(job)));
                    }
                }
            }
        }
    }

    fn drain_jobs(&self, context: &mut Context) {
        // Run the timeout jobs first.
        self.drain_timeout_jobs(context);

        let jobs = std::mem::take(&mut *self.promise_jobs.borrow_mut());
        for (owner, job) in jobs {
            if let Err(e) = self.run_as(&owner, || job.call(context)) {
                log::error!("Uncaught {e}");
            }
        }
        let jobs = std::mem::take(&mut *self.generic_jobs.borrow_mut());
        for (owner, job) in jobs {
            if let Err(e) = self.run_as(&owner, || job.call(context)) {
                log::error!("Uncaught {e}");
            }
        }
    }
}

impl JobExecutor for Queue {
    fn enqueue_job(self: Rc<Self>, job: Job, context: &mut Context) {
        let owner = self.current();
        match job {
            Job::PromiseJob(job) => self.promise_jobs.borrow_mut().push_back((owner, job)),
            Job::AsyncJob(job) => self.async_jobs.borrow_mut().push_back((owner, job)),
            Job::TimeoutJob(t) => {
                let now = context.clock().now();
                self.schedule(now + t.timeout(), owner, Timer::Once(t));
            }
            Job::IntervalJob(t) => {
                let now = context.clock().now();
                self.schedule(now + t.interval(), owner, Timer::Interval(t));
            }
            Job::GenericJob(job) => self.generic_jobs.borrow_mut().push_back((owner, job)),
            Job::FinalizationRegistryCleanupJob(_) => {}
            _ => log::warn!("Dropped an unsupported JS job"),
        }
    }

    fn run_jobs(self: Rc<Self>, context: &mut Context) -> JsResult<()> {
        while !self.promise_jobs.borrow().is_empty() || !self.generic_jobs.borrow().is_empty() {
            self.drain_jobs(context);
        }
        Ok(())
    }
}

struct Scoped<'a, T> {
    queue: &'a Queue,
    owner: Owner,
    future: LocalBoxFuture<'a, T>,
}

impl<T> Future for Scoped<'_, T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<T> {
        let this = self.get_mut();
        this.queue
            .run_as(&this.owner, || this.future.as_mut().poll(cx))
    }
}

enum Step<'a> {
    Task(LocalBoxFuture<'a, ()>),
    Run,
    Stalled,
    Exit,
}

pub(crate) struct JsLoop<'c> {
    context: RefCell<&'c mut Context>,
    queue: Rc<Queue>,
    progress: Notify,
    stalled: Cell<bool>,
}

impl<'c> JsLoop<'c> {
    pub fn new(context: &'c mut Context) -> Result<Self> {
        let queue = context.downcast_job_executor::<Queue>().ok_or(anyhow!(
            "The JS context does not run on the extension queue"
        ))?;
        Ok(Self {
            context: RefCell::new(context),
            queue,
            progress: Notify::new(),
            stalled: Cell::new(false),
        })
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut Context) -> R) -> R {
        let mut context = self.context.borrow_mut();
        f(&mut context)
    }

    pub async fn await_promise(
        &self,
        promise: &JsPromise,
        token: Option<&CancellationToken>,
    ) -> JsResult<JsValue> {
        let task = self.queue.current();
        let settled = async {
            loop {
                let mut progress = pin!(self.progress.notified());
                progress.as_mut().enable();
                match promise.state() {
                    PromiseState::Fulfilled(value) => return Ok(value),
                    PromiseState::Rejected(value) => return Err(JsError::from_opaque(value)),
                    PromiseState::Pending if self.stalled.get() => {
                        return Err(JsError::from_native(JsNativeError::error().with_message(
                            "Promise can never settle: no pending jobs or timers remain",
                        )));
                    }
                    PromiseState::Pending => progress.await,
                }
            }
        };
        let Some(token) = token else {
            return settled.await;
        };
        match token.run_until_cancelled(settled).await {
            Some(result) => result,
            None => {
                if let Some(task) = &task {
                    self.queue.abandon(task);
                }
                Err(JsError::from_native(
                    JsNativeError::error().with_message("Task was cancelled"),
                ))
            }
        }
    }

    pub async fn run<T>(&self, future: impl Future<Output = T>) -> T {
        let output = Cell::new(None);
        let task: LocalBoxFuture<'_, ()> = Box::pin(async {
            output.set(Some(future.await));
        });
        self.serve(futures_lite::stream::once(task), None).await;
        output
            .into_inner()
            .expect("the loop stopped before its only task finished")
    }

    pub async fn serve<'s>(
        &'s self,
        tasks: impl Stream<Item = LocalBoxFuture<'s, ()>>,
        grace: Option<Duration>,
    ) {
        let mut incoming = pin!(tasks);
        let mut open = true;
        let mut running: FutureGroup<Scoped<'s, ()>> = FutureGroup::new();
        let mut jobs: FutureGroup<Scoped<'s, JsResult<JsValue>>> = FutureGroup::new();
        let mut timer = pin!(tokio::time::sleep(Duration::ZERO));
        let mut armed: Option<Instant> = None;
        // A stall is only reported once until something changes: a task may
        // wait on a non-JS future, which reporting it again would spin on.
        let mut stall_reported = false;
        let mut deadline = pin!(tokio::time::sleep(Duration::ZERO));
        loop {
            let queued = std::mem::take(&mut *self.queue.async_jobs.borrow_mut());
            for (owner, job) in queued {
                jobs.insert(self.start_job(owner, job));
            }
            self.queue.drain_jobs(&mut self.context.borrow_mut());
            self.progress.notify_waiters();

            let step = std::future::poll_fn(|cx| {
                while let Poll::Ready(Some(())) = Pin::new(&mut running).poll_next(cx) {}
                // The tasks a stall woke have seen it by now.
                self.stalled.set(false);
                let mut settled_jobs = false;
                while let Poll::Ready(Some(result)) = Pin::new(&mut jobs).poll_next(cx) {
                    settled_jobs = true;
                    if let Err(err) = result {
                        log::error!("Uncaught {err}");
                    }
                }
                if open {
                    match incoming.as_mut().poll_next(cx) {
                        Poll::Ready(Some(task)) => return Poll::Ready(Step::Task(task)),
                        Poll::Ready(None) => {
                            open = false;
                            if let Some(grace) = grace {
                                deadline.as_mut().reset(Instant::now() + grace);
                            }
                        }
                        Poll::Pending => {}
                    }
                }
                if !open
                    && (running.is_empty()
                        || (grace.is_some() && deadline.as_mut().poll(cx).is_ready()))
                {
                    return Poll::Ready(Step::Exit);
                }
                // A finished job may have settled a promise a task awaits
                // without queueing anything.
                if settled_jobs || self.queue.has_runnable_jobs() {
                    stall_reported = false;
                    return Poll::Ready(Step::Run);
                }
                match self.queue.next_timeout_delay(&self.context.borrow()) {
                    Some(Duration::ZERO) => return Poll::Ready(Step::Run),
                    Some(delay) => {
                        // Re-arming on every poll would keep a due timer from
                        // ever firing.
                        let due = Instant::now() + delay;
                        if armed.is_none_or(|armed: Instant| due < armed) {
                            timer.as_mut().reset(due);
                            armed = Some(due);
                        }
                        if timer.as_mut().poll(cx).is_ready() {
                            armed = None;
                            return Poll::Ready(Step::Run);
                        }
                    }
                    None if !running.is_empty() && jobs.is_empty() && !stall_reported => {
                        stall_reported = true;
                        return Poll::Ready(Step::Stalled);
                    }
                    None => {}
                }
                Poll::Pending
            })
            .await;

            match step {
                Step::Task(task) => {
                    stall_reported = false;
                    running.insert(Scoped {
                        queue: &self.queue,
                        owner: Some(Rc::new(CancellationToken::new())),
                        future: task,
                    });
                }
                // Lets the other work on this thread (timers, wakes the
                // runtime deferred) in between.
                Step::Run => tokio::task::yield_now().await,
                Step::Stalled => self.stalled.set(true),
                Step::Exit => break,
            }
        }
    }

    fn start_job<'s>(&'s self, owner: Owner, job: NativeAsyncJob) -> Scoped<'s, JsResult<JsValue>> {
        let job = job.call(&self.context);
        let future: LocalBoxFuture<'s, JsResult<JsValue>> = match owner.clone() {
            Some(task) => Box::pin(async move {
                task.run_until_cancelled(job)
                    .await
                    .unwrap_or(Ok(JsValue::undefined()))
            }),
            None => Box::pin(job),
        };
        Scoped {
            queue: &self.queue,
            owner,
            future,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_context() -> Context {
        Context::builder()
            .job_executor(Rc::new(Queue::new()))
            .build()
            .expect("failed to build context")
    }

    fn idle_timer() -> TimeoutJob {
        TimeoutJob::from_duration(
            |_: &mut Context| Ok(JsValue::undefined()),
            Duration::from_secs(60),
        )
    }

    fn cancel_after(after: Duration) -> CancellationToken {
        let token = CancellationToken::new();
        let canceller = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(after).await;
            canceller.cancel();
        });
        token
    }

    #[tokio::test]
    async fn never_settling_promise_is_an_error() {
        let mut context = test_context();
        let js = JsLoop::new(&mut context).unwrap();
        let (promise, _resolvers) = js.with(JsPromise::new_pending);

        let err = js.run(js.await_promise(&promise, None)).await.unwrap_err();

        assert!(err.to_string().contains("never settle"), "{err}");
    }

    #[tokio::test]
    async fn pending_promise_waits_for_its_timer() {
        let mut context = test_context();
        let js = JsLoop::new(&mut context).unwrap();
        let (promise, resolvers) = js.with(JsPromise::new_pending);

        let value = js
            .run(async {
                js.with(|context| {
                    context.enqueue_job(
                        TimeoutJob::from_duration(
                            move |context: &mut Context| {
                                resolvers.resolve.call(
                                    &JsValue::undefined(),
                                    &[JsValue::from(7)],
                                    context,
                                )
                            },
                            Duration::from_millis(10),
                        )
                        .into(),
                    );
                });
                js.await_promise(&promise, None).await
            })
            .await
            .unwrap();

        assert_eq!(value.as_number(), Some(7.0));
    }

    #[tokio::test]
    async fn cancelling_abandons_in_flight_jobs() {
        let mut context = test_context();
        let js = JsLoop::new(&mut context).unwrap();
        let (promise, _resolvers) = js.with(JsPromise::new_pending);
        let dropped = Rc::new(Cell::new(false));
        struct Flag(Rc<Cell<bool>>);
        impl Drop for Flag {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }
        let flag = Flag(dropped.clone());
        let token = cancel_after(Duration::from_millis(10));
        let (later, resolve_later) = js.with(JsPromise::new_pending);

        let (err, dropped_while_running) = js
            .run(async {
                js.with(|context| {
                    context.enqueue_job(
                        NativeAsyncJob::new(async move |_context: &RefCell<&mut Context>| {
                            let _flag = flag;
                            std::future::pending::<()>().await;
                            Ok(JsValue::undefined())
                        })
                        .into(),
                    );
                });
                let err = js.await_promise(&promise, Some(&token)).await.unwrap_err();
                // Keeps the loop going for a while after the cancel.
                js.with(|context| {
                    context.enqueue_job(
                        TimeoutJob::from_duration(
                            move |context: &mut Context| {
                                resolve_later
                                    .resolve
                                    .call(&JsValue::undefined(), &[], context)
                            },
                            Duration::from_millis(20),
                        )
                        .into(),
                    );
                });
                js.await_promise(&later, None).await.unwrap();
                (err, dropped.get())
            })
            .await;

        assert!(err.to_string().contains("cancelled"), "{err}");
        assert!(
            dropped_while_running,
            "the cancelled task's job kept running"
        );
        assert!(!js.queue.has_runnable_jobs());
    }

    #[tokio::test]
    async fn cancelling_keeps_the_timers_of_others() {
        let mut context = test_context();
        let js = JsLoop::new(&mut context).unwrap();
        js.with(|context| context.enqueue_job(idle_timer().into()));
        let (promise, _resolvers) = js.with(JsPromise::new_pending);
        let token = cancel_after(Duration::from_millis(50));

        js.run(async {
            js.with(|context| {
                // Fires inside the task and sets a timer of its own.
                context.enqueue_job(
                    TimeoutJob::from_duration(
                        |context: &mut Context| {
                            context.enqueue_job(idle_timer().into());
                            Ok(JsValue::undefined())
                        },
                        Duration::from_millis(1),
                    )
                    .into(),
                );
            });
            js.await_promise(&promise, Some(&token)).await.unwrap_err();
        })
        .await;

        let timers = js.queue.timeout_jobs.borrow();
        assert_eq!(timers.len(), 1);
        assert!(timers.values().all(|(owner, _)| owner.is_none()));
    }

    #[tokio::test]
    async fn in_flight_jobs_are_only_polled_when_woken() {
        let mut context = test_context();
        let js = JsLoop::new(&mut context).unwrap();
        let polls = Rc::new(Cell::new(0u32));
        let counter = polls.clone();
        let (promise, resolvers) = js.with(JsPromise::new_pending);

        js.run(async {
            js.with(|context| {
                context.enqueue_job(
                    NativeAsyncJob::new(async move |context: &RefCell<&mut Context>| {
                        let mut sleep =
                            std::pin::pin!(tokio::time::sleep(Duration::from_millis(50)));
                        std::future::poll_fn(|cx| {
                            counter.set(counter.get() + 1);
                            sleep.as_mut().poll(cx)
                        })
                        .await;
                        resolvers.resolve.call(
                            &JsValue::undefined(),
                            &[],
                            &mut context.borrow_mut(),
                        )
                    })
                    .into(),
                );
            });
            js.await_promise(&promise, None).await.unwrap();
        })
        .await;

        assert!(polls.get() <= 3, "polled {} times", polls.get());
    }

    #[tokio::test]
    async fn tasks_run_beside_each_other() {
        let mut context = test_context();
        let js = JsLoop::new(&mut context).unwrap();
        let (gate, open_gate) = js.with(JsPromise::new_pending);
        let order = RefCell::new(Vec::new());
        // The first task waits for a host reply that only comes once the
        // second one ran, like a host call that calls back into the
        // extension.
        let (reply, answer) = tokio::sync::oneshot::channel::<()>();
        let first: LocalBoxFuture<'_, ()> = Box::pin(async {
            js.with(|context| {
                context.enqueue_job(
                    NativeAsyncJob::new(async move |context: &RefCell<&mut Context>| {
                        let _ = answer.await;
                        open_gate.resolve.call(
                            &JsValue::undefined(),
                            &[],
                            &mut context.borrow_mut(),
                        )
                    })
                    .into(),
                );
            });
            js.await_promise(&gate, None).await.unwrap();
            order.borrow_mut().push("first");
        });
        let second: LocalBoxFuture<'_, ()> = Box::pin(async {
            order.borrow_mut().push("second");
            let _ = reply.send(());
        });

        js.serve(futures_lite::stream::iter([first, second]), None)
            .await;

        assert_eq!(*order.borrow(), ["second", "first"]);
    }

    #[tokio::test]
    async fn a_task_waiting_outside_js_is_not_spun_on() {
        let mut context = test_context();
        let js = JsLoop::new(&mut context).unwrap();

        tokio::time::timeout(
            Duration::from_secs(5),
            js.run(async {
                tokio::task::yield_now().await;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }),
        )
        .await
        .expect("the loop starved the task it was waiting for");
    }

    #[tokio::test]
    async fn a_closed_loop_gives_running_tasks_only_the_grace() {
        let mut context = test_context();
        let js = JsLoop::new(&mut context).unwrap();
        let (promise, _resolvers) = js.with(JsPromise::new_pending);
        let task: LocalBoxFuture<'_, ()> = Box::pin(async {
            js.with(|context| context.enqueue_job(idle_timer().into()));
            let _ = js.await_promise(&promise, None).await;
        });

        tokio::time::timeout(
            Duration::from_secs(5),
            js.serve(
                futures_lite::stream::once(task),
                Some(Duration::from_millis(20)),
            ),
        )
        .await
        .expect("the loop kept waiting for a task that never finishes");
    }
}
