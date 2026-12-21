# Changes

## Unreleased

- Fix a panic when a debug writer sends on the channel while formatting `mpsc::Sender` or `mpsc::Receiver`. Both endpoints now omit queued messages from debug output and no longer require `T: Debug`.

## 0.1.7

- Add inline hints to the MPSC send and receive methods.
- Minimum supported Rust version (MSRV) is now 1.89.

## 0.1.6

- Close the channel when `mpsc::Sender` is closed using `Sink::poll_close()`.
- Minimum supported Rust version (MSRV) is now 1.88.

## 0.1.5

- No significant changes since `0.1.4`.

## 0.1.4

- Minimum supported Rust version (MSRV) is now 1.65.

## 0.1.3

- Minimum supported Rust version (MSRV) is now 1.49.

## 0.1.2

- No significant changes from `0.1.1`.

## 0.1.1

- Move local MPSC channel to it's own crate.
