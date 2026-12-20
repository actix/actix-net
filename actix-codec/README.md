# actix-codec

<!-- prettier-ignore-start -->

[![crates.io](https://img.shields.io/crates/v/actix-codec?label=latest)](https://crates.io/crates/actix-codec)
[![Documentation](https://docs.rs/actix-codec/badge.svg?version=0.5.4)](https://docs.rs/actix-codec/0.5.4)
![Version](https://img.shields.io/badge/rustc-1.89+-ab6000.svg)
![MIT or Apache 2.0 licensed](https://img.shields.io/crates/l/actix-codec.svg)
<br />
[![Dependency Status](https://deps.rs/crate/actix-codec/0.5.4/status.svg)](https://deps.rs/crate/actix-codec/0.5.4)
![Download](https://img.shields.io/crates/d/actix-codec.svg)
[![Chat on Discord](https://img.shields.io/discord/771444961383153695?label=chat&logo=discord)](https://discord.gg/NWpN5mmg3x)

<!-- prettier-ignore-end -->

<!-- cargo-rdme start -->

Codec utilities for working with framed protocols.

[`Framed`] combines an I/O object with a codec. With an [`AsyncRead`] source and a [`Decoder`],
it provides a [`Stream`] of frames. With an [`AsyncWrite`] destination and an [`Encoder`], it
provides a [`Sink`] for outgoing frames. One transport can support both directions.

## Send and receive lines

[`LinesCodec`] adds a newline to each outgoing string and removes the delimiter from each
incoming line. [`Framed::write`] queues the encoded bytes. The sender must flush the queue
before waiting for a reply.

```rust
use std::{future::poll_fn, pin::pin};

use actix_codec::{Framed, LinesCodec};
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

let (io, mut peer) = duplex(64);
let mut transport = pin!(Framed::new(io, LinesCodec::new()));

transport.as_mut().write("ping")?;
poll_fn(|cx| transport.as_mut().flush::<&str>(cx)).await?;

let mut request = [0; 5];
peer.read_exact(&mut request).await?;
assert_eq!(&request, b"ping\n");
peer.write_all(b"pong\r\n").await?;

let reply = poll_fn(|cx| transport.as_mut().next_item(cx)).await;
assert_eq!(reply.unwrap()?, "pong");
```

## Use separate read and write halves

Splitting the I/O object allows a different codec in each direction. The read half needs only a
decoder and the write half needs only an encoder. Here the reader accepts a line and the writer
sends a single byte with [`BytesCodec`].

```rust
use std::{future::poll_fn, pin::pin};

use actix_codec::{BytesCodec, Framed, LinesCodec};
use bytes::Bytes;
use tokio::io::{duplex, split, AsyncReadExt, AsyncWriteExt};

let (io, mut peer) = duplex(64);
let (read, write) = split(io);
let mut reader = pin!(Framed::new(read, LinesCodec::new()));
let mut writer = pin!(Framed::new(write, BytesCodec));

peer.write_all(b"ready\n").await?;
let line = poll_fn(|cx| reader.as_mut().next_item(cx)).await;
assert_eq!(line.unwrap()?, "ready");

writer.as_mut().write(Bytes::from_static(b"\x06"))?;
poll_fn(|cx| writer.as_mut().close::<Bytes>(cx)).await?;

let mut reply = Vec::new();
peer.read_to_end(&mut reply).await?;
assert_eq!(reply, [0x06]);
```

## Limit incoming line length

For untrusted input, [`LinesCodec::new_with_max_length`] limits the number of bytes in each
line. The limit excludes the LF or CRLF delimiter and applies only to decoding.

```rust
use std::io::ErrorKind;

use actix_codec::{Decoder, LinesCodec};
use bytes::BytesMut;

let mut codec = LinesCodec::new_with_max_length(4);
let mut input = BytesMut::from("four\r\nhello\n");

assert_eq!(codec.decode(&mut input)?.as_deref(), Some("four"));
let err = codec.decode(&mut input).unwrap_err();
assert_eq!(err.kind(), ErrorKind::InvalidData);
```

[`Sink`]: https://docs.rs/futures-sink/latest/futures_sink/trait.Sink.html
[`Stream`]: https://docs.rs/futures-core/latest/futures_core/stream/trait.Stream.html

<!-- cargo-rdme end -->

[`AsyncRead`]: https://docs.rs/actix-codec/latest/actix_codec/trait.AsyncRead.html
[`AsyncWrite`]: https://docs.rs/actix-codec/latest/actix_codec/trait.AsyncWrite.html
[`BytesCodec`]: https://docs.rs/actix-codec/latest/actix_codec/struct.BytesCodec.html
[`Decoder`]: https://docs.rs/actix-codec/latest/actix_codec/trait.Decoder.html
[`Encoder`]: https://docs.rs/actix-codec/latest/actix_codec/trait.Encoder.html
[`Framed`]: https://docs.rs/actix-codec/latest/actix_codec/struct.Framed.html
[`Framed::write`]: https://docs.rs/actix-codec/latest/actix_codec/struct.Framed.html#method.write
[`LinesCodec`]: https://docs.rs/actix-codec/latest/actix_codec/struct.LinesCodec.html
[`LinesCodec::new_with_max_length`]: https://docs.rs/actix-codec/latest/actix_codec/struct.LinesCodec.html#method.new_with_max_length

## Sponsors

<a href="https://www.blacksmith.sh/">
  <img src="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith.png" alt="CI powered by Blacksmith" width="280" />
</a>
