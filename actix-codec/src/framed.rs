use std::{
    fmt, io,
    pin::Pin,
    task::{Context, Poll},
};

use bitflags::bitflags;
use bytes::{Buf, BytesMut};
use futures_core::{ready, Stream};
use futures_sink::Sink;
use pin_project_lite::pin_project;

use crate::{AsyncRead, AsyncWrite, Decoder, Encoder};

/// Low-water mark
const LW: usize = 1024;
/// High-water mark
const HW: usize = 8 * 1024;

#[inline]
fn reserve_buffer(buf: &mut BytesMut) {
    let remaining = buf.capacity() - buf.len();

    if remaining < LW {
        // reserve counts from the current length, so the minimum capacity after this
        // call is len + (HW - remaining). The buffer can grow more than requested.
        buf.reserve(HW - remaining);
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy)]
    struct Flags: u8 {
        const EOF = 0b0001;
        const READABLE = 0b0010;
        const DECODE_ERROR = 0b0100;
        const SHUTTING_DOWN = 0b1000;
    }
}

pin_project! {
    /// A transport that buffers bytes and uses a codec to read or write frames.
    ///
    /// - `Framed<T, U>` implements [`Stream`] when `T` implements [`AsyncRead`] and `U` implements
    ///   [`Decoder`]. Each item is a decoded frame or an error.
    /// - It implements [`Sink<I>`](Sink) when `T` implements [`AsyncWrite`] and `U` implements
    ///   [`Encoder<I>`](Encoder).
    ///
    /// These implementations are independent. You can pair a read half with a decoder alone or a
    /// write half with an encoder alone. A bidirectional transport can send and receive different
    /// frame types.
    ///
    /// [`Stream::poll_next()`] calls [`Self::next_item()`] to read a frame. [`Sink::start_send()`]
    /// calls [`Self::write()`] to queue a frame for [`Self::flush()`] or [`Self::close()`].
    ///
    /// The read buffer holds bytes until the decoder consumes them. The write buffer holds encoded
    /// bytes until the transport writes them to the I/O object. At 8 KiB of queued output,
    /// [`Sink::poll_ready()`] starts a [flush](Self::flush) to apply backpressure. A single frame
    /// can exceed this threshold. Use a codec that enforces a size limit if your protocol
    /// needs one.
    pub struct Framed<T, U> {
        #[pin]
        io: T,
        codec: U,
        flags: Flags,
        read_buf: BytesMut,
        write_buf: BytesMut,
    }
}

impl<T, U> Framed<T, U> {
    /// Creates a framed transport from an I/O object and a codec.
    ///
    /// The first read attempt reserves 8 KiB for the read buffer. The first call to
    /// [`Self::write()`] reserves 8 KiB for the write buffer. A one-way transport allocates
    /// only the buffer it uses.
    ///
    /// Use [`Self::from_parts()`] to supply buffered data or preallocated buffers.
    pub fn new(io: T, codec: U) -> Framed<T, U> {
        Self::from_parts(FramedParts::new(io, codec))
    }
}

impl<T, U> Framed<T, U> {
    /// Returns a reference to the underlying codec.
    pub fn codec_ref(&self) -> &U {
        &self.codec
    }

    /// Returns a mutable reference to the underlying codec. If the decoder needs more input,
    /// changing it through this reference leaves the transport waiting for more bytes.
    ///
    /// To let a new codec process buffered input before the next read, use
    /// [`Self::replace_codec()`].
    pub fn codec_mut(&mut self) -> &mut U {
        &mut self.codec
    }

    /// Returns a reference to the underlying I/O object.
    ///
    /// Direct reads or writes bypass the buffers and can corrupt the sequence of frames.
    pub fn io_ref(&self) -> &T {
        &self.io
    }

    /// Returns a mutable reference to the underlying I/O object.
    ///
    /// Direct reads or writes bypass the buffers and can corrupt the sequence of frames.
    pub fn io_mut(&mut self) -> &mut T {
        &mut self.io
    }

    /// Returns a pinned mutable reference to the underlying I/O object.
    ///
    /// Direct reads or writes bypass the buffers and can corrupt the sequence of frames.
    pub fn io_pin(self: Pin<&mut Self>) -> Pin<&mut T> {
        self.project().io
    }

