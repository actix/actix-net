//! Tests for framed reads, writes, and transport state.

use std::{
    collections::VecDeque,
    io,
    pin::Pin,
    task::{Context, Poll},
};

use actix_codec::{AsyncWrite, BytesCodec, Decoder, Encoder, Framed, FramedParts, LinesCodec};
use bytes::{Bytes, BytesMut};
use futures_sink::Sink;
use tokio_test::{assert_pending, assert_ready, task};

#[test]
fn accessors_modify_the_underlying_io_and_codec() {
    let mut framed = Framed::new(1, LinesCodec::new());

    assert_eq!(*framed.io_ref(), 1);

    *framed.io_mut() = 2;
    *Pin::new(&mut framed).io_pin() = 3;
    *framed.codec_mut() = LinesCodec::new_with_max_length(7);

    assert_eq!(*framed.io_ref(), 3);
    assert_eq!(framed.codec_ref().max_length(), 7);
    assert!(framed.is_read_buf_empty());
    assert!(framed.is_write_buf_empty());
    assert!(!framed.is_write_buf_full());
    assert!(framed.is_write_ready());
}

#[test]
fn parts_and_maps_preserve_buffers_and_transform_values() {
    let mut parts = FramedParts::with_read_buf(
        1,
        LinesCodec::new_with_max_length(7),
        BytesMut::from("read"),
    );
    parts.write_buf.extend_from_slice(b"write");

    let framed = Framed::from_parts(parts)
        .into_map_io(|io| io + 1)
        .into_map_codec(|codec| LinesCodec::new_with_max_length(codec.max_length() + 1));

    assert_eq!(framed.codec_ref().max_length(), 8);

    let parts = framed.replace_codec(BytesCodec).into_parts();

    assert_eq!(parts.io, 2);
    assert_eq!(parts.read_buf, "read");
    assert_eq!(parts.write_buf, "write");
}

#[test]
fn maps_can_move_captured_values() {
    let io = Vec::from(b"output");
    let codec = Box::new(LinesCodec::new_with_max_length(7));

    let parts = Framed::new((), BytesCodec)
        .into_map_io(|_| io)
        .into_map_codec(|_| codec)
        .into_parts();

    assert_eq!(parts.io, b"output");
    assert_eq!(parts.codec.max_length(), 7);
}

#[test]
fn debug_shows_buffer_lengths_and_flags_without_payloads() {
    let mut parts = FramedParts::with_read_buf(42, BytesCodec, BytesMut::from("private input"));
    parts.write_buf.extend_from_slice(b"secret output!");

    let debug = format!("{:?}", Framed::from_parts(parts));

    assert!(debug.contains("io: 42"));
    assert!(debug.contains("codec: BytesCodec"));
    assert!(debug.contains("read_buf_len: 13"));
    assert!(debug.contains("write_buf_len: 14"));
    assert!(debug.contains("flags: Flags(READABLE)"));
    assert!(!debug.contains("private input"));
    assert!(!debug.contains("secret output!"));
}

#[test]
fn buffers_allocate_independently_on_first_use() {
    let parts = Framed::new((), LinesCodec::new()).into_parts();
    assert_eq!(parts.read_buf.capacity(), 0);
    assert_eq!(parts.write_buf.capacity(), 0);

    let (io, _handle) = tokio_test::io::Builder::new().build_with_handle();
    let mut reader = Framed::new(io, LinesCodec::new());
    assert_pending!(task::spawn(&mut reader).poll_next());

    let parts = reader.into_parts();
    assert!(parts.read_buf.capacity() >= 8 * 1024);
    assert_eq!(parts.write_buf.capacity(), 0);

    let mut writer = Framed::new((), LinesCodec::new());
    Pin::new(&mut writer).write("hello").unwrap();

    let parts = writer.into_parts();
    assert_eq!(parts.read_buf.capacity(), 0);
    assert!(parts.write_buf.capacity() >= 8 * 1024);
}

