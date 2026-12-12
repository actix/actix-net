# `actix-tls`

> Shared handshake limits, DNS resolution, and TCP connectors for Actix.

<!-- prettier-ignore-start -->

[![crates.io](https://img.shields.io/crates/v/actix-tls?label=latest)](https://crates.io/crates/actix-tls)
[![Documentation](https://docs.rs/actix-tls/badge.svg)](https://docs.rs/actix-tls)
[![Version](https://img.shields.io/badge/rustc-1.89+-ab6000.svg)](https://blog.rust-lang.org/2021/05/06/Rust-1.52.0.html)
![MIT or Apache 2.0 licensed](https://img.shields.io/crates/l/actix-tls.svg)
<br />
[![Dependency Status](https://deps.rs/crate/actix-tls/status.svg)](https://deps.rs/crate/actix-tls)
![Download](https://img.shields.io/crates/d/actix-tls.svg)
[![Chat on Discord](https://img.shields.io/discord/771444961383153695?label=chat&logo=discord)](https://discord.gg/NWpN5mmg3x)

<!-- prettier-ignore-end -->

## Resources

- [Library Documentation](https://docs.rs/actix-tls)
- [TLS credential hot reload](examples/hot-reload.md)

## Migrating from 3.x

Keep `actix-tls = "4"` for shared types such as `Connection`, `Host`, and `TlsError`. Add a dependency on each TLS backend you use. The following table shows the new acceptor paths. Make the same changes to connector paths under `connect`.

| Old module                       | New module                                                     |
| -------------------------------- | -------------------------------------------------------------- |
| `actix_tls::accept::rustls_0_23` | [`actix_tls_rustls::accept::rustls_0_23`](../actix-tls-rustls) |
| `actix_tls::accept::openssl`     | [`actix_tls_openssl::accept`](../actix-tls-openssl)            |
| `actix_tls::accept::native_tls`  | [`actix_tls_native_tls::accept`](../actix-tls-native-tls)      |

Move Rustls version and root-store features to `actix-tls-rustls`. Remove the old `openssl` and `native-tls` features. Keep `uri` on the core crate for HTTP URI support.

Each crate enables `accept` and `connect` by default. Configure `actix_tls::accept::max_concurrent_tls_connect` before workers start. All backends on a worker share its limit.

## Sponsors

<a href="https://www.blacksmith.sh/">
  <img src="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith.png" alt="CI powered by Blacksmith" width="280" />
</a>
