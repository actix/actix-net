use std::{
    cell::Cell,
    future::Future,
    io, mem,
    num::NonZeroUsize,
    panic::AssertUnwindSafe,
    pin::Pin,
    rc::Rc,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
    task::{Context, Poll, Waker},
    time::Duration,
};

use actix_rt::{
    spawn,
    time::{sleep, Sleep},
    Arbiter, ArbiterHandle, System,
};
use futures_core::{future::LocalBoxFuture, ready};
use futures_util::FutureExt as _;
use tokio::{
    runtime::{Builder, LocalOptions},
    sync::{
        mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender},
        oneshot,
    },
};
use tracing::{error, info, trace};

use crate::{
    service::{BoxedServerService, InternalServiceFactory},
    socket::MioStream,
    waker_queue::{WakerInterest, WakerQueue},
};

// Based on the default maximum blocking thread count of a Tokio runtime.
const DEFAULT_BLOCKING_THREAD_BUDGET: usize = 512;

const MAX_RESTARTS_PER_POLL: usize = 8;

/// Stop worker message. Returns `true` on successful graceful shutdown
/// and `false` if some connections still alive when shutdown execute.
pub(crate) struct Stop {
    graceful: bool,
    tx: oneshot::Sender<bool>,
}

#[derive(Debug)]
pub(crate) struct Conn {
    pub io: MioStream,
    pub token: usize,
}

/// Create accept and server worker handles.
fn handle_pair(
    idx: usize,
    conn_tx: UnboundedSender<Conn>,
    stop_tx: UnboundedSender<Stop>,
    counter: Counter,
) -> (WorkerHandleAccept, WorkerHandleServer) {
    let accept = WorkerHandleAccept {
        idx,
        conn_tx,
        counter,
    };

    let server = WorkerHandleServer { idx, stop_tx };

    (accept, server)
}

/// Shared connection counter for the accept thread and one server worker.
///
/// The accept thread increments the counter before it sends a connection to the worker. The worker
/// decrements the counter when the connection's guard is dropped. A failed send reverses its
/// increment.
///
/// # Worker Availability From The Accept Thread's Perspective
///
/// The accept thread has access to each worker's counter through [`WorkerHandleAccept`], but uses
/// its cached [`Availability`] flags to choose a worker. Before it sends a connection, it increments
/// that worker's counter. If the increment reaches the connection limit, it marks the worker
/// unavailable and stops sending it connections until the worker reports that capacity is available.
///
/// # Restoring Worker Availability
///
/// When the connection count drops below the limit, the worker queues a `WorkerAvailable`
/// notification in `WakerQueue` and wakes the accept thread through `mio::Waker`. The accept thread
/// updates its cached availability flag and resumes accepting connections unless the server is
/// paused. Further decrements below the limit do not need to wake the accept thread.
///
/// [`Availability`]: crate::availability::Availability
#[derive(Clone)]
pub(crate) struct Counter {
    counter: Arc<AtomicUsize>,

    /// The connection limit.
    limit: usize,
}

impl Counter {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            counter: Arc::new(AtomicUsize::new(0)),
            limit,
        }
    }

    /// Increments the counter by one.
    ///
    /// Returns true if capacity remains after this increment.
    #[inline(always)]
    pub(crate) fn inc(&self) -> bool {
        let prev = self.counter.fetch_add(1, Ordering::Relaxed);

        prev + 1 < self.limit
    }

    /// Decrements the counter and returns the previous connection count.
    #[inline(always)]
    pub(crate) fn dec(&self) -> usize {
        self.counter.fetch_sub(1, Ordering::Relaxed)
    }

    /// Returns number of connections currently being handled.
    pub(crate) fn total(&self) -> usize {
        self.counter.load(Ordering::Relaxed)
    }
}

struct WorkerCounter {
    idx: usize,
    waker_queue: WakerQueue,
    counter: Counter,
    shutdown_waker: Cell<Option<Waker>>,
}

impl WorkerCounter {
    fn new(idx: usize, waker_queue: WakerQueue, counter: Counter) -> Rc<Self> {
        Rc::new(Self {
            idx,
            waker_queue,
            counter,
            shutdown_waker: Cell::new(None),
        })
    }

