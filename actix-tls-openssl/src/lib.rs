//! OpenSSL acceptors and connectors for Actix.
//!
//! # Client
//!
//! Use [`connect::TlsConnector::service`](https://docs.rs/actix-tls-openssl/1/actix_tls_openssl/connect/struct.TlsConnector.html#method.service) to perform the TLS handshake on an
//! existing TCP connection. The connector uses the hostname from the original
//! request. Configure trust roots, client credentials, or ALPN on the OpenSSL
//! builder before you build the service.
//!
//! ```no_run
//! # #[cfg(feature = "connect")]
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! use actix_service::Service;
//! use actix_tls::connect::{ConnectInfo, Connector};
//! use actix_tls_openssl::connect::{
//!     reexports::{SslConnector, SslMethod},
//!     TlsConnector,
//! };
//!
//! let config = SslConnector::builder(SslMethod::tls())?.build();
//! let tls = TlsConnector::service(config);
//!
//! let request = ConnectInfo::new("example.com").set_port(443);
//! let tcp = Connector::default().service().call(request).await?;
//! let connection = tls.call(tcp).await?;
//! # Ok(())
//! # }
//! ```
//!
//! Use `TlsConnector::new` instead when an Actix API expects a service factory.
//!
//! # Server
//!
//! Configure the certificate chain and private key on an OpenSSL
//! `SslAcceptorBuilder`. Pass the built `SslAcceptor` to [`accept::Acceptor::new`](https://docs.rs/actix-tls-openssl/1/actix_tls_openssl/accept/struct.Acceptor.html#method.new).
//! The service returns an `accept::TlsStream` after a successful handshake.
//!
//! ```
//! # #[cfg(feature = "accept")]
//! # {
//! use std::time::Duration;
//! use actix_tls_openssl::accept::{reexports::SslAcceptor, Acceptor};
//!
//! fn acceptor(config: SslAcceptor) -> Acceptor {
//!     let mut acceptor = Acceptor::new(config);
//!     acceptor.set_handshake_timeout(Duration::from_secs(5));
//!     acceptor
//! }
//! # }
//! ```
//!
//! # Features
//!
//! `accept` (server) and `connect` (client) are enabled by default. To build a
//! client only, disable default features and enable `connect`. The client example
//! also uses `actix-service` 2 and `actix-tls` 4 for the TCP connection.

#![doc(html_logo_url = "https://actix.rs/img/logo.png")]
#![doc(html_favicon_url = "https://actix.rs/favicon.ico")]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "accept")]
pub mod accept;

#[cfg(feature = "connect")]
pub mod connect;
