//! native-tls acceptor and connector services for Actix.

#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "accept")]
pub mod accept;

#[cfg(feature = "connect")]
pub mod connect;