    #[inline(always)]
    fn guard(self: &Rc<Self>) -> WorkerCounterGuard {
        WorkerCounterGuard(self.clone())
    }

    fn release(&self) {
        let prev = self.counter.dec();

        if prev == self.counter.limit {
            self.waker_queue
                .wake(WakerInterest::WorkerAvailable(self.idx));
        }

        if prev == 1 {
            if let Some(waker) = self.shutdown_waker.take() {
                waker.wake();
            }
        }
    }

    fn total(&self) -> usize {
        self.counter.total()
    }

    fn poll_drained(&self, cx: &Context<'_>) -> Poll<()> {
        if self.total() == 0 {
            return Poll::Ready(());
        }

        // Only this worker drops guards, so none can drop between the check and registration.
        self.shutdown_waker.set(Some(cx.waker().clone()));
        Poll::Pending
    }
}

pub(crate) struct WorkerCounterGuard(Rc<WorkerCounter>);

impl Drop for WorkerCounterGuard {
    fn drop(&mut self) {
        self.0.release();
    }
}

/// Handle to worker that can send connection message to worker and share the availability of worker
/// to other threads.
///
/// Held by [Accept](crate::accept::Accept).
pub(crate) struct WorkerHandleAccept {
    idx: usize,
    conn_tx: UnboundedSender<Conn>,
    counter: Counter,
}

impl WorkerHandleAccept {
    #[inline(always)]
    pub(crate) fn idx(&self) -> usize {
        self.idx
    }

    #[inline(always)]
    pub(crate) fn send(&self, conn: Conn) -> Result<bool, Conn> {
        // Sending wakes the worker, which can process the connection or check its count for
        // shutdown before this thread resumes. Count the connection before making it visible.
        let available = self.counter.inc();

        match self.conn_tx.send(conn) {
            Ok(()) => Ok(available),
            Err(msg) => {
                self.counter.dec();
                Err(msg.0)
            }
        }
    }
}

/// Handle to worker than can send stop message to worker.
///
/// Held by [ServerBuilder](crate::builder::ServerBuilder).
#[derive(Debug)]
pub(crate) struct WorkerHandleServer {
    pub(crate) idx: usize,
    stop_tx: UnboundedSender<Stop>,
}

impl WorkerHandleServer {
    pub(crate) fn stop(&self, graceful: bool) -> oneshot::Receiver<bool> {
        let (tx, rx) = oneshot::channel();
        let _ = self.stop_tx.send(Stop { graceful, tx });
        rx
    }
}

/// Service worker.
///
/// Worker accepts Socket objects via unbounded channel and starts stream processing.
pub(crate) struct ServerWorker {
    // UnboundedReceiver<Conn> should always be the first field.
    // It must be dropped as soon as ServerWorker dropping.
    conn_rx: UnboundedReceiver<Conn>,
    stop_rx: UnboundedReceiver<Stop>,
    counter: Rc<WorkerCounter>,
    services: Box<[WorkerService]>,
    factories: Box<[Box<dyn InternalServiceFactory>]>,
    state: WorkerState,
    shutdown_timeout: Duration,
}

struct WorkerService {
    factory_idx: usize,
    status: WorkerServiceStatus,
    service: BoxedServerService,
}

impl WorkerService {
    fn created(&mut self, service: BoxedServerService) {
        self.service = service;
        self.status = WorkerServiceStatus::Unavailable;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum WorkerServiceStatus {
    Available,
    #[default]
    Unavailable,
    Failed,
    Restarting,
    Stopping,
    Stopped,
}

/// Config for worker behavior passed down from server builder.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ServerWorkerConfig {
    shutdown_timeout: Duration,
    max_blocking_threads: usize,
    max_concurrent_connections: usize,
}

impl Default for ServerWorkerConfig {
    fn default() -> Self {
        let parallelism = std::thread::available_parallelism().map_or(2, NonZeroUsize::get);

        let max_blocking_threads = std::cmp::max(DEFAULT_BLOCKING_THREAD_BUDGET / parallelism, 1);

        Self {
            shutdown_timeout: Duration::from_secs(30),
            max_blocking_threads,
            max_concurrent_connections: 25600,
        }
    }
}

impl ServerWorkerConfig {
    pub(crate) fn max_blocking_threads(&mut self, num: usize) {
        self.max_blocking_threads = num;
    }

