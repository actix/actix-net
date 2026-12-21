#![allow(missing_docs)]

use std::{
    future::Future,
    io,
    sync::mpsc::channel,
    thread,
    time::{Duration, Instant},
};

use actix_rt::{task::JoinError, Arbiter, System};
use tokio::sync::oneshot;
use tokio_util::future::FutureExt as _;

#[cfg(feature = "net")]
#[test]
fn runtime_drives_tcp() {
    System::new().block_on(async {
        let listener = actix_rt::net::TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let client =
            actix_rt::spawn(async move { actix_rt::net::TcpStream::connect(addr).await.unwrap() });
        let (_, peer) = listener.accept().await.unwrap();
        assert_eq!(client.await.unwrap().local_addr().unwrap(), peer);
    });
}

#[cfg(feature = "net")]
#[test]
fn tcp_read_ready_wakes_waiter() {
    use std::future::poll_fn;

    use actix_rt::net::{ActixStream, TcpListener, TcpStream};
    use tokio::io::AsyncWriteExt as _;

    System::new().block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (server, _) = listener.accept().await.unwrap();

        let (tx, rx) = oneshot::channel();
        let waiter = actix_rt::spawn(async move {
            // Clear any initial read readiness before polling the idle socket.
            let err = server.try_read(&mut [0]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::WouldBlock);

            let mut first_poll = Some(tx);

            poll_fn(|cx| {
                let ready = ActixStream::poll_read_ready(&server, cx);

                if let Some(tx) = first_poll.take() {
                    assert!(ready.is_pending());
                    tx.send(()).unwrap();
                }

                ready
            })
            .await
        });

        rx.await.unwrap();
        client.write_all(b"x").await.unwrap();

        let ready = waiter
            .timeout(Duration::from_secs(2))
            .await
            .expect("TCP read readiness did not wake the waiter")
            .unwrap()
            .unwrap();
        assert!(ready.is_readable());
    });
}

#[cfg(all(unix, feature = "signal"))]
#[test]
fn runtime_registers_signal() {
    System::new().block_on(async {
        let _signal =
            actix_rt::signal::unix::signal(actix_rt::signal::unix::SignalKind::user_defined1())
                .unwrap();
    });
}

#[test]
fn await_for_timer() {
    let time = Duration::from_secs(1);
    let instant = Instant::now();
    System::new().block_on(async move {
        tokio::time::sleep(time).await;
    });
    assert!(
        instant.elapsed() >= time,
        "Block on should poll awaited future to completion"
    );
}

#[test]
fn block_on_uses_own_system() {
    let first = System::new();
    let first_id = first.block_on(async { System::current().id() });

    let second = System::new();
    let second_id = second.block_on(async { System::current().id() });
    assert_ne!(first_id, second_id);

    let arbiter = first.block_on(async {
        assert_eq!(System::current().id(), first_id);
        assert_eq!(System::try_current().unwrap().id(), first_id);
        Arbiter::current()
    });

    drop(first);
    assert!(!arbiter.alive());
    assert!(Arbiter::current().alive());
    assert_eq!(System::current().id(), second_id);
}

#[test]
fn stop_targets_running_system() {
    let first = System::new();
    let second = System::new();

    for (runner, code) in [(&first, 7), (&second, 9)] {
        runner.block_on(async {
            System::current().stop_with_code(code);

            let exit_code = runner
                .stop_future()
                .timeout(Duration::from_secs(1))
                .await
                .expect("system did not stop")
                .unwrap();

            assert_eq!(exit_code, code);
        });
    }
}

#[test]
fn run_with_code() {
    let sys = System::new();
    System::current().stop_with_code(42);
    let exit_code = sys.run_with_code().expect("system stop should not error");
    assert_eq!(exit_code, 42);
}

#[test]
fn stop_future_resolves() {
    let sys = System::new();
    let stop = sys.stop_future();

    let exit_code = sys.block_on(async move {
        System::current().stop_with_code(7);
        stop.await.expect("stop future should resolve")
    });

    assert_eq!(exit_code, 7);
}

#[test]
fn into_parts_stop_future_resolves() {
    let sys = System::new();
    let (rt, stop) = sys.into_parts();

    let exit_code = rt.block_on(async move {
        System::current().stop_with_code(9);
        stop.await.expect("stop future should resolve")
    });

    assert_eq!(exit_code, 9);
}

