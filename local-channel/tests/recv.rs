//! Waker and cancellation tests for the local channel receiver.

use std::{ops::ControlFlow, task::Poll};

use futures_testing::{drive_poll_fn, testcase};
use local_channel::mpsc::channel;

#[test]
fn recv_drains_in_order_until_close_or_last_sender_drop() {
    futures_testing::tests(testcase!(|args: &mut (u8, bool)| {
        let (tx, mut rx) = channel();
        let mut sender = Some(tx);
        let (count, explicit_close) = *args;
        let count = count % 8;
        let mut sent = 0;

        let driver = drive_poll_fn(move |()| {
            let Some(tx) = sender.as_mut() else {
                return Poll::Pending;
            };

            if sent < count {
                tx.send(sent).unwrap();
                sent += 1;
            } else if explicit_close {
                tx.close();
                // Keep the sender alive so close is the only source of the wakeup.
                return Poll::Ready(ControlFlow::Break(()));
            } else {
                drop(sender.take());
            }

            Poll::Ready(ControlFlow::Continue(()))
        });

        let mut received = 0;
        let factory = async move |()| {
            let item = rx.recv().await;
            if received < count {
                assert_eq!(item, Some(received));
                received += 1;
            } else {
                assert_eq!(item, None);
            }
        };

        (driver, factory)
    }))
    .run();
}