    /// Returns `true` if the read buffer is empty.
    pub fn is_read_buf_empty(&self) -> bool {
        self.read_buf.is_empty()
    }

    /// Returns `true` if the write buffer is empty.
    pub fn is_write_buf_empty(&self) -> bool {
        self.write_buf.is_empty()
    }

    /// Returns `true` if the write buffer contains at least 8 KiB of encoded data.
    ///
    /// At this threshold, [`Sink::poll_ready()`] applies backpressure. Direct calls to
    /// [`Self::write()`] can still queue more bytes.
    pub fn is_write_buf_full(&self) -> bool {
        self.write_buf.len() >= HW
    }

    /// Returns `true` if the write buffer contains less than 8 KiB of encoded data.
    ///
    /// This checks only the buffer length. If it returns `false`, [`Sink::poll_ready()`] calls
    /// [`Self::flush()`] before accepting another item.
    pub fn is_write_ready(&self) -> bool {
        !self.is_write_buf_full()
    }

    /// Replaces the codec and preserves both buffers and the read state.
    ///
    /// The new codec can decode buffered input before the next read. At EOF, it can use
    /// [`Decoder::decode_eof()`] to consume bytes left by the previous codec, even if that
    /// codec returned `Ok(None)`.
    ///
    /// Replacing the codec does not clear a terminal decoder error. Queued output keeps its
    /// original encoding.
    pub fn replace_codec<U2>(self, codec: U2) -> Framed<T, U2> {
        self.into_map_codec(|_| codec)
    }

    /// Transforms the I/O object and preserves the codec, both buffers, and the read state.
    pub fn into_map_io<F, T2>(self, f: F) -> Framed<T2, U>
    where
        F: FnOnce(T) -> T2,
    {
        Framed {
            io: f(self.io),
            codec: self.codec,
            flags: self.flags,
            read_buf: self.read_buf,
            write_buf: self.write_buf,
        }
    }

    /// Transforms the codec and preserves both buffers and the read state.
    ///
    /// The closure runs once and can move captured values into the new codec.
    /// Buffered input and output follow the same rules as for [`Self::replace_codec()`].
    pub fn into_map_codec<F, U2>(mut self, f: F) -> Framed<T, U2>
    where
        F: FnOnce(U) -> U2,
    {
        if !self.read_buf.is_empty() {
            self.flags.insert(Flags::READABLE);
        }

        Framed {
            io: self.io,
            codec: f(self.codec),
            flags: self.flags,
            read_buf: self.read_buf,
            write_buf: self.write_buf,
        }
    }
}

impl<T, U> Framed<T, U> {
    /// Encodes an item and queues the bytes in the write buffer.
    ///
    /// This method returns the encoder's result without performing I/O or enforcing the
    /// backpressure threshold. It works even when `T` does not implement [`AsyncWrite`].
    /// Sending the queued bytes with [`Self::flush()`] or [`Self::close()`] requires
    /// [`AsyncWrite`].
    pub fn write<I>(mut self: Pin<&mut Self>, item: I) -> Result<(), <U as Encoder<I>>::Error>
    where
        U: Encoder<I>,
    {
        let this = self.as_mut().project();
        reserve_buffer(this.write_buf);

        this.codec.encode(item, this.write_buf)
    }

