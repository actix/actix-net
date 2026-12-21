//! Task-notifying counter.

use core::{
    cell::{Cell, RefCell},
    fmt,
    num::NonZeroUsize,
    task,
};
use std::rc::Rc;

use smallvec::SmallVec;

/// A counter that wakes waiting tasks when capacity becomes available.
///
/// All clones share the count and capacity.
#[derive(Debug, Clone)]
pub struct Counter(Rc<CounterInner>);

impl Counter {
    /// Creates a counter with the given capacity.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0.
    pub fn new(capacity: usize) -> Self {
        let capacity =
            NonZeroUsize::new(capacity).expect("Counter capacity must be greater than 0");

        Counter(Rc::new(CounterInner {
            capacity,
            count: Cell::new(0),
            waiters: RefCell::new(SmallVec::new()),
        }))
    }

    /// Create new counter guard, incrementing the counter.
    #[inline]
    pub fn get(&self) -> CounterGuard {
        CounterGuard::new(self.0.clone())
    }

    /// Returns true if the counter is below capacity.
    ///
    /// Otherwise, the current task wakes along with all other waiters when the count drops
    /// below capacity.
    #[inline]
    pub fn available(&self, cx: &task::Context<'_>) -> bool {
        self.0.available(cx)
    }

    /// Get total number of acquired guards.
    #[inline]
    pub fn total(&self) -> usize {
        self.0.count.get()
    }
}

struct CounterInner {
    count: Cell<usize>,
    capacity: NonZeroUsize,
    waiters: RefCell<SmallVec<[task::Waker; 1]>>,
}

impl CounterInner {
    fn inc(&self) {
        self.count.set(self.count.get() + 1);
    }

    fn dec(&self) {
        let num = self.count.get();
        self.count.set(num - 1);

        if num == self.capacity.get() {
            // Release the borrow before a wake callback can register another waiter.
            for waker in self.waiters.take() {
                waker.wake();
            }
        }
    }

    fn available(&self, cx: &task::Context<'_>) -> bool {
        if self.count.get() < self.capacity.get() {
            return true;
        }

        let waker = cx.waker();
        if self.waiters.borrow().iter().any(|w| w.will_wake(waker)) {
            // The counter is full and this task is already registered for a wakeup.
            return false;
        }

        // Cloning a waker can run user code that drops a guard and wakes the waiters
        // before we register. Recheck capacity so this task doesn't miss that wakeup.
        let waker = waker.clone();
        if self.count.get() < self.capacity.get() {
            return true;
        }

        self.waiters.borrow_mut().push(waker);
        false
    }
}

impl fmt::Debug for CounterInner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            count,
            capacity,
            waiters,
        } = self;

        // Release the borrow before the writer can call back into the counter.
        let waiter_count = waiters.borrow().len();

        f.debug_struct("Counter")
            .field("count", &count.get())
            .field("capacity", capacity)
            .field("waiters", &waiter_count)
            .finish()
    }
}

/// An RAII structure that keeps the underlying counter incremented until this guard is dropped.
#[derive(Debug)]
pub struct CounterGuard(Rc<CounterInner>);

impl CounterGuard {
    fn new(inner: Rc<CounterInner>) -> Self {
        inner.inc();
        CounterGuard(inner)
    }
}

impl Unpin for CounterGuard {}

impl Drop for CounterGuard {
    fn drop(&mut self) {
        self.0.dec();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fmt::{self, Write},
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
        task::{Context, Wake, Waker},
    };

    use super::{Counter, CounterGuard};

    #[derive(Default)]
    struct WakeCount(AtomicUsize);

    impl Wake for WakeCount {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    #[should_panic(expected = "Counter capacity must be greater than 0")]
    fn rejects_zero_capacity() {
        Counter::new(0);
    }

    #[test]
    fn debug_writer_can_release_guard() {
        struct Writer(Option<CounterGuard>);

        impl Write for Writer {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                if s.contains("waiters") {
                    drop(self.0.take());
                }

                Ok(())
            }
        }

        let counter = Counter::new(1);
        let mut writer = Writer(Some(counter.get()));
        let wakes = Arc::new(WakeCount::default());
        let waker = Waker::from(wakes.clone());

        assert!(!counter.available(&Context::from_waker(&waker)));
        write!(writer, "{counter:?}").unwrap();

        assert_eq!(counter.total(), 0);
        assert_eq!(wakes.0.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn wakes_each_waiter_once_when_capacity_returns() {
        let counter = Counter::new(1);
        let other = counter.clone();
        let guard = counter.get();
        let first = Arc::new(WakeCount::default());
        let second = Arc::new(WakeCount::default());
        let first_waker = Waker::from(first.clone());
        let second_waker = Waker::from(second.clone());

        assert!(!counter.available(&Context::from_waker(&first_waker)));
        assert!(!counter.0.waiters.borrow().spilled());

        assert!(!other.available(&Context::from_waker(&second_waker)));
        assert!(!counter.available(&Context::from_waker(&first_waker)));

        drop(guard);

        assert_eq!(counter.total(), 0);
        assert_eq!(first.0.load(Ordering::Relaxed), 1);
        assert_eq!(second.0.load(Ordering::Relaxed), 1);

        drop(counter.get());

        assert_eq!(first.0.load(Ordering::Relaxed), 1);
        assert_eq!(second.0.load(Ordering::Relaxed), 1);
    }
}