#[test]
fn buffers_grow_only_below_the_low_water_mark() {
    for remaining in [0, 1023, 1024, 1025] {
        let (io, _handle) = tokio_test::io::Builder::new().build_with_handle();
        let mut parts = FramedParts::new(io, LinesCodec::new());
        let len = 2048 - remaining;

        for buf in [&mut parts.read_buf, &mut parts.write_buf] {
            *buf = BytesMut::with_capacity(2048);
            buf.resize(len, b'x');
        }

        let mut framed = Framed::from_parts(parts);

        // Keep the incomplete line in the read buffer and queue a line without flushing.
        assert_pending!(task::spawn(&mut framed).poll_next());
        Pin::new(&mut framed).write("y").unwrap();

        let parts = framed.into_parts();

        for buf in [parts.read_buf, parts.write_buf] {
            if remaining < 1024 {
                assert!(buf.capacity() >= len + (8192 - remaining));
            } else {
                assert_eq!(buf.capacity(), 2048);
            }
        }
    }
}

#[test]
fn prefilled_frame_is_ready_without_another_read() {
    // Keep the reader open without sending more data.
    let (io, _handle) = tokio_test::io::Builder::new().build_with_handle();
    let parts = FramedParts::with_read_buf(io, LinesCodec::new(), BytesMut::from("ok\n"));
    let mut framed = task::spawn(Framed::from_parts(parts));

    let item = assert_ready!(framed.poll_next());
    assert_eq!(item.unwrap().unwrap(), "ok");
}

#[test]
fn prefilled_frame_in_public_read_buf_is_ready() {
    let (io, _handle) = tokio_test::io::Builder::new().build_with_handle();
    let mut parts = FramedParts::new(io, LinesCodec::new());
    parts.read_buf.extend_from_slice(b"ok\n");
    let mut framed = task::spawn(Framed::from_parts(parts));

    let item = assert_ready!(framed.poll_next());
    assert_eq!(item.unwrap().unwrap(), "ok");
}

#[test]
fn prefilled_frame_waits_for_missing_bytes() {
    let (io, mut handle) = tokio_test::io::Builder::new().build_with_handle();
    let parts = FramedParts::with_read_buf(io, LinesCodec::new(), BytesMut::from("pre"));
    let mut framed = task::spawn(Framed::from_parts(parts));

    assert_pending!(framed.poll_next());

    handle.read(b"fix\n");

    let item = assert_ready!(framed.poll_next());
    assert_eq!(item.unwrap().unwrap(), "prefix");
}

#[test]
fn transformations_preserve_readable_and_eof_state() {
    let io = tokio_test::io::Builder::new()
        .read(b"first\nsecond\nlast")
        .build();
    let mut framed = task::spawn(Framed::new(io, LinesCodec::new()));

    assert_eq!(assert_ready!(framed.poll_next()).unwrap().unwrap(), "first");

    let mut framed = task::spawn(
        Framed::from_parts(framed.into_inner().into_parts())
            .into_map_io(Box::new)
            .into_map_codec(|_| LinesCodec::new())
            .replace_codec(LinesCodec::new()),
    );

    assert_eq!(
        assert_ready!(framed.poll_next()).unwrap().unwrap(),
        "second"
    );
    assert_eq!(assert_ready!(framed.poll_next()).unwrap().unwrap(), "last");

    let mut framed = task::spawn(
        Framed::from_parts(framed.into_inner().into_parts())
            .into_map_io(Box::new)
            .into_map_codec(|_| LinesCodec::new())
            .replace_codec(LinesCodec::new()),
    );

    assert!(assert_ready!(framed.poll_next()).is_none());
    assert!(assert_ready!(framed.poll_next()).is_none());
}

struct CountEof {
    calls: usize,
    final_frames: usize,
}

impl Decoder for CountEof {
    type Item = ();
    type Error = io::Error;

    fn decode(&mut self, _: &mut BytesMut) -> io::Result<Option<()>> {
        Ok(None)
    }

    fn decode_eof(&mut self, _: &mut BytesMut) -> io::Result<Option<()>> {
        self.calls += 1;
        Ok((self.calls <= self.final_frames).then_some(()))
    }
}

#[test]
fn repeated_next_item_does_not_finalize_the_same_eof_twice() {
    for final_frames in [0, 2] {
        let codec = CountEof {
            calls: 0,
            final_frames,
        };
        let mut framed = task::spawn(Framed::new(&b""[..], codec));

        framed.enter(|cx, mut framed| {
            for _ in 0..final_frames {
                assert_ready!(framed.as_mut().next_item(cx))
                    .unwrap()
                    .unwrap();
            }

            assert!(assert_ready!(framed.as_mut().next_item(cx)).is_none());
            assert!(assert_ready!(framed.as_mut().next_item(cx)).is_none());
        });

        assert_eq!(framed.codec_ref().calls, final_frames + 1);
    }
}

