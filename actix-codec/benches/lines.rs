//! These benchmarks compare Actix and Tokio line codecs with fresh and reused buffers.

use std::{fmt::Debug, hint::black_box};

use actix_codec::{Decoder, Encoder, LinesCodec};
use bytes::BytesMut;
use criterion::{criterion_group, criterion_main, Criterion};
use tokio_util::codec::LinesCodec as TokioLinesCodec;

const INPUT: &str = include_str!("lorem.txt");
const PARTIAL_CHUNK: [u8; 64] = [b'a'; 64];
const PARTIAL_CHUNKS: usize = 128;

fn decode_all<C>(codec: &mut C, buf: &mut BytesMut) -> usize
where
    C: Decoder<Item = String>,
    C::Error: Debug,
{
    let mut count = 0;
    while let Some(line) = codec.decode_eof(buf).unwrap() {
        black_box(line);
        count += 1;
    }

    assert!(buf.is_empty());
    count
}

fn bench_decode<C>(c: &mut Criterion, name: &str, new: fn() -> C, bounded: fn(usize) -> C)
where
    C: Decoder<Item = String> + Clone,
    C::Error: Debug,
{
    let crlf = INPUT.replace('\n', "\r\n");
    let limit = INPUT.lines().map(str::len).max().unwrap();
    let count = INPUT.lines().count();

    for (case, codec, input) in [
        ("lines decode", new(), INPUT),
        ("lines decode bounded", bounded(limit), INPUT),
        ("lines decode CRLF", new(), crlf.as_str()),
    ] {
        // Check the contents once outside the timed loop.
        let mut check = codec.clone();
        let mut buf = BytesMut::from(input);
        for expected in INPUT.lines() {
            assert_eq!(check.decode_eof(&mut buf).unwrap().unwrap(), expected);
        }
        assert!(check.decode_eof(&mut buf).unwrap().is_none());
        assert!(buf.is_empty());

        c.bench_function(&format!("{case}/{name}"), |b| {
            b.iter(|| {
                let mut buf = BytesMut::from(input);
                assert_eq!(decode_all(&mut codec.clone(), &mut buf), count);
            });
        });
    }

    c.bench_function(&format!("lines decode reuse/{name}"), |b| {
        let mut codec = new();
        let mut buf = BytesMut::with_capacity(INPUT.len());

        b.iter(|| {
            buf.extend_from_slice(INPUT.as_bytes());
            assert_eq!(decode_all(&mut codec, &mut buf), count);
        });
    });

    c.bench_function(&format!("lines decode partial/{name}"), |b| {
        let len = PARTIAL_CHUNK.len() * PARTIAL_CHUNKS;

        b.iter(|| {
            let mut codec = new();
            let mut buf = BytesMut::with_capacity(len + 1);

            for _ in 0..PARTIAL_CHUNKS {
                buf.extend_from_slice(&PARTIAL_CHUNK);
                assert!(codec.decode(&mut buf).unwrap().is_none());
            }

            buf.extend_from_slice(b"\n");
            let line = codec.decode(&mut buf).unwrap().unwrap();
            assert_eq!(black_box(line).len(), len);
            assert!(buf.is_empty());
        });
    });
}

fn bench_encode<C>(c: &mut Criterion, name: &str, new: fn() -> C)
where
    C: Encoder<&'static str>,
    C::Error: Debug,
{
    c.bench_function(&format!("lines encode/{name}"), |b| {
        b.iter(|| {
            let mut buf = BytesMut::new();
            new().encode("123", &mut buf).unwrap();
            assert_eq!(black_box(&buf[..]), b"123\n");
        });
    });

    c.bench_function(&format!("lines encode reuse/{name}"), |b| {
        let mut codec = new();
        let mut buf = BytesMut::with_capacity(4);

        b.iter(|| {
            buf.clear();
            codec.encode("123", &mut buf).unwrap();
            assert_eq!(black_box(&buf[..]), b"123\n");
        });
    });
}

fn bench_lines_codec(c: &mut Criterion) {
    c.bench_function("lines decode overlong/actix", |b| {
        // Reuse the input because Actix leaves overlong lines in the buffer.
        let mut buf = BytesMut::new();
        buf.resize(64 * 1024, b'a');
        buf.extend_from_slice(b"\n");

        b.iter(|| {
            let mut codec = LinesCodec::new_with_max_length(128);
            codec.decode(black_box(&mut buf)).unwrap_err()
        });
    });

    bench_decode(c, "actix", LinesCodec::new, LinesCodec::new_with_max_length);
    bench_decode(
        c,
        "tokio",
        TokioLinesCodec::new,
        TokioLinesCodec::new_with_max_length,
    );

    bench_encode(c, "actix", LinesCodec::new);
    bench_encode(c, "tokio", TokioLinesCodec::new);
}

criterion_group!(benches, bench_lines_codec);
criterion_main!(benches);
