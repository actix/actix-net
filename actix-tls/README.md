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

## Supported versions

Choose a backend that matches the TLS library your application uses. The versions below refer to Rust crates.

| `actix-tls` | Backend crate                                                       | TLS library                        |
| ----------- | ------------------------------------------------------------------- | ---------------------------------- |
| 4.x         | [`actix-tls-rustls` 0.1](../actix-tls-rustls#compatibility)         | `rustls` 0.23                      |
| 4.x         | [`actix-tls-openssl` 0.1](../actix-tls-openssl#compatibility)       | `openssl` 0.10.55 or later in 0.10 |
| 4.x         | [`actix-tls-native-tls` 0.1](../actix-tls-native-tls#compatibility) | `native-tls` 0.2                   |

## Migrating from 3.x

Keep `actix-tls = "4"` for shared types such as `Connection`, `Host`, and `TlsError`. Add a dependency on each TLS backend you use. The following table shows the new acceptor paths. Make the same changes to connector paths under `connect`.

| Old module                       | New module                                                |
| -------------------------------- | --------------------------------------------------------- |
| `actix_tls::accept::rustls_0_23` | [`actix_tls_rustls::accept`](../actix-tls-rustls)         |
| `actix_tls::accept::openssl`     | [`actix_tls_openssl::accept`](../actix-tls-openssl)       |
| `actix_tls::accept::native_tls`  | [`actix_tls_native_tls::accept`](../actix-tls-native-tls) |

Remove the backend features from `actix-tls`. Keep `uri` on the core crate for HTTP URI support.

For Rustls 0.23, replace `rustls-0_23-native-roots` and `rustls-0_23-webpki-roots` with `native-roots` and `webpki-roots` on `actix-tls-rustls`. If your application requires Rustls 0.20–0.22, keep using `actix-tls` 3.x until you can upgrade Rustls.

Each crate enables `accept` and `connect` by default. Configure `actix_tls::accept::max_concurrent_tls_connect` before workers start. All backends on a worker share its limit.

## Sponsors

<a href="https://www.blacksmith.sh/">
  <img src="https://raw.githubusercontent.com/actix/actix-net/main/.github/sponsors/blacksmith.png" alt="CI powered by Blacksmith" width="280" />
</a>