    /// Polls for the next frame, reading more bytes as needed.
    ///
    /// Returns `Poll::Ready(Some(Ok(frame)))` for each frame. If the decoder needs more input and
    /// the reader is pending, this method returns [`Poll::Pending`]. The buffer retains unread
    /// bytes across pending reads and read errors.
    ///
    /// At EOF, [`Decoder::decode_eof()`] can yield final frames, one per poll. When it returns
    /// `Ok(None)`, this and subsequent polls return `Poll::Ready(None)` without calling it again.
    /// If bytes remain in the read buffer, [`Self::from_parts()`] or [`Self::replace_codec()`]
    /// allows [`Decoder::decode_eof()`] to run again without another read.
    ///
    /// Both read and decoder errors yield `Poll::Ready(Some(Err(err)))`. After a read error, the
    /// next poll can try another read. An error from [`Decoder::decode()`] or
    /// [`Decoder::decode_eof()`] ends the stream. Subsequent polls return `Poll::Ready(None)`.
    pub fn next_item(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<<U as Decoder>::Item, U::Error>>>
    where
        T: AsyncRead,
        U: Decoder,
    {
        if self.flags.contains(Flags::DECODE_ERROR) {
            return Poll::Ready(None);
        }

        loop {
            let this = self.as_mut().project();
            // Repeatedly call `decode` or `decode_eof` as long as it is "readable". Readable is
            // defined as not having returned `None`. If the upstream has returned EOF, and the
            // decoder is no longer readable, it can be assumed that the decoder will never become
            // readable again, at which point the stream is terminated.

            if this.flags.contains(Flags::READABLE) {
                if this.flags.contains(Flags::EOF) {
                    match this.codec.decode_eof(this.read_buf) {
                        Ok(Some(frame)) => return Poll::Ready(Some(Ok(frame))),
                        Ok(None) => {
                            this.flags.remove(Flags::READABLE);
                            return Poll::Ready(None);
                        }
                        Err(err) => {
                            this.flags.insert(Flags::DECODE_ERROR);
                            return Poll::Ready(Some(Err(err)));
                        }
                    }
                }

                tracing::trace!("attempting to decode a frame");

                match this.codec.decode(this.read_buf) {
                    Ok(Some(frame)) => {
                        tracing::trace!("frame decoded from buffer");
                        return Poll::Ready(Some(Ok(frame)));
                    }
                    Err(err) => {
                        this.flags.insert(Flags::DECODE_ERROR);
                        return Poll::Ready(Some(Err(err)));
                    }
                    Ok(None) => this.flags.remove(Flags::READABLE),
                }
            }

            if this.flags.contains(Flags::EOF) {
                return Poll::Ready(None);
            }

            reserve_buffer(this.read_buf);

            let cnt = match tokio_util::io::poll_read_buf(this.io, cx, this.read_buf) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(err)) => return Poll::Ready(Some(Err(err.into()))),
                Poll::Ready(Ok(cnt)) => cnt,
            };

            if cnt == 0 {
                this.flags.insert(Flags::EOF);
            }
            this.flags.insert(Flags::READABLE);
        }
    }

    /// Writes all queued bytes, then calls [`AsyncWrite::poll_flush()`] on the underlying writer.
    ///
    /// The type parameter `I` selects the error type of [`Encoder<I>`](Encoder). For example,
    /// `flush::<&str>` with [`LinesCodec`](crate::LinesCodec) also flushes queued `String` data.
    ///
    /// If a write returns [`Poll::Pending`] or an error, the buffer retains the unsent bytes. A
    /// zero-byte write with data still queued returns an [`io::ErrorKind::WriteZero`] error.
    pub fn flush<I>(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), U::Error>>
    where
        T: AsyncWrite,
        U: Encoder<I>,
    {
        let mut this = self.as_mut().project();
        tracing::trace!("flushing framed transport");

        while !this.write_buf.is_empty() {
            tracing::trace!("writing; remaining={}", this.write_buf.len());

            let n = ready!(this.io.as_mut().poll_write(cx, this.write_buf))?;

            if n == 0 {
                return Poll::Ready(Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "failed to write frame to transport",
                )
                .into()));
            }

            // remove written data
            this.write_buf.advance(n);
        }

        // Try flushing the underlying IO
        ready!(this.io.poll_flush(cx))?;

        tracing::trace!("framed transport flushed");
        Poll::Ready(Ok(()))
    }

    /// [Flushes](Self::flush) all queued output, then calls [`AsyncWrite::poll_shutdown()`].
    ///
    /// As with [`Self::flush()`], `I` selects the error type of [`Encoder<I>`](Encoder).
    ///
    /// Shutdown starts only after the flush succeeds. Poll again if either step returns
    /// [`Poll::Pending`]. Subsequent polls resume shutdown without flushing again unless new bytes
    /// are queued. In that case, this method tries to flush them and propagates any writer error.
    pub fn close<I>(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), U::Error>>
    where
        T: AsyncWrite,
        U: Encoder<I>,
    {
        if !self.is_write_buf_empty() {
            // The flush can remain pending after the last write empties the buffer.
            self.as_mut().project().flags.remove(Flags::SHUTTING_DOWN);
        }

        if !self.flags.contains(Flags::SHUTTING_DOWN) {
            ready!(self.as_mut().flush(cx))?;
            self.as_mut().project().flags.insert(Flags::SHUTTING_DOWN);
        }

        self.io_pin().poll_shutdown(cx).map_err(Into::into)
    }
}