    pub(crate) fn max_concurrent_connections(&mut self, num: usize) {
        self.max_concurrent_connections = num;
    }

    pub(crate) fn shutdown_timeout(&mut self, dur: Duration) {
        self.shutdown_timeout = dur;
    }
}

impl ServerWorker {
    /// Starts a worker and waits for its services to be created.
    pub(crate) fn start(
        idx: usize,
        factories: Vec<Box<dyn InternalServiceFactory>>,
        waker_queue: WakerQueue,
        config: ServerWorkerConfig,
    ) -> io::Result<(WorkerHandleAccept, WorkerHandleServer)> {
        let (startup_tx, startup_rx) = mpsc::channel();
        let handles = Self::spawn(idx, factories, waker_queue, config, startup_tx);

        match startup_rx.recv() {
            Ok((_, res)) => res.map(|()| handles),
            // the worker exited without reporting, e.g. its thread panicked during startup
            Err(_) => Err(io::Error::other(format!(
                "Worker {idx} exited during startup"
            ))),
        }
    }

    /// Starts a worker without waiting for its services to be created, so several workers can
    /// create their services in parallel.
    ///
    /// The worker reports its startup outcome on `startup_tx`, tagged with its index. A worker
    /// that cannot deliver a success report stops and drops its services. A stop request received
    /// before the services are created cancels the creation and stops the worker.
    pub(crate) fn spawn(
        idx: usize,
        factories: Vec<Box<dyn InternalServiceFactory>>,
        waker_queue: WakerQueue,
        config: ServerWorkerConfig,
        startup_tx: mpsc::Sender<(usize, io::Result<()>)>,
    ) -> (WorkerHandleAccept, WorkerHandleServer) {
        trace!("starting server worker {}", idx);

        let (tx1, conn_rx) = unbounded_channel();
        let (tx2, mut stop_rx) = unbounded_channel();

        let counter = Counter::new(config.max_concurrent_connections);
        let pair = handle_pair(idx, tx1, tx2, counter.clone());

        // get actix system context if it is set
        let actix_system = System::try_current();

        // get tokio runtime handle if it is set
        let tokio_handle = tokio::runtime::Handle::try_current().ok();

        // every worker runs in it's own thread and tokio runtime.
        // use a custom tokio runtime builder to change the settings of runtime.

        match (actix_system, tokio_handle) {
            (None, None) => {
                panic!("No runtime detected. Start a Tokio (or Actix) runtime.");
            }

            // no actix system
            (None, Some(_)) => {
                std::thread::Builder::new()
                    .name(format!("actix-server worker {idx}"))
                    .spawn(move || {
                        let (worker_stopped_tx, worker_stopped_rx) = oneshot::channel();

                        let rt = Builder::new_current_thread()
                            .enable_all()
                            .max_blocking_threads(config.max_blocking_threads)
                            .build_local(LocalOptions::default())
                            .unwrap();

                        // create services using the worker's local runtime
                        let services = match rt.block_on(create_services(&factories, &mut stop_rx))
                        {
                            // a stop request cancelled startup
                            None => return,

                            Some(Ok(services)) => services,

                            Some(Err(err)) => {
                                let _ = startup_tx.send((idx, Err(err)));
                                return;
                            }
                        };

                        // when the success report cannot be delivered, startup was abandoned;
                        // exit and drop the services instead of serving
                        if startup_tx.send((idx, Ok(()))).is_err() {
                            return;
                        }

                        // release the report channel, so waiting on a worker that dies without
                        // reporting is not extended by this worker's lifetime
                        drop(startup_tx);

                        let worker_services = wrap_worker_services(services);

                        let worker_fut = async move {
                            // spawn to make sure ServerWorker runs as non boxed future.
                            spawn(async move {
                                ServerWorker {
                                    conn_rx,
                                    stop_rx,
                                    services: worker_services.into_boxed_slice(),
                                    counter: WorkerCounter::new(idx, waker_queue, counter),
                                    factories: factories.into_boxed_slice(),
                                    state: WorkerState::default(),
                                    shutdown_timeout: config.shutdown_timeout,
                                }
                                .await;

                                // wake up outermost task waiting for shutdown
                                worker_stopped_tx.send(()).unwrap();
                            });

                            worker_stopped_rx.await.unwrap();
                        };

                        rt.block_on(worker_fut);
                    })
                    .expect("Cannot spawn server worker thread");
            }

            // with actix system
            (Some(_sys), _) => {
                let arbiter = {
                    Arbiter::with_tokio_rt(move || {
                        tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .max_blocking_threads(config.max_blocking_threads)
                            .build()
                            .unwrap()
                    })
                };

                arbiter.spawn(async move {
                    // spawn_local to run !Send future tasks.
                    spawn(async move {
                        let services = match create_services(&factories, &mut stop_rx).await {
                            // a stop request cancelled startup
                            None => {
                                Arbiter::current().stop();
                                return;
                            }

                            Some(Ok(services)) => services,

                            Some(Err(err)) => {
                                Arbiter::current().stop();
                                let _ = startup_tx.send((idx, Err(err)));
                                return;
                            }
                        };

                        // when the success report cannot be delivered, startup was abandoned;
                        // exit and drop the services instead of serving
                        if startup_tx.send((idx, Ok(()))).is_err() {
                            Arbiter::current().stop();
                            return;
                        }

                        // release the report channel, so waiting on a worker that dies without
                        // reporting is not extended by this worker's lifetime
                        drop(startup_tx);

                        let worker_services = wrap_worker_services(services);

                        // spawn to make sure ServerWorker runs as non boxed future.
                        spawn(ServerWorker {
                            conn_rx,
                            stop_rx,
                            services: worker_services.into_boxed_slice(),
                            counter: WorkerCounter::new(idx, waker_queue, counter),
                            factories: factories.into_boxed_slice(),
                            state: Default::default(),
                            shutdown_timeout: config.shutdown_timeout,
                        });
                    });
                });
            }
        };

        pair
    }

