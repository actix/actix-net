//! Waker and cancellation tests for leaf futures.

use std::{ops::ControlFlow, task::Poll};

use actix_utils::{counter::Counter, future::poll_fn};
use futures_testing::{drive_poll_fn, testcase};

#[test]
fn counter_becomes_available_when_guard_drops() {
    futures_testing::tests(testcase!(|| {
        let counter = Counter::new(1);
        let mut guard = Some(counter.get());

        let driver = drive_poll_fn(move |()| {
            if guard.take().is_some() {
                Poll::Ready(ControlFlow::Continue(()))
            } else {
                Poll::Pending
            }
        });

        let factory = async move |()| {
            poll_fn(|cx| {
                if counter.available(cx) {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;

            assert_eq!(counter.total(), 0);
        };

        (driver, factory)
    }))
    .run();
}

#[test]
#[allow(deprecated)]
fn ready_returns_its_input() {
    futures_testing::tests(testcase!(|| -> u8 {
        let driver = drive_poll_fn(|()| Poll::Pending);
        let factory = async |value| {
            assert_eq!(actix_utils::future::ready(value).await, value);
        };

        (driver, factory)
    }))
    .run();
}
