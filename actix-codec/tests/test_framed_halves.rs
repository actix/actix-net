//! Tests for one-way transports with a decoder or an encoder.

use std::io;

use actix_codec::{Decoder, Encoder, Framed, LinesCodec};
use bytes::BytesMut;
use futures_sink::Sink;
use tokio_test::{assert_ready, task};

struct ReadCodec(LinesCodec);

impl Decoder for ReadCodec {
    type Item = String;
    type Error = io::Error;

    fn decode(&mut self, src: &mut BytesMut) -> io::Result<Option<String>> {
        self.0.decode(src)
    }
}

struct WriteCodec;

impl Encoder<&[u8]> for WriteCodec {
    type Error = io::Error;

    fn encode(&mut self, item: &[u8], dst: &mut BytesMut) -> io::Result<()> {
        dst.extend_from_slice(item);
        Ok(())
    }
}

#[test]
fn read_half_with_decoder_only() {
    let io = tokio_test::io::Builder::new().read(b"hello\n").build();
    let (read, _write) = tokio::io::split(io);
    let mut framed = task::spawn(Framed::new(read, ReadCodec(LinesCodec::new())));

    let item = assert_ready!(framed.poll_next());
    assert_eq!(item.unwrap().unwrap(), "hello");
    assert!(assert_ready!(framed.poll_next()).is_none());
}

#[test]
fn close_drains_write_half_with_encoder_only() {
    let io = tokio_test::io::Builder::new().write(b"hello\n").build();
    let (_read, write) = tokio::io::split(io);
    let framed = Framed::new(write, WriteCodec);

    task::spawn(framed).enter(|cx, mut framed| {
        assert_ready!(framed.as_mut().poll_ready(cx)).unwrap();
        framed.as_mut().start_send(&b"hello\n"[..]).unwrap();
        assert!(!framed.is_write_buf_empty());

        assert_ready!(framed.as_mut().poll_close(cx)).unwrap();
        assert!(framed.is_write_buf_empty());
    });
}
