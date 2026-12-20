# Changes

## Unreleased

## 0.1.6

- Avoid UB and waker leak when a replaced waker's destructor calls `register` or `take` on the same `LocalWaker`.

## 0.1.5

- Avoid `Waker::clone` on second registration.
- Minimum supported Rust version (MSRV) is now 1.89.

## 0.1.4

- Minimum supported Rust version (MSRV) is now 1.65.

## 0.1.3

- Minimum supported Rust version (MSRV) is now 1.49.

## 0.1.2

- Fix crate metadata.

## 0.1.1

- Move `LocalWaker` to it's own crate.