    fn restart_service(&mut self, idx: usize, factory_id: usize) {
        let factory = &self.factories[factory_id];
        trace!("Service {:?} failed, restarting", factory.name(idx));
        self.services[idx].status = WorkerServiceStatus::Restarting;
        self.state = WorkerState::Restarting(Restart {
            factory_id,
            token: idx,
            fut: factory.create(),
        });
    }

    fn shutdown(&mut self, force: bool) {
        self.services
            .iter_mut()
            .filter(|srv| srv.status == WorkerServiceStatus::Available)
            .for_each(|srv| {
                srv.status = if force {
                    WorkerServiceStatus::Stopped
                } else {
                    WorkerServiceStatus::Stopping
                };
            });
    }

    fn check_readiness(&mut self, cx: &mut Context<'_>) -> Result<bool, (usize, usize)> {
        let mut ready = true;
        for (idx, srv) in self.services.iter_mut().enumerate() {
            if srv.status == WorkerServiceStatus::Available
                || srv.status == WorkerServiceStatus::Unavailable
            {
                match srv.service.poll_ready(cx) {
                    Poll::Ready(Ok(_)) => {
                        if srv.status == WorkerServiceStatus::Unavailable {
                            trace!(
                                "service {:?} is available",
                                self.factories[srv.factory_idx].name(idx)
                            );
                            srv.status = WorkerServiceStatus::Available;
                        }
                    }
                    Poll::Pending => {
                        ready = false;

                        if srv.status == WorkerServiceStatus::Available {
                            trace!(
                                "service {:?} is unavailable",
                                self.factories[srv.factory_idx].name(idx)
                            );
                            srv.status = WorkerServiceStatus::Unavailable;
                        }
                    }
                    Poll::Ready(Err(_)) => {
                        error!(
                            "Service {:?} readiness check returned error, restarting",
                            self.factories[srv.factory_idx].name(idx)
                        );
                        srv.status = WorkerServiceStatus::Failed;
                        return Err((idx, srv.factory_idx));
                    }
                }
            }
        }

        Ok(ready)
    }
}

#[derive(Default)]
enum WorkerState {
    /// At least one worker service is not ready. New connections are not dispatched.
    #[default]
    Unavailable,

    /// All worker services are ready and queued connections are dispatched to them.
    Available,

