//! Compare buffer allocation strategies with always-ready I/O and 256-byte frames.
//! "first" excludes construction and drop. "lifetime" includes both.
//! Each duplex step reads one frame, then writes and flushes another.
//! Split sizes refer to the initial capacity of each direction.
//!
//! Run `cargo bench --locked -p actix-codec --bench framed` for timings.
//! Append `-- --sample-size 1` to measure peak allocation per transport.

use std::{
    hint::black_box,
    io,
    pin::Pin,
    task::{Context, Poll, Waker},
};

use actix_codec::{AsyncRead, AsyncWrite, BytesCodec, Framed, FramedParts, ReadBuf};
use bytes::{Bytes, BytesMut};
use divan::{AllocProfiler, Bencher};

#[global_allocator]
static ALLOC: AllocProfiler = AllocProfiler::system();

const CAPACITY: usize = 8 * 1024;
const FRAME: &[u8] = &[b'x'; 256];

struct Io;

impl AsyncRead for Io {
    fn poll_read(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        buf.put_slice(FRAME);
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Io {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Poll::Ready(Ok(black_box(buf).len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

type Transport = Framed<Io, BytesCodec>;

#[derive(Clone, Copy, Debug)]
enum Strategy {
    Eager,
    Lazy,
    Split8KiB,
    Split4KiB,
}

const STRATEGIES: [Strategy; 4] = [
    Strategy::Eager,
    Strategy::Lazy,
    Strategy::Split8KiB,
    Strategy::Split4KiB,
];

impl Strategy {
    fn capacity(self) -> usize {
        match self {
            Self::Eager | Self::Split8KiB => CAPACITY,
            Self::Lazy => 0,
            Self::Split4KiB => CAPACITY / 2,
        }
    }

    fn build(self) -> Transport {
        // Keep the baseline stable if Framed::new changes its allocation policy.
        let mut parts = FramedParts::new(Io, BytesCodec);

        match self {
            Self::Eager => {
                parts.read_buf = BytesMut::with_capacity(CAPACITY);
                parts.write_buf = BytesMut::with_capacity(CAPACITY);
            }
            Self::Lazy => {}
            Self::Split8KiB | Self::Split4KiB => {
                let capacity = self.capacity();
                parts.read_buf = BytesMut::with_capacity(2 * capacity);
                parts.write_buf = parts.read_buf.split_off(capacity);
            }
        }

        Framed::from_parts(parts)
    }
}

fn read(framed: &mut Transport) {
    let mut cx = Context::from_waker(Waker::noop());
    let Poll::Ready(Some(Ok(frame))) = Pin::new(framed).next_item(&mut cx) else {
        panic!("expected one frame");
    };

    black_box(frame);
}

fn write(framed: &mut Transport) {
    let mut cx = Context::from_waker(Waker::noop());
    let mut framed = Pin::new(framed);

    framed.as_mut().write(Bytes::from_static(FRAME)).unwrap();
    assert!(matches!(
        framed.flush::<Bytes>(&mut cx),
        Poll::Ready(Ok(()))
    ));
}

fn duplex(framed: &mut Transport) {
    read(framed);
    write(framed);
}

#[divan::bench(args = STRATEGIES)]
fn construct_drop(b: Bencher<'_, '_>, strategy: Strategy) {
    let parts = strategy.build().into_parts();
    assert_eq!(parts.read_buf.capacity(), strategy.capacity());
    assert_eq!(parts.write_buf.capacity(), strategy.capacity());
    drop(parts);

    b.bench(|| drop(black_box(strategy.build())));
}

// Bound the number of live transports while Divan prepares each sample.
#[divan::bench(args = STRATEGIES, sample_size = 32)]
fn first_read(b: Bencher<'_, '_>, strategy: Strategy) {
    b.with_inputs(|| strategy.build()).bench_refs(read);
}

#[divan::bench(args = STRATEGIES, sample_size = 32)]
fn first_write(b: Bencher<'_, '_>, strategy: Strategy) {
    b.with_inputs(|| strategy.build()).bench_refs(write);
}

#[divan::bench(args = STRATEGIES, sample_size = 32)]
fn first_duplex(b: Bencher<'_, '_>, strategy: Strategy) {
    b.with_inputs(|| strategy.build()).bench_refs(duplex);
}

// The longer run consumes 32 KiB per active direction to exercise buffer reuse.
#[divan::bench(args = STRATEGIES, consts = [1, 128])]
fn lifetime_read<const N: usize>(strategy: Strategy) {
    let mut framed = black_box(strategy.build());

    for _ in 0..N {
        read(&mut framed);
    }
}

#[divan::bench(args = STRATEGIES, consts = [1, 128])]
fn lifetime_write<const N: usize>(strategy: Strategy) {
    let mut framed = black_box(strategy.build());

    for _ in 0..N {
        write(&mut framed);
    }
}

#[divan::bench(args = STRATEGIES, consts = [1, 128])]
fn lifetime_duplex<const N: usize>(strategy: Strategy) {
    let mut framed = black_box(strategy.build());

    for _ in 0..N {
        duplex(&mut framed);
    }
}

fn main() {
    divan::main();
}