#[test]
fn unrecoverable_decode_error_is_returned_once() {
    let mut framed = task::spawn(Framed::new(
        &b"abc\nx\n"[..],
        LinesCodec::new_with_max_length(2),
    ));

    let first = assert_ready!(framed.poll_next());
    assert_eq!(
        first.unwrap().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );

    let second = assert_ready!(framed.poll_next());
    assert!(second.is_none(), "got {second:?}");
}

#[test]
fn unrecoverable_decode_eof_error_is_returned_once() {
    struct IncompleteFrame;

    impl Decoder for IncompleteFrame {
        type Item = ();
        type Error = io::Error;

        fn decode(&mut self, _: &mut BytesMut) -> io::Result<Option<()>> {
            Ok(None)
        }
    }

    let mut framed = task::spawn(Framed::new(&b"x"[..], IncompleteFrame));

    let first = assert_ready!(framed.poll_next());
    assert!(first.unwrap().is_err());

    let second = assert_ready!(framed.poll_next());
    assert!(second.is_none(), "got {second:?}");
}

#[test]
fn read_error_is_returned() {
    let io = tokio_test::io::Builder::new()
        .read_error(io::ErrorKind::ConnectionReset.into())
        .build();
    let mut framed = task::spawn(Framed::new(io, BytesCodec));

    assert_eq!(
        assert_ready!(framed.poll_next())
            .unwrap()
            .unwrap_err()
            .kind(),
        io::ErrorKind::ConnectionReset
    );
}

#[test]
fn read_error_preserves_partial_frame() {
    let io = tokio_test::io::Builder::new()
        .read(b"part")
        .read_error(io::ErrorKind::Interrupted.into())
        .read(b"ial\n")
        .build();
    let mut framed = task::spawn(Framed::new(io, LinesCodec::new()));

    let err = assert_ready!(framed.poll_next()).unwrap().unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert!(!framed.is_read_buf_empty());

    let line = assert_ready!(framed.poll_next()).unwrap().unwrap();
    assert_eq!(line, "partial");
    assert!(assert_ready!(framed.poll_next()).is_none());
}

#[test]
fn decode_errors_are_returned_before_and_at_eof() {
    for input in [&b"\xff\n"[..], &b"\xff"[..]] {
        let io = tokio_test::io::Builder::new().read(input).build();
        let mut framed = task::spawn(Framed::new(io, LinesCodec::new()));

        assert_eq!(
            assert_ready!(framed.poll_next())
                .unwrap()
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }
}

#[test]
fn pending_read_resumes_when_more_data_arrives() {
    let (io, mut handle) = tokio_test::io::Builder::new()
        .read(b"part")
        .build_with_handle();
    let mut framed = task::spawn(Framed::new(io, LinesCodec::new()));

    assert_pending!(framed.poll_next());

    handle.read(b"ial\n");

    assert_eq!(
        assert_ready!(framed.poll_next()).unwrap().unwrap(),
        "partial"
    );
}

#[test]
fn new_codec_can_consume_a_previous_partial_frame() {
    use tokio_test::io::Mock;

    fn check(change: fn(Framed<Mock, LinesCodec>) -> Framed<Mock, BytesCodec>) {
        let (io, _handle) = tokio_test::io::Builder::new()
            .read(b"ok")
            .build_with_handle();
        let mut framed = task::spawn(Framed::new(io, LinesCodec::new()));

        assert_pending!(framed.poll_next());
        assert!(!framed.is_read_buf_empty());

        let mut framed = task::spawn(change(framed.into_inner()));

        let item = assert_ready!(framed.poll_next());
        assert_eq!(item.unwrap().unwrap(), "ok");
    }

    check(|framed| framed.into_map_codec(|_| BytesCodec));
    check(|framed| framed.replace_codec(BytesCodec));
}

#[test]
fn read_buffer_grows_for_large_frames() {
    let line = "a".repeat(16 * 1024);
    let mut input = line.clone();
    input.push('\n');

    let io = tokio_test::io::Builder::new()
        .read(input.as_bytes())
        .build();
    let mut framed = task::spawn(Framed::new(io, LinesCodec::new()));

    assert_eq!(assert_ready!(framed.poll_next()).unwrap().unwrap(), line);
}

#[derive(Debug)]
enum Action {
    Write(Poll<io::Result<usize>>),
    Flush(Poll<io::Result<()>>),
    Shutdown(Poll<io::Result<()>>),
}

#[derive(Default)]
struct ScriptedWriter {
    actions: VecDeque<Action>,
    written: Vec<u8>,
}

impl ScriptedWriter {
    fn new() -> Self {
        Self::default()
    }

    fn then(mut self, action: Action) -> Self {
        self.actions.push_back(action);

        self
    }

    fn write(self, len: usize) -> Self {
        self.then(Action::Write(Poll::Ready(Ok(len))))
    }

    fn write_pending(self) -> Self {
        self.then(Action::Write(Poll::Pending))
    }

    fn write_error(self, kind: io::ErrorKind) -> Self {
        self.then(Action::Write(Poll::Ready(Err(kind.into()))))
    }

    fn flush_ok(self) -> Self {
        self.then(Action::Flush(Poll::Ready(Ok(()))))
    }

    fn flush_pending(self) -> Self {
        self.then(Action::Flush(Poll::Pending))
    }

    fn flush_error(self, kind: io::ErrorKind) -> Self {
        self.then(Action::Flush(Poll::Ready(Err(kind.into()))))
    }

    fn shutdown_ok(self) -> Self {
        self.then(Action::Shutdown(Poll::Ready(Ok(()))))
    }

    fn shutdown_pending(self) -> Self {
        self.then(Action::Shutdown(Poll::Pending))
    }

    fn shutdown_error(self, kind: io::ErrorKind) -> Self {
        self.then(Action::Shutdown(Poll::Ready(Err(kind.into()))))
    }
}

impl Drop for ScriptedWriter {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(
                self.actions.is_empty(),
                "unconsumed actions: {:?}",
                self.actions
            );
        }
    }
}

