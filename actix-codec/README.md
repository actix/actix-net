# actix-codec

<!-- prettier-ignore-start -->

[![crates.io](https://img.shields.io/crates/v/actix-codec?label=latest)](https://crates.io/crates/actix-codec)
[![Documentation](https://docs.rs/actix-codec/badge.svg?version=0.5.7)](https://docs.rs/actix-codec/0.5.7)
![Version](https://img.shields.io/badge/rustc-1.89+-ab6000.svg)
![MIT or Apache 2.0 licensed](https://img.shields.io/crates/l/actix-codec.svg)
<br />
[![Dependency Status](https://deps.rs/crate/actix-codec/0.5.7/status.svg)](https://deps.rs/crate/actix-codec/0.5.7)
![Download](https://img.shields.io/crates/d/actix-codec.svg)
[![Chat on Discord](https://img.shields.io/discord/771444961383153695?label=chat&logo=discord)](https://discord.gg/NWpN5mmg3x)

<!-- prettier-ignore-end -->

<!-- cargo-rdme start -->

Codec utilities for working with framed protocols.

[`Framed`](https://docs.rs/actix-codec/latest/actix_codec/framed/struct.Framed.html) combines an I/O object with a codec. Pair an [`AsyncRead`](https://docs.rs/tokio/latest/tokio/io/async_read/trait.AsyncRead.html) source with a [`Decoder`](https://docs.rs/tokio_util/latest/tokio_util/codec/decoder/trait.Decoder.html)
to get a [`Stream`](https://docs.rs/futures_core/latest/futures_core/stream/trait.Stream.html) of frames. Pair an [`AsyncWrite`](https://docs.rs/tokio/latest/tokio/io/async_write/trait.AsyncWrite.html) destination with an [`Encoder`](https://docs.rs/tokio_util/latest/tokio_util/codec/encoder/trait.Encoder.html) to get a
[`Sink`](https://docs.rs/futures_sink/latest/futures_sink/trait.Sink.html) for outgoing frames. One transport can support both directions.

## Send and receive lines

[`LinesCodec`](https://docs.rs/actix-codec/latest/actix_codec/lines/struct.LinesCodec.html) adds a newline to each outgoing string and removes the delimiter from each
incoming line. [`Framed::write()`](https://docs.rs/actix-codec/latest/actix_codec/framed/struct.Framed.html#method.write) queues the encoded bytes. The sender must flush the queue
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

Split the I/O object to use a different codec in each direction. The read half needs only a
decoder and the write half needs only an encoder. Here the reader accepts a line and the writer
sends a single byte with [`BytesCodec`](https://docs.rs/actix-codec/latest/actix_codec/bcodec/struct.BytesCodec.html).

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

For untrusted input, use [`LinesCodec::new_with_max_length()`](https://docs.rs/actix-codec/latest/actix_codec/lines/struct.LinesCodec.html#method.new_with_max_length) to bound the number of bytes in
each line. The limit excludes the LF or CRLF delimiter and applies only to decoding.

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

<!-- cargo-rdme end -->

[`AsyncRead`]: https://docs.rs/actix-codec/0.5/actix_codec/trait.AsyncRead.html
[`AsyncWrite`]: https://docs.rs/actix-codec/0.5/actix_codec/trait.AsyncWrite.html
[`BytesCodec`]: https://docs.rs/actix-codec/0.5/actix_codec/struct.BytesCodec.html
[`Decoder`]: https://docs.rs/actix-codec/0.5/actix_codec/trait.Decoder.html
[`Encoder`]: https://docs.rs/actix-codec/0.5/actix_codec/trait.Encoder.html
[`Framed`]: https://docs.rs/actix-codec/0.5/actix_codec/struct.Framed.html
[`Framed::write()`]: https://docs.rs/actix-codec/0.5/actix_codec/struct.Framed.html#method.write
[`LinesCodec`]: https://docs.rs/actix-codec/0.5/actix_codec/struct.LinesCodec.html
[`LinesCodec::new_with_max_length()`]: https://docs.rs/actix-codec/0.5/actix_codec/struct.LinesCodec.html#method.new_with_max_length
[`Sink`]: https://docs.rs/futures-sink/0.3/futures_sink/trait.Sink.html
[`Stream`]: https://docs.rs/futures-core/0.3/futures_core/stream/trait.Stream.html

## Sponsors

<a href="https://www.blacksmith.sh/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith-logo-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith-logo-light.svg" />
    <img alt="CI powered by Blacksmith" src="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith-logo-light.svg" width="280" />
  </picture>
</a>
<a href="https://codspeed.io/?utm_source=oss-sponsorship&utm_medium=actix">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/codspeed-logo-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/codspeed-logo-light.svg" />
    <img alt="CodSpeed logo" src="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/codspeed-logo-light.svg" width="280" />
  </picture>
</a>
