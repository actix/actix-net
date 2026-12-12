//! Actix services for TLS connections with the platform's `native-tls` backend.
//!
//! # Client
//!
//! The two connector types serve different purposes. Configure the platform TLS
//! client through `connect::reexports::TlsConnector`, then wrap it in
//! [`connect::TlsConnector`](https://docs.rs/actix-tls-native-tls/1/actix_tls_native_tls/connect/struct.TlsConnector.html). The wrapper implements both `Service` and
//! `ServiceFactory`, so you can call it directly on a TCP connection.
//!
//! ```no_run
//! # #[cfg(feature = "connect")]
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! use actix_service::Service;
//! use actix_tls::connect::{ConnectInfo, Connector};
//! use actix_tls_native_tls::connect::{reexports, TlsConnector};
//!
//! let config = reexports::TlsConnector::new()?;
//! let tls = TlsConnector::new(config);
//!
//! let request = ConnectInfo::new("example.com").set_port(443);
//! let tcp = Connector::default().service().call(request).await?;
//! let connection = tls.call(tcp).await?;
//! # Ok(())
//! # }
//! ```
//!
//! The connector uses the original hostname for the TLS handshake. Use
//! `ConnectInfo::with_addr` if you need to supply a specific socket address
//! while keeping the server's DNS name.
//!
//! # Server
//!
//! Build a `native_tls::TlsAcceptor` from the server identity. Convert it to the
//! asynchronous acceptor with `.into()` before passing it to [`accept::Acceptor::new`](https://docs.rs/actix-tls-native-tls/1/actix_tls_native_tls/accept/struct.Acceptor.html#method.new).
//! The Actix acceptor returns an `accept::TlsStream` and shares the per-thread
//! handshake limit with other Actix TLS backends.
//!
//! ```
//! # #[cfg(feature = "accept")]
//! # {
//! use actix_tls_native_tls::accept::Acceptor;
//! use tokio_native_tls::native_tls::{Identity, TlsAcceptor};
//!
//! fn acceptor(identity: Identity) -> Result<Acceptor, tokio_native_tls::native_tls::Error> {
//!     let config = TlsAcceptor::new(identity)?;
//!     Ok(Acceptor::new(config.into()))
//! }
//! # }
//! ```
//!
//! # Features
//!
//! `accept` (server) and `connect` (client) are enabled by default. Disable default
//! features to select just one. The client example uses `actix-service` 2 and
//! `actix-tls` 4. The server example uses `tokio-native-tls` 0.3.

#![doc(html_logo_url = "https://actix.rs/img/logo.png")]
#![doc(html_favicon_url = "https://actix.rs/favicon.ico")]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "accept")]
pub mod accept;

#[cfg(feature = "connect")]
pub mod connect;
