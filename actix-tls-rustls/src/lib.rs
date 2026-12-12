//! Rustls acceptors and connectors for Actix.
//!
//! Choose a version module that matches your Rustls configuration. Multiple
//! versions can coexist in one application. The default features are `accept`,
//! `connect`, and `rustls-0_23`.
//!
//! | Rustls | Cargo feature | Module under `accept` or `connect` | Client roots included by the feature |
//! | --- | --- | --- | --- |
//! | 0.23 | `rustls-0_23` | `rustls_0_23` | None |
//! | 0.22 | `rustls-0_22` | `rustls_0_22` | None |
//! | 0.21 | `rustls-0_21` | `rustls_0_21` | WebPKI |
//! | 0.20 | `rustls-0_20` | `rustls_0_20` | WebPKI |
//!
//! The legacy `rustls` feature selects 0.20. To build only a 0.21 server,
//! disable default features and enable `accept` and `rustls-0_21`.
//!
//! # Client
//!
//! For Rustls 0.23, select a crypto provider in your application. If several
//! providers are enabled, install the intended default before calling
//! `ClientConfig::builder` or pass one explicitly to `builder_with_provider`.
//!
//! Enable a version's `-webpki-roots` or `-native-roots` feature to get a helper
//! that builds a root store from bundled WebPKI roots or the system trust store.
//! Pass the resulting store to the client configuration. You can also provide
//! your own store.
//!
//! ```toml
//! [dependencies]
//! actix-tls-rustls = { version = "1", features = ["rustls-0_23-webpki-roots"] }
//! rustls = { version = "0.23", default-features = false, features = ["std", "ring"] }
//! ```
//!
//! ```no_run
//! # #[cfg(all(feature = "connect", feature = "rustls-0_23-webpki-roots"))]
//! # {
//! use actix_tls_rustls::connect::rustls_0_23::{
//!     reexports::ClientConfig, webpki_roots_cert_store, TlsConnector,
//! };
//!
//! let config = ClientConfig::builder()
//!     .with_root_certificates(webpki_roots_cert_store())
//!     .with_no_client_auth();
//! let tls = TlsConnector::service(config.into());
//! # }
//! ```
//!
//! Call the [connector service](https://docs.rs/actix-tls-rustls/1/actix_tls_rustls/connect/rustls_0_23/struct.TlsConnector.html#method.service) with the `Connection` returned by `actix_tls::connect::Connector`.
//! It uses the request hostname for the TLS handshake. Use `TlsConnector::new`
//! when you need a service factory.
//!
//! # Server
//!
//! Pass a `ServerConfig` with the server certificate and key to the matching
//! acceptor. The `reexports` module gives you the configuration type for that
//! version of Rustls.
//!
//! ```
//! # #[cfg(all(feature = "accept", feature = "rustls-0_23"))]
//! # {
//! use actix_tls_rustls::accept::rustls_0_23::{reexports::ServerConfig, Acceptor};
//!
//! fn acceptor(config: ServerConfig) -> Acceptor {
//!     Acceptor::new(config)
//! }
//! # }
//! ```
//!
//! Use [`Acceptor::set_handshake_timeout`](https://docs.rs/actix-tls-rustls/1/actix_tls_rustls/accept/rustls_0_23/struct.Acceptor.html#method.set_handshake_timeout) to change the default three-second
//! timeout. All Actix TLS acceptors on a worker share its handshake limit.

#![doc(html_logo_url = "https://actix.rs/img/logo.png")]
#![doc(html_favicon_url = "https://actix.rs/favicon.ico")]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "accept")]
pub mod accept;

#[cfg(feature = "connect")]
pub mod connect;
