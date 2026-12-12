//! Shared TLS handshake limits, DNS resolution, and TCP connections for Actix.
//!
//! Choose a backend for the TLS handshake: `actix-tls-rustls`, `actix-tls-openssl`,
//! or `actix-tls-native-tls`. All three use the same per-thread limit.

#![doc(html_logo_url = "https://actix.rs/img/logo.png")]
#![doc(html_favicon_url = "https://actix.rs/favicon.ico")]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "accept")]
pub mod accept;

#[cfg(feature = "connect")]
pub mod connect;