#[test]
fn arbiter_drops_last_system_handle() {
    struct WaitForController(std::sync::mpsc::Sender<bool>, std::sync::mpsc::Receiver<()>);

    impl Drop for WaitForController {
        fn drop(&mut self) {
            self.0.send(System::is_registered()).unwrap();
            self.1.recv_timeout(Duration::from_secs(5)).unwrap();
        }
    }

    let first = System::new();
    let arbiter = Arbiter::new();

    // Replace this thread's handle so the arbiter holds the last handle to the first system.
    let _second = System::new();

    // The runtime drops pending tasks after the arbiter sends its deregistration.
    let (dropping_tx, dropping_rx) = channel();
    let (resume_tx, resume_rx) = channel();
    let guard = WaitForController(dropping_tx, resume_rx);

    assert!(arbiter.spawn(async move {
        let _guard = guard;
        std::future::pending::<()>().await;
    }));

    assert!(arbiter.stop());

    // Let the controller process deregistration and wait for the next command.
    assert!(dropping_rx.recv_timeout(Duration::from_secs(5)).unwrap());
    first.block_on(actix_rt::task::yield_now());
    resume_tx.send(()).unwrap();

    arbiter.join().unwrap();
}

#[test]
fn join_another_arbiter() {
    let time = Duration::from_secs(1);
    let instant = Instant::now();
    System::new().block_on(async move {
        let arbiter = Arbiter::new();
        arbiter.spawn(Box::pin(async move {
            tokio::time::sleep(time).await;
            Arbiter::current().stop();
        }));
        arbiter.join().unwrap();
    });
    assert!(
        instant.elapsed() >= time,
        "Join on another arbiter should complete only when it calls stop"
    );

    let instant = Instant::now();
    System::new().block_on(async move {
        let arbiter = Arbiter::new();
        arbiter.spawn_fn(move || {
            actix_rt::spawn(async move {
                tokio::time::sleep(time).await;
                Arbiter::current().stop();
            });
        });
        arbiter.join().unwrap();
    });
    assert!(
        instant.elapsed() >= time,
        "Join on an arbiter that has used actix_rt::spawn should wait for said future"
    );

    let instant = Instant::now();
    System::new().block_on(async move {
        let arbiter = Arbiter::new();
        arbiter.spawn(Box::pin(async move {
            tokio::time::sleep(time).await;
            Arbiter::current().stop();
        }));
        arbiter.stop();
        arbiter.join().unwrap();
    });
    assert!(
        instant.elapsed() < time,
        "Premature stop of arbiter should conclude regardless of it's current state"
    );
}

#[test]
fn non_static_block_on() {
    let string = String::from("test_str");
    let string = string.as_str();

    let sys = System::new();

    sys.block_on(async {
        actix_rt::time::sleep(Duration::from_millis(1)).await;
        assert_eq!("test_str", string);
    });

    let rt = actix_rt::Runtime::new().unwrap();

    rt.block_on(async {
        actix_rt::time::sleep(Duration::from_millis(1)).await;
        assert_eq!("test_str", string);
    });
}

#[test]
fn wait_for_spawns() {
    let rt = actix_rt::Runtime::new().unwrap();

    let handle = rt.spawn(async {
        println!("running on the runtime");
        // panic is caught at task boundary
        panic!("intentional test panic");
    });

    assert!(rt.block_on(handle).is_err());
}

#[test]
fn arbiter_spawn_fn_runs() {
    let _ = System::new();

    let (tx, rx) = channel::<u32>();

    let arbiter = Arbiter::new();
    arbiter.spawn_fn(move || tx.send(42).unwrap());

    let num = rx.recv().unwrap();
    assert_eq!(num, 42);

    arbiter.stop();
    arbiter.join().unwrap();
}

#[test]
fn arbiter_spawn_fn_before_stop_runs() {
    let _sys = System::new();
    let arbiter = Arbiter::new();
    let (tx, rx) = channel();

    // Queue both commands before the arbiter can process either of them.
    let (started_tx, started_rx) = channel();
    let (resume_tx, resume_rx) = channel();
    assert!(arbiter.spawn(async move {
        started_tx.send(()).unwrap();
        resume_rx.recv().unwrap();
    }));
    started_rx.recv().unwrap();

    assert!(arbiter.spawn_fn(move || tx.send(42).unwrap()));
    assert!(arbiter.stop());
    resume_tx.send(()).unwrap();
    arbiter.join().unwrap();

    assert_eq!(rx.try_recv(), Ok(42));
}