impl AsyncWrite for ScriptedWriter {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = match self.actions.pop_front() {
            Some(Action::Write(result)) => result,
            Some(next) => panic!("unexpected poll_write, expected {next:?}"),
            None => panic!("unexpected poll_write, script exhausted"),
        };

        if let Poll::Ready(Ok(len)) = result {
            self.written.extend_from_slice(&buf[..len]);
        }

        result
    }

    fn poll_flush(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.actions.pop_front() {
            Some(Action::Flush(result)) => result,
            Some(next) => panic!("unexpected poll_flush, expected {next:?}"),
            None => panic!("unexpected poll_flush, script exhausted"),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.actions.pop_front() {
            Some(Action::Shutdown(result)) => result,
            Some(next) => panic!("unexpected poll_shutdown, expected {next:?}"),
            None => panic!("unexpected poll_shutdown, script exhausted"),
        }
    }
}

#[test]
fn partial_writes_preserve_remaining_bytes_while_pending() {
    let io = ScriptedWriter::new()
        .write(2)
        .write_pending()
        .write(3)
        .flush_pending()
        .flush_ok();
    let framed = Framed::from_parts(FramedParts::new(io, BytesCodec));

    task::spawn(framed).enter(|cx, mut framed| {
        assert_ready!(framed.as_mut().poll_ready(cx)).unwrap();
        framed
            .as_mut()
            .start_send(Bytes::from_static(b"hello"))
            .unwrap();

        assert_pending!(framed.as_mut().poll_flush(cx));
        assert_eq!(framed.io_ref().written, b"he");
        assert!(!framed.is_write_buf_empty());

        assert_pending!(framed.as_mut().poll_flush(cx));
        assert!(framed.is_write_buf_empty());

        assert_ready!(framed.as_mut().poll_flush(cx)).unwrap();
        assert_eq!(framed.io_ref().written, b"hello");
    });
}

#[test]
fn write_errors_preserve_unsent_bytes() {
    fn check(io: ScriptedWriter, expected: io::ErrorKind) {
        let mut task = task::spawn(Framed::new(io, BytesCodec));

        task.enter(|cx, mut framed| {
            assert_ready!(framed.as_mut().poll_ready(cx)).unwrap();
            framed
                .as_mut()
                .start_send(Bytes::from_static(b"hello"))
                .unwrap();

            assert_eq!(
                assert_ready!(framed.as_mut().poll_flush(cx))
                    .unwrap_err()
                    .kind(),
                expected
            );
        });

        assert_eq!(task.into_inner().into_parts().write_buf, "hello");
    }

    check(ScriptedWriter::new().write(0), io::ErrorKind::WriteZero);
    check(
        ScriptedWriter::new().write_error(io::ErrorKind::BrokenPipe),
        io::ErrorKind::BrokenPipe,
    );
}