    /// A failed worker service is being recreated. New connections are not dispatched.
    Restarting(Restart),

    /// The worker is gracefully shutting down. Queued connections are dropped while active
    /// connections are given time to finish.
    Shutdown(Shutdown),
}

struct Restart {
    factory_id: usize,
    token: usize,
    fut: LocalBoxFuture<'static, Result<(usize, BoxedServerService), ()>>,
}

/// State necessary for server shutdown.
struct Shutdown {
    /// Time left for active connections to finish.
    timeout: Pin<Box<Sleep>>,

    /// Notify caller of the shutdown outcome (graceful/force).
    tx: oneshot::Sender<bool>,
}

impl Drop for ServerWorker {
    fn drop(&mut self) {
        Arbiter::try_current().as_ref().map(ArbiterHandle::stop);
    }
}

impl Future for ServerWorker {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let mut restarts = 0;

        loop {
            // Poll again after a graceful stop so dropping the server can force shutdown.
            while let Poll::Ready(Some(Stop { graceful, tx })) = this.stop_rx.poll_recv(cx) {
                let num = this.counter.total();
                if num == 0 {
                    info!("shutting down idle worker");
                    let _ = tx.send(true);
                    return Poll::Ready(());
                } else if graceful {
                    info!("graceful worker shutdown; finishing {} connections", num);
                    this.shutdown(false);

                    this.state = WorkerState::Shutdown(Shutdown {
                        timeout: Box::pin(sleep(this.shutdown_timeout)),
                        tx,
                    });
                } else {
                    info!("force shutdown worker, closing {} connections", num);
                    this.shutdown(true);

                    let _ = tx.send(false);
                    return Poll::Ready(());
                }
            }

            match this.state {
                WorkerState::Unavailable => match this.check_readiness(cx) {
                    Ok(true) => this.state = WorkerState::Available,
                    Ok(false) => return Poll::Pending,
                    Err((token, idx)) => this.restart_service(token, idx),
                },

                WorkerState::Restarting(ref mut restart) => {
                    let factory_id = restart.factory_id;
                    let token = restart.token;

                    let (token_new, service) = ready!(restart.fut.as_mut().poll(cx))
                        .unwrap_or_else(|_| {
                            panic!(
                                "Can not restart {:?} service",
                                this.factories[factory_id].name(token)
                            )
                        });

                    assert_eq!(token, token_new);

                    trace!(
                        "service {:?} has been restarted",
                        this.factories[factory_id].name(token)
                    );

                    this.services[token].created(service);
                    this.state = WorkerState::Unavailable;

                    // An immediate restart can fail readiness again without yielding.
                    restarts += 1;
                    if restarts == MAX_RESTARTS_PER_POLL {
                        cx.waker().wake_by_ref();
                        return Poll::Pending;
                    }
                }

                WorkerState::Shutdown(ref mut shutdown) => {
                    // The accept thread already counted each queued connection.
                    while let Poll::Ready(Some(conn)) = this.conn_rx.poll_recv(cx) {
                        drop(conn);
                        this.counter.release();
                    }

                    let drained = this.counter.poll_drained(cx).is_ready();
                    if !drained {
                        ready!(shutdown.timeout.as_mut().poll(cx));
                    }

                    if let WorkerState::Shutdown(shutdown) = mem::take(&mut this.state) {
                        let _ = shutdown.tx.send(drained);
                    }

                    return Poll::Ready(());
                }

                // actively poll stream and handle worker command
                WorkerState::Available => loop {
                    match this.check_readiness(cx) {
                        Ok(true) => {}
                        Ok(false) => {
                            trace!("worker is unavailable");
                            this.state = WorkerState::Unavailable;
                            return Poll::Pending;
                        }
                        Err((token, idx)) => {
                            this.restart_service(token, idx);
                            break;
                        }
                    }

                    // handle incoming io stream
                    match ready!(this.conn_rx.poll_recv(cx)) {
                        Some(msg) => {
                            let guard = this.counter.guard();
                            let _ = this.services[msg.token]
                                .service
                                .call((guard, msg.io))
                                .into_inner();
                        }
                        None => {
                            // The accept channel can close before the server's stop command reaches
                            // this worker. `stop_rx` was polled above and will wake this worker when
                            // the command arrives.
                            return Poll::Pending;
                        }
                    };
                },
            }
        }
    }
}