#[test]
fn arbiter_handle_spawn_fn_runs() {
    let sys = System::new();

    let (tx, rx) = channel::<u32>();

    let arbiter = Arbiter::new();
    let handle = arbiter.handle();
    drop(arbiter);

    handle.spawn_fn(move || {
        tx.send(42).unwrap();
        System::current().stop()
    });

    let num = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(num, 42);

    handle.stop();
    sys.run().unwrap();
}

#[test]
fn arbiter_alive() {
    let _sys = System::new();
    let arbiter = Arbiter::new();
    let handle = arbiter.handle();

    assert!(arbiter.alive());
    assert!(handle.alive());

    assert!(arbiter.stop());
    let deadline = Instant::now() + Duration::from_secs(2);
    while arbiter.alive() {
        assert!(Instant::now() < deadline, "Arbiter did not stop");
        thread::yield_now();
    }

    assert!(!handle.alive());
    arbiter.join().unwrap();
    assert!(!handle.alive());
}

#[test]
fn arbiter_drop_no_panic_fn() {
    let _ = System::new();

    let arbiter = Arbiter::new();
    arbiter.spawn_fn(|| panic!("test"));

    arbiter.stop();
    arbiter.join().unwrap();
}

#[test]
fn arbiter_drop_no_panic_fut() {
    let _ = System::new();

    let arbiter = Arbiter::new();
    arbiter.spawn(async { panic!("test") });

    arbiter.stop();
    arbiter.join().unwrap();
}

#[test]
fn system_arbiter_spawn() {
    let runner = System::new();

    let (tx, rx) = oneshot::channel();
    let sys = System::current();

    thread::spawn(|| {
        // this thread will have no arbiter in it's thread local so call will panic
        Arbiter::current();
    })
    .join()
    .unwrap_err();

    let thread = thread::spawn(|| {
        // this thread will have no arbiter in it's thread local so use the system handle instead
        System::set_current(sys);
        let sys = System::current();

        let arb = sys.arbiter();
        arb.spawn(async move {
            tx.send(42u32).unwrap();
            System::current().stop();
        });
    });

    assert_eq!(runner.block_on(rx).unwrap(), 42);
    thread.join().unwrap();
}

#[test]
fn system_stop_stops_arbiters() {
    let sys = System::new();
    let arb = Arbiter::new();

    // arbiter should be alive to receive spawn msg
    assert!(Arbiter::current().spawn_fn(|| {}));
    assert!(arb.spawn_fn(|| {}));

    System::current().stop();
    sys.run().unwrap();

    // account for slightly slow thread de-spawns
    thread::sleep(Duration::from_millis(500));

    // arbiter should be dead and return false
    assert!(!Arbiter::current().spawn_fn(|| {}));
    assert!(!arb.spawn_fn(|| {}));

    arb.join().unwrap();
}

#[test]
fn new_system_with_tokio() {
    let (tx, rx) = channel();

    let res = System::with_tokio_rt(move || {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_keep_alive(Duration::from_millis(1000))
            .worker_threads(2)
            .max_blocking_threads(2)
            .on_thread_start(|| {})
            .on_thread_stop(|| {})
            .build()
            .unwrap()
    })
    .block_on(async {
        actix_rt::time::sleep(Duration::from_millis(1)).await;

        tokio::task::spawn(async move {
            tx.send(42).unwrap();
        })
        .await
        .unwrap();

        123usize
    });

    assert_eq!(res, 123);
    assert_eq!(rx.recv().unwrap(), 42);
}

#[test]
fn new_system_with_shared_tokio_runtime() {
    use std::sync::Arc;

    let (tx, rx) = channel();

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .max_blocking_threads(2)
            .build()
            .unwrap(),
    );

    let res = System::with_tokio_rt({
        let rt = rt.clone();
        move || rt
    })
    .block_on(async {
        actix_rt::time::sleep(Duration::from_millis(1)).await;

        tokio::task::spawn(async move {
            tx.send(7).unwrap();
        })
        .await
        .unwrap();

        321usize
    });

    assert_eq!(res, 321);
    assert_eq!(rx.recv().unwrap(), 7);
}

#[test]
fn new_system_with_static_tokio_runtime() {
    use std::sync::OnceLock;

    static TOKIO: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

    let res = System::with_tokio_rt(|| -> &'static tokio::runtime::Runtime {
        TOKIO.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .worker_threads(1)
                .build()
                .unwrap()
        })
    })
    .block_on(async { 7usize });

    assert_eq!(res, 7);
}