impl<T, U> Stream for Framed<T, U>
where
    T: AsyncRead,
    U: Decoder,
{
    type Item = Result<U::Item, U::Error>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.next_item(cx)
    }
}

impl<T, U, I> Sink<I> for Framed<T, U>
where
    T: AsyncWrite,
    U: Encoder<I>,
{
    type Error = U::Error;

    fn poll_ready(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        if self.is_write_ready() {
            Poll::Ready(Ok(()))
        } else {
            self.flush(cx)
        }
    }

    fn start_send(self: Pin<&mut Self>, item: I) -> Result<(), Self::Error> {
        self.write(item)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.flush(cx)
    }

    fn poll_close(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.close(cx)
    }
}

impl<T, U> fmt::Debug for Framed<T, U>
where
    T: fmt::Debug,
    U: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Framed")
            .field("io", &self.io)
            .field("codec", &self.codec)
            .field("read_buf_len", &self.read_buf.len())
            .field("write_buf_len", &self.write_buf.len())
            .field("flags", &self.flags)
            .finish()
    }
}

impl<T, U> Framed<T, U> {
    /// Builds a [`Framed`] transport from its I/O object, codec, buffers, and read state.
    ///
    /// The transport tries to decode buffered input before reading more bytes. Encoded output
    /// stays queued. Parts from [`Self::into_parts()`] preserve the EOF and terminal decoder
    /// error flags.
    ///
    /// At EOF, if bytes remain in the read buffer, the next poll calls [`Decoder::decode_eof()`]
    /// without another read, even if it previously returned `Ok(None)`.
    ///
    /// After a terminal decoder error, [`Self::next_item()`] returns `Poll::Ready(None)` even if
    /// the read buffer still contains bytes.
    ///
    /// The I/O object and codec determine support for [`Stream`] and [`Sink`].
    pub fn from_parts(mut parts: FramedParts<T, U>) -> Framed<T, U> {
        if !parts.read_buf.is_empty() {
            parts.flags.insert(Flags::READABLE);
        }

        Framed {
            io: parts.io,
            codec: parts.codec,
            flags: parts.flags,
            write_buf: parts.write_buf,
            read_buf: parts.read_buf,
        }
    }

    /// Takes the transport apart without flushing queued output or discarding buffered input.
    ///
    /// Use [`Self::from_parts()`] to resume with the saved read state.
    pub fn into_parts(self) -> FramedParts<T, U> {
        FramedParts {
            io: self.io,
            codec: self.codec,
            flags: self.flags,
            read_buf: self.read_buf,
            write_buf: self.write_buf,
        }
    }
}

/// The components and read state of a [`Framed`] transport. [`Self::new()`] and
/// [`Self::with_read_buf()`] start with fresh read state. Parts from an existing transport retain
/// its EOF and terminal decoder error flags.
///
/// Use [`Framed::into_parts()`] to access both buffers and [`Framed::from_parts()`] to rebuild the
/// transport. Keep the codec's decoder state consistent with the contents of [`Self::read_buf`].
/// To switch codec types, use [`Framed::replace_codec()`] or [`Framed::into_map_codec()`].
#[derive(Debug)]
pub struct FramedParts<T, U> {
    /// The underlying I/O object.
    pub io: T,

    /// The codec and its current state.
    pub codec: U,

    /// Input bytes that the decoder has not consumed.
    pub read_buf: BytesMut,

    /// Encoded bytes waiting to be written.
    pub write_buf: BytesMut,

    flags: Flags,
}

impl<T, U> FramedParts<T, U> {
    /// Creates parts with empty read and write buffers.
    pub fn new(io: T, codec: U) -> FramedParts<T, U> {
        FramedParts {
            io,
            codec,
            flags: Flags::empty(),
            read_buf: BytesMut::new(),
            write_buf: BytesMut::new(),
        }
    }

    /// Creates parts with the supplied read buffer and an empty write buffer.
    pub fn with_read_buf(io: T, codec: U, read_buf: BytesMut) -> FramedParts<T, U> {
        FramedParts {
            io,
            codec,
            read_buf,
            flags: Flags::empty(),
            write_buf: BytesMut::new(),
        }
    }
}