/// Creates every service of a starting worker.
///
/// Resolves to `None` when a stop request arrives before all services are created: the services
/// created so far and the pending factory future are dropped, and the stop is confirmed.
async fn create_services(
    factories: &[Box<dyn InternalServiceFactory>],
    stop_rx: &mut UnboundedReceiver<Stop>,
) -> Option<io::Result<Vec<(usize, usize, BoxedServerService)>>> {
    let create_fut = async {
        let mut services = Vec::new();

        for (idx, factory) in factories.iter().enumerate() {
            match factory.create().await {
                Ok((token, svc)) => services.push((idx, token, svc)),

                Err(err) => {
                    error!("Can not start worker: {err:?}");
                    return Err(io::Error::other(format!(
                        "Can not start server service {idx}",
                    )));
                }
            }
        }

        Ok(services)
    };

    tokio::select! {
        // A stop request cancels service creation; the stop channel is checked here because the
        // worker starts polling it only after its services are created.
        Some(Stop { tx, .. }) = stop_rx.recv() => {
            let _ = tx.send(true);
            None
        }

        // Report a panic even if another worker still holds the startup channel open.
        // The worker drops its factories and services on failure and never polls them again.
        created = AssertUnwindSafe(create_fut).catch_unwind() => Some(match created {
            Ok(result) => result,
            Err(_) => Err(io::Error::other("A worker exited during startup")),
        }),
    }
}