#[test]
fn underlying_flush_error_is_returned() {
    let io = ScriptedWriter::new().flush_error(io::ErrorKind::BrokenPipe);
    let framed = Framed::new(io, BytesCodec);

    task::spawn(framed).enter(|cx, mut framed| {
        assert_eq!(
            assert_ready!(framed.as_mut().poll_flush(cx))
                .unwrap_err()
                .kind(),
            io::ErrorKind::BrokenPipe
        );
    });
}

#[test]
fn close_drains_queued_bytes_without_an_explicit_flush() {
    let io = ScriptedWriter::new().write(5).flush_ok().shutdown_ok();
    let framed = Framed::new(io, BytesCodec);

    task::spawn(framed).enter(|cx, mut sink| {
        assert_ready!(sink.as_mut().poll_ready(cx)).unwrap();
        sink.as_mut()
            .start_send(Bytes::from_static(b"hello"))
            .unwrap();

        assert_ready!(sink.as_mut().poll_close(cx)).unwrap();
        assert_eq!(sink.io_ref().written, b"hello");
        assert!(sink.is_write_buf_empty());
    });
}

#[test]
fn close_resumes_a_pending_write_and_propagates_errors() {
    let io = ScriptedWriter::new()
        .write(2)
        .write_pending()
        .write_error(io::ErrorKind::BrokenPipe);
    let mut task = task::spawn(Framed::new(io, BytesCodec));

    task.enter(|cx, mut framed| {
        assert_ready!(framed.as_mut().poll_ready(cx)).unwrap();
        framed
            .as_mut()
            .start_send(Bytes::from_static(b"hello"))
            .unwrap();

        assert_pending!(framed.as_mut().poll_close(cx));
        assert_eq!(framed.io_ref().written, b"he");

        let err = assert_ready!(framed.as_mut().poll_close(cx)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
    });

    assert_eq!(task.into_inner().into_parts().write_buf, "llo");
}

#[test]
fn close_resumes_pending_shutdown_without_flushing_again() {
    let io = ScriptedWriter::new()
        .flush_pending()
        .flush_ok()
        .shutdown_pending()
        .shutdown_pending()
        .shutdown_ok();
    let framed = Framed::new(io, BytesCodec);

    task::spawn(framed).enter(|cx, mut framed| {
        assert_pending!(framed.as_mut().poll_close(cx));
        assert_eq!(framed.io_ref().actions.len(), 4);

        assert_pending!(framed.as_mut().poll_close(cx));
        assert_eq!(framed.io_ref().actions.len(), 2);

        assert_pending!(framed.as_mut().poll_close(cx));
        assert_ready!(framed.as_mut().poll_close(cx)).unwrap();
    });
}

#[test]
fn close_flushes_output_queued_during_shutdown() {
    let io = ScriptedWriter::new()
        .flush_ok()
        .shutdown_pending()
        .write(4)
        .flush_pending()
        .flush_ok()
        .shutdown_ok();
    let framed = Framed::new(io, BytesCodec);

    task::spawn(framed).enter(|cx, mut framed| {
        assert_pending!(framed.as_mut().poll_close(cx));
        framed.as_mut().write(Bytes::from_static(b"late")).unwrap();

        assert_pending!(framed.as_mut().poll_close(cx));
        assert_eq!(framed.io_ref().written, b"late");
        assert!(framed.is_write_buf_empty());

        assert_ready!(framed.as_mut().poll_close(cx)).unwrap();
    });
}

#[test]
fn close_propagates_write_errors_during_shutdown() {
    let io = ScriptedWriter::new()
        .flush_ok()
        .shutdown_pending()
        .write_error(io::ErrorKind::ConnectionReset);
    let mut task = task::spawn(Framed::new(io, BytesCodec));

    task.enter(|cx, mut framed| {
        assert_pending!(framed.as_mut().poll_close(cx));
        framed.as_mut().write(Bytes::from_static(b"late")).unwrap();

        let err = assert_ready!(framed.as_mut().poll_close(cx)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::ConnectionReset);
    });

    assert_eq!(task.into_inner().into_parts().write_buf, "late");
}

#[test]
fn close_returns_flush_error_without_shutdown() {
    let io = ScriptedWriter::new().flush_error(io::ErrorKind::BrokenPipe);
    let framed = Framed::new(io, BytesCodec);

    task::spawn(framed).enter(|cx, mut framed| {
        assert_eq!(
            assert_ready!(framed.as_mut().poll_close(cx))
                .unwrap_err()
                .kind(),
            io::ErrorKind::BrokenPipe
        );
    });
}

#[test]
fn close_returns_shutdown_error_after_flush() {
    let io = ScriptedWriter::new()
        .flush_ok()
        .shutdown_error(io::ErrorKind::ConnectionReset);
    let framed = Framed::new(io, BytesCodec);

    task::spawn(framed).enter(|cx, mut framed| {
        assert_eq!(
            assert_ready!(framed.as_mut().poll_close(cx))
                .unwrap_err()
                .kind(),
            io::ErrorKind::ConnectionReset
        );
    });
}

struct RejectEncoder;

impl Encoder<Bytes> for RejectEncoder {
    type Error = io::Error;

    fn encode(&mut self, _: Bytes, _: &mut BytesMut) -> io::Result<()> {
        Err(io::ErrorKind::InvalidInput.into())
    }
}

#[test]
fn write_buffers_bytes_and_returns_encoder_errors_without_a_writer() {
    let mut framed = Framed::new((), BytesCodec);

    Pin::new(&mut framed)
        .write(Bytes::from_static(b"queued"))
        .unwrap();

    let mut framed = framed.replace_codec(RejectEncoder);
    let err = Pin::new(&mut framed)
        .write(Bytes::from_static(b"rejected"))
        .unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(framed.into_parts().write_buf, "queued");
}

#[test]
fn encode_error_is_returned_without_writing_to_io() {
    let framed = Framed::new(ScriptedWriter::new(), RejectEncoder);

    task::spawn(framed).enter(|cx, mut framed| {
        assert_ready!(framed.as_mut().poll_ready(cx)).unwrap();
        let err = framed
            .as_mut()
            .start_send(Bytes::from_static(b"foo"))
            .unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(framed.is_write_buf_empty());
    });
}

#[test]
fn write_buffer_reports_high_water_mark() {
    let framed = Framed::new(ScriptedWriter::new(), BytesCodec);

    task::spawn(framed).enter(|cx, mut framed| {
        assert_ready!(framed.as_mut().poll_ready(cx)).unwrap();
        framed
            .as_mut()
            .start_send(Bytes::from(vec![0; 8 * 1024 - 1]))
            .unwrap();

        assert!(!framed.is_write_buf_full());
        assert!(framed.is_write_ready());

        assert_ready!(framed.as_mut().poll_ready(cx)).unwrap();
        framed
            .as_mut()
            .start_send(Bytes::from_static(b"x"))
            .unwrap();

        assert!(framed.is_write_buf_full());
        assert!(!framed.is_write_ready());

        framed.as_mut().write(Bytes::from_static(b"y")).unwrap();

        assert!(framed.is_write_buf_full());
        assert!(!framed.is_write_ready());
    });
}

#[test]
fn poll_ready_drains_a_full_buffer_before_accepting_more_bytes() {
    const FRAMES: u32 = 2048;

    let expected = (0..=FRAMES).flat_map(u32::to_be_bytes).collect::<Vec<_>>();
    let io = ScriptedWriter::new()
        .write_pending()
        .write(2048)
        .write(2048)
        .write(2048)
        .write(2048)
        .flush_ok()
        .write(4)
        .flush_ok();
    let framed = Framed::new(io, BytesCodec);

    task::spawn(framed).enter(|cx, mut sink| {
        for i in 0..FRAMES {
            assert_ready!(sink.as_mut().poll_ready(cx)).unwrap();
            sink.as_mut()
                .start_send(Bytes::copy_from_slice(&i.to_be_bytes()))
                .unwrap();
        }

        assert!(sink.is_write_buf_full());
        assert_pending!(sink.as_mut().poll_ready(cx));
        assert!(sink.io_ref().written.is_empty());
        assert!(!sink.is_write_ready());

        assert_ready!(sink.as_mut().poll_ready(cx)).unwrap();
        assert_eq!(sink.io_ref().written, expected[..8 * 1024]);
        assert!(sink.is_write_buf_empty());
        assert!(sink.is_write_ready());
        assert_eq!(sink.io_ref().actions.len(), 2);

        sink.as_mut()
            .start_send(Bytes::copy_from_slice(&FRAMES.to_be_bytes()))
            .unwrap();

        assert_ready!(sink.as_mut().poll_flush(cx)).unwrap();
        assert_eq!(sink.io_ref().written, expected);
        assert!(sink.is_write_buf_empty());
    });
}