#[test]
fn new_arbiter_with_tokio() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    let _ = System::new();

    let arb = Arbiter::with_tokio_rt(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    });

    let counter = Arc::new(AtomicBool::new(true));

    let counter1 = counter.clone();
    let did_spawn = arb.spawn(async move {
        actix_rt::time::sleep(Duration::from_millis(1)).await;
        counter1.store(false, Ordering::SeqCst);
        Arbiter::current().stop();
    });

    assert!(did_spawn);

    arb.join().unwrap();

    assert!(!counter.load(Ordering::SeqCst));
}

#[test]
fn new_arbiter_with_shared_tokio_runtime() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    let _ = System::new();

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .unwrap(),
    );

    let arb = Arbiter::with_tokio_rt({
        let rt = rt.clone();
        move || rt
    });

    let flag = Arc::new(AtomicBool::new(false));

    let flag1 = flag.clone();
    let did_spawn = arb.spawn(async move {
        actix_rt::time::sleep(Duration::from_millis(1)).await;
        flag1.store(true, Ordering::SeqCst);
        Arbiter::current().stop();
    });

    assert!(did_spawn);

    arb.join().unwrap();

    assert!(flag.load(Ordering::SeqCst));
}

#[test]
#[should_panic]
fn no_system_current_panic() {
    System::current();
}

#[test]
#[should_panic]
fn no_system_arbiter_new_panic() {
    Arbiter::new();
}

#[test]
fn try_current_no_system() {
    assert!(System::try_current().is_none())
}

#[test]
fn try_current_with_system() {
    System::new().block_on(async { assert!(System::try_current().is_some()) });
}

#[allow(clippy::unit_cmp)]
#[test]
fn spawn_local() {
    System::new().block_on(async {
        // demonstrate that spawn -> R is strictly more capable than spawn -> ()

        assert_eq!(actix_rt::spawn(async {}).await.unwrap(), ());
        assert_eq!(actix_rt::spawn(async { 1 }).await.unwrap(), 1);
        assert!(actix_rt::spawn(async { panic!("") }).await.is_err());

        actix_rt::spawn(async { tokio::time::sleep(Duration::from_millis(50)).await })
            .await
            .unwrap();

        fn g<F: Future<Output = Result<(), JoinError>>>(_f: F) {}
        g(actix_rt::spawn(async {}));
        // g(actix_rt::spawn(async { 1 })); // compile err

        fn h<F: Future<Output = Result<R, JoinError>>, R>(_f: F) {}
        h(actix_rt::spawn(async {}));
        h(actix_rt::spawn(async { 1 }));
    })
}

#[test]
fn arbiter_spawn_failure_does_not_panic_creator() {
    let _ = System::new();

    // Happy path: try_new succeeds when System is active.
    let arb = Arbiter::try_new().expect("Arbiter::try_new should succeed");
    arb.stop();
    arb.join().unwrap();

    // Simulated runtime factory failure (e.g. OS error 24 EMFILE / FD exhaustion)
    let err = Arbiter::try_with_tokio_rt(|| {
        Err::<tokio::runtime::Runtime, _>(io::Error::from_raw_os_error(24))
    })
    .unwrap_err();
    assert_eq!(err.raw_os_error(), Some(24));

    // Simulated panic in background thread during runtime initialization.
    let (panic_tx, panic_rx) = channel();
    let err = Arbiter::try_with_tokio_rt(move || -> io::Result<tokio::runtime::Runtime> {
        panic_tx.send(()).unwrap();
        panic!("oops");
    })
    .unwrap_err();
    assert!(format!("{err}").contains("panicked during initialization"));
    panic_rx.recv().unwrap();
}

#[test]
fn arbiter_builder_name() {
    let _ = System::new();

    let arbiter = Arbiter::builder()
        .name(|_, _| "test_thread".to_string())
        .build();

    let (tx, rx) = std::sync::mpsc::channel();
    arbiter.spawn(async move {
        let current_thread = std::thread::current();
        let thread_name = current_thread.name().unwrap().to_string();
        tx.send(thread_name).unwrap();
    });

    let name = rx.recv().unwrap();
    assert_eq!(name, "test_thread");

    arbiter.stop();
    arbiter.join().unwrap();
}

#[test]
fn arbiter_builder_rejects_nul_in_name() {
    let _sys = System::new();

    let err = Arbiter::builder()
        .name(|_, _| "a\0b".to_owned())
        .try_build()
        .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
}