fn wrap_worker_services(services: Vec<(usize, usize, BoxedServerService)>) -> Vec<WorkerService> {
    services
        .into_iter()
        .enumerate()
        .map(|(position, (idx, token, service))| {
            assert_eq!(
                token, position,
                "Token value should match its index in the list",
            );

            WorkerService {
                factory_idx: idx,
                service,
                status: WorkerServiceStatus::Unavailable,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{
        future::{ready, Ready},
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc, Arc, Mutex,
        },
        task::{Context, Poll, Wake, Waker},
        thread,
        time::Duration,
    };

    use actix_rt::net::TcpStream;
    use actix_service::{fn_factory, Service};
    use tokio_test::{assert_pending, assert_ready, task};

    use super::{
        handle_pair, unbounded_channel, wrap_worker_services, Conn, Counter, MioStream,
        ServerWorker, WakerQueue, WorkerCounter, WorkerHandleAccept, WorkerHandleServer,
        WorkerServiceStatus, MAX_RESTARTS_PER_POLL,
    };
    use crate::service::StreamNewService;

    const READINESS_FAILURES: usize = 2 * MAX_RESTARTS_PER_POLL;

    fn restarting_worker(
        created: Arc<AtomicUsize>,
    ) -> (ServerWorker, WorkerHandleAccept, WorkerHandleServer) {
        struct TestService {
            fail: bool,
        }

        impl Service<TcpStream> for TestService {
            type Response = ();
            type Error = ();
            type Future = Ready<Result<(), ()>>;

            fn poll_ready(&self, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
                Poll::Ready(if self.fail { Err(()) } else { Ok(()) })
            }

            fn call(&self, _: TcpStream) -> Self::Future {
                ready(Ok(()))
            }
        }

        let factory = StreamNewService::create(
            "test".into(),
            0,
            move || {
                let created = created.clone();
                fn_factory(move || {
                    let fail = created.fetch_add(1, Ordering::Relaxed) < READINESS_FAILURES;
                    ready(Ok::<_, ()>(TestService { fail }))
                })
            },
            "127.0.0.1:0".parse().unwrap(),
        );
        let (token, service) = assert_ready!(task::spawn(factory.create()).poll()).unwrap();

        let (conn_tx, conn_rx) = unbounded_channel();
        let (stop_tx, stop_rx) = unbounded_channel();
        let counter = Counter::new(1);
        let (accept, server) = handle_pair(0, conn_tx, stop_tx, counter.clone());
        let poll = mio::Poll::new().unwrap();
        let queue = WakerQueue::new(poll.registry()).unwrap();

        let worker = ServerWorker {
            conn_rx,
            stop_rx,
            counter: WorkerCounter::new(0, queue, counter),
            services: wrap_worker_services(vec![(0, token, service)]).into_boxed_slice(),
            factories: Box::new([factory]),
            state: Default::default(),
            shutdown_timeout: Duration::ZERO,
        };

        (worker, accept, server)
    }

    #[test]
    fn immediate_restarts_yield_and_recover() {
        let created = Arc::new(AtomicUsize::new(0));
        let (worker, _accept, _server) = restarting_worker(created.clone());
        let mut worker = task::spawn(worker);

        for _ in 0..=READINESS_FAILURES {
            let before = created.load(Ordering::Relaxed);
            assert_pending!(worker.poll());
            let restarts = created.load(Ordering::Relaxed) - before;
            assert!(
                restarts <= MAX_RESTARTS_PER_POLL,
                "{restarts} restarts in one poll"
            );

            if worker.services[0].status == WorkerServiceStatus::Available {
                assert_eq!(created.load(Ordering::Relaxed), READINESS_FAILURES + 1);
                assert!(!worker.is_woken());
                return;
            }

            assert!(worker.is_woken(), "worker must schedule the next retry");
        }

        panic!("worker did not recover");
    }

    #[test]
    fn immediate_restarts_allow_stop() {
        let created = Arc::new(AtomicUsize::new(0));
        let (worker, _accept, server) = restarting_worker(created.clone());
        let mut worker = task::spawn(worker);

        assert_pending!(worker.poll());
        let before_stop = created.load(Ordering::Relaxed);
        assert!((2..=READINESS_FAILURES).contains(&before_stop));

        let mut stopped = server.stop(true);
        assert_ready!(worker.poll());
        assert!(stopped.try_recv().unwrap());
        assert_eq!(created.load(Ordering::Relaxed), before_stop);
    }

    struct BlockingWaker {
        wake_started: mpsc::SyncSender<()>,
        resume: Mutex<mpsc::Receiver<()>>,
    }

    impl Wake for BlockingWaker {
        fn wake(self: Arc<Self>) {
            self.wake_started.send(()).unwrap();
            self.resume.lock().unwrap().recv().unwrap();
        }
    }

    #[cfg(unix)]
    fn connection() -> Conn {
        let (server, _client) = mio::net::UnixStream::pair().unwrap();

        Conn {
            io: MioStream::Uds(server),
            token: 0,
        }
    }

    #[cfg(windows)]
    fn connection() -> Conn {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let _client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        server.set_nonblocking(true).unwrap();

        Conn {
            io: MioStream::Tcp(mio::net::TcpStream::from_std(server)),
            token: 0,
        }
    }

    #[test]
    fn max_connection_limit_allows_connection_completion() {
        let counter = Counter::new(usize::MAX);

        assert!(counter.inc());
        assert_eq!(counter.total(), 1);
        assert_eq!(counter.dec(), 1);
        assert_eq!(counter.total(), 0);
    }

    #[test]
    fn send_counts_connection_before_waking_worker() {
        let counter = Counter::new(usize::MAX);
        let (conn_tx, mut conn_rx) = unbounded_channel();
        let handle = WorkerHandleAccept {
            idx: 0,
            conn_tx,
            counter: counter.clone(),
        };
        let conn = connection();

        let (wake_started_tx, wake_started_rx) = mpsc::sync_channel(0);
        let (resume_tx, resume_rx) = mpsc::sync_channel(0);
        let waker = Waker::from(Arc::new(BlockingWaker {
            wake_started: wake_started_tx,
            resume: Mutex::new(resume_rx),
        }));
        let mut cx = Context::from_waker(&waker);

        assert_pending!(conn_rx.poll_recv(&mut cx));

        thread::scope(|scope| {
            let send = scope.spawn(move || handle.send(conn));

            wake_started_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("sending the connection should wake the worker");

            let received = conn_rx.try_recv();
            let count_while_visible = counter.total();

            resume_tx.send(()).unwrap();
            assert!(send.join().unwrap().is_ok());
            received.expect("connection should be visible when the worker is woken");

            assert_eq!(
                count_while_visible, 1,
                "the worker can act on a connection as soon as it is woken"
            );
        });
    }
}
