use std::task::{self, Poll};

use super::{Counter, MAX_CONN_COUNTER};

/// Per-thread handshake capacity shared by all TLS acceptors.
///
/// Obtain a handle when the service starts. Check readiness before each call and keep the permit in
/// the handshake future until it completes or is cancelled.
pub(super) struct HandshakeLimit(Counter);

impl HandshakeLimit {
    /// Captures the configured limit on first use in this thread.
    pub(super) fn current() -> Self {
        MAX_CONN_COUNTER.with(|counter| Self(counter.clone()))
    }

    /// Registers the task for a wake-up if all handshake slots are in use.
    pub(super) fn poll_ready<E>(&self, cx: &task::Context<'_>) -> Poll<Result<(), E>> {
        if self.0.available(cx) {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    }

    /// Counts one handshake. The caller must first check [`Self::poll_ready()`].
    pub(super) fn acquire(&self) -> HandshakePermit {
        HandshakePermit {
            _guard: self.0.get(),
        }
    }
}

/// Releases a handshake slot on drop.
#[must_use = "keep the permit until the handshake ends"]
pub(super) struct HandshakePermit {
    _guard: actix_utils::counter::CounterGuard,
}
