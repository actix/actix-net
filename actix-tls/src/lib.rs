//! DNS resolution, TCP connections, and shared TLS handshake limits for Actix.
//!
//! Use this crate on its own for plain TCP. For TLS, add one or more backend crates.
//! Each backend provides server acceptors and client connectors.
//!
//! | Backend | Crate | Module paths |
//! | --- | --- | --- |
//! | Rustls 0.20–0.23 | [actix-tls-rustls](https://docs.rs/actix-tls-rustls/) | `accept::rustls_0_23`, `connect::rustls_0_23` (for 0.23) |
//! | OpenSSL | [actix-tls-openssl](https://docs.rs/actix-tls-openssl/) | `accept`, `connect` |
//! | native-tls | [actix-tls-native-tls](https://docs.rs/actix-tls-native-tls/) | `accept`, `connect` |
//!
//! # Connecting to a server
//!
//! The `connect` feature enables DNS resolution and TCP connections. Pass a
//! [`ConnectInfo`](https://docs.rs/actix-tls/4/actix_tls/connect/struct.ConnectInfo.html) to the connector service. The returned [`Connection`](https://docs.rs/actix-tls/4/actix_tls/connect/struct.Connection.html) keeps the
//! original request alongside the stream so a TLS connector can use the hostname
//! for the handshake. This example uses `actix-service` 2.
//!
//! ```no_run
//! # #[cfg(feature = "connect")]
//! # async fn example() -> Result<(), actix_tls::connect::ConnectError> {
//! use actix_service::Service;
//! use actix_tls::connect::{ConnectInfo, Connector};
//!
//! let request = ConnectInfo::new("example.com").set_port(443);
//! let tcp = Connector::default().service().call(request).await?;
//! assert_eq!(tcp.hostname(), "example.com");
//! # Ok(())
//! # }
//! ```
//!
//! If you already know the socket address, use `ConnectInfo::with_addr` to skip
//! DNS resolution and retain the hostname. Enable `uri` to use `http::Uri` from
//! `http` 0.2 or 1.x as the request. The URI scheme can supply the port, but the
//! caller still chooses whether to perform a TLS handshake.
//!
//! # Accepting connections
//!
//! The `accept` feature provides the handshake limit and the [`TlsError`](https://docs.rs/actix-tls/4/actix_tls/accept/enum.TlsError.html) type.
//! All backend acceptors on the same thread share a limit of 256 concurrent
//! handshakes by default. Established connections do not count toward this limit.
//! Set the limit before workers initialize their first acceptor.
//!
//! ```
//! # #[cfg(feature = "accept")]
//! actix_tls::accept::max_concurrent_tls_connect(64);
//! ```
//!
//! Both `accept` and `connect` are enabled by default. When migrating from 3.x,
//! keep `uri` on this crate and move backend features and imports to the
//! [corresponding backend crate](https://github.com/actix/actix-net/tree/main/actix-tls#migrating-from-3x).

#![doc(html_logo_url = "https://actix.rs/img/logo.png")]
#![doc(html_favicon_url = "https://actix.rs/favicon.ico")]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "accept")]
pub mod accept;

#[cfg(feature = "connect")]
pub mod connect;
