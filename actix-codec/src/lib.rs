//! Codec utilities for working with framed protocols.
//!
//! [`Framed`] combines an I/O object with a codec. Pair an [`AsyncRead`] source with a [`Decoder`]
//! to get a [`Stream`] of frames. Pair an [`AsyncWrite`] destination with an [`Encoder`] to get a
//! [`Sink`] for outgoing frames. One transport can support both directions.
//!
//! # Send and receive lines
//!
//! [`LinesCodec`] adds a newline to each outgoing string and removes the delimiter from each
//! incoming line. [`Framed::write()`] queues the encoded bytes. The sender must flush the queue
//! before waiting for a reply.
//!
//! ```
//! use std::{future::poll_fn, pin::pin};
//!
//! use actix_codec::{Framed, LinesCodec};
//! use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};
//!
//! # tokio_test::block_on(async {
//! let (io, mut peer) = duplex(64);
//! let mut transport = pin!(Framed::new(io, LinesCodec::new()));
//!
//! transport.as_mut().write("ping")?;
//! poll_fn(|cx| transport.as_mut().flush::<&str>(cx)).await?;
//!
//! let mut request = [0; 5];
//! peer.read_exact(&mut request).await?;
//! assert_eq!(&request, b"ping\n");
//! peer.write_all(b"pong\r\n").await?;
//!
//! let reply = poll_fn(|cx| transport.as_mut().next_item(cx)).await;
//! assert_eq!(reply.unwrap()?, "pong");
//! # Ok::<_, std::io::Error>(())
//! # }).unwrap();
//! ```
//!
//! # Use separate read and write halves
//!
//! Split the I/O object to use a different codec in each direction. The read half needs only a
//! decoder and the write half needs only an encoder. Here the reader accepts a line and the writer
//! sends a single byte with [`BytesCodec`].
//!
//! ```
//! use std::{future::poll_fn, pin::pin};
//!
//! use actix_codec::{BytesCodec, Framed, LinesCodec};
//! use bytes::Bytes;
//! use tokio::io::{duplex, split, AsyncReadExt, AsyncWriteExt};
//!
//! # tokio_test::block_on(async {
//! let (io, mut peer) = duplex(64);
//! let (read, write) = split(io);
//! let mut reader = pin!(Framed::new(read, LinesCodec::new()));
//! let mut writer = pin!(Framed::new(write, BytesCodec));
//!
//! peer.write_all(b"ready\n").await?;
//! let line = poll_fn(|cx| reader.as_mut().next_item(cx)).await;
//! assert_eq!(line.unwrap()?, "ready");
//!
//! writer.as_mut().write(Bytes::from_static(b"\x06"))?;
//! poll_fn(|cx| writer.as_mut().close::<Bytes>(cx)).await?;
//!
//! let mut reply = Vec::new();
//! peer.read_to_end(&mut reply).await?;
//! assert_eq!(reply, [0x06]);
//! # Ok::<_, std::io::Error>(())
//! # }).unwrap();
//! ```
//!
//! # Limit incoming line length
//!
//! For untrusted input, use [`LinesCodec::new_with_max_length()`] to bound the number of bytes in
//! each line. The limit excludes the LF or CRLF delimiter and applies only to decoding.
//!
//! ```
//! use std::io::ErrorKind;
//!
//! use actix_codec::{Decoder, LinesCodec};
//! use bytes::BytesMut;
//!
//! let mut codec = LinesCodec::new_with_max_length(4);
//! let mut input = BytesMut::from("four\r\nhello\n");
//!
//! assert_eq!(codec.decode(&mut input)?.as_deref(), Some("four"));
//! let err = codec.decode(&mut input).unwrap_err();
//! assert_eq!(err.kind(), ErrorKind::InvalidData);
//! # Ok::<_, std::io::Error>(())
//! ```
//!
//! [`Sink`]: https://docs.rs/futures-sink/latest/futures_sink/trait.Sink.html
//! [`Stream`]: https://docs.rs/futures-core/latest/futures_core/stream/trait.Stream.html

#![doc(html_logo_url = "https://actix.rs/img/logo.png")]
#![doc(html_favicon_url = "https://actix.rs/favicon.ico")]

pub use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
pub use tokio_util::{
    codec::{Decoder, Encoder},
    io::poll_read_buf,
};

mod bcodec;
mod framed;
mod lines;

pub use self::{
    bcodec::BytesCodec,
    framed::{Framed, FramedParts},
    lines::LinesCodec,
};
