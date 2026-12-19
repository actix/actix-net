//! Rustls acceptors and connectors for Actix.
//!
//! Each release supports one Rustls version. Use `actix-tls-rustls` 0.1 with
//! Rustls 0.23, `tokio-rustls` 0.26, and `actix-tls` 4.
//!
//! The default features enable both `accept` (server) and `connect` (client).
//! The optional `native-roots` and `webpki-roots` features each enable `connect`
//! and provide a helper to build a client trust store.

#![cfg_attr(
    feature = "connect",
    doc = r#"
# Rustls 0.23 client

For Rustls 0.23, select a crypto provider in your application. If several providers are enabled,
install the intended default before calling `ClientConfig::builder` or pass one explicitly to
`builder_with_provider`.

Enable the `webpki-roots` or `native-roots` feature to get a helper that builds a root
store from bundled WebPKI roots or the system trust store. Pass the resulting store to the
client configuration. You can also provide your own store.

```toml
[dependencies]
actix-tls-rustls = { version = "0.1", features = ["webpki-roots"] }
rustls = { version = "0.23", default-features = false, features = ["std", "ring"] }
```

```no_run
# #[cfg(feature = "webpki-roots")]
# {
use actix_tls_rustls::connect::{
    reexports::ClientConfig, webpki_roots_cert_store, TlsConnector,
};

let config = ClientConfig::builder()
    .with_root_certificates(webpki_roots_cert_store())
    .with_no_client_auth();
let tls = TlsConnector::service(config.into());
# }
```

Call the [connector service](connect::TlsConnector::service) with the
[`Connection`](actix_tls::connect::Connection) returned by [`actix_tls::connect::Connector`]. It
uses the request hostname for the TLS handshake. Use
[`TlsConnector::new`](connect::TlsConnector::new) when you need a service factory.
"#
)]
#![cfg_attr(
    feature = "accept",
    doc = r#"
# Rustls 0.23 server

Pass a [`ServerConfig`](accept::reexports::ServerConfig) with the server
certificate and key to the matching acceptor. The `reexports` module gives you the configuration
type for that version of Rustls.

```
use actix_tls_rustls::accept::{reexports::ServerConfig, Acceptor};

fn acceptor(config: ServerConfig) -> Acceptor {
    Acceptor::new(config)
}
```

Use [`Acceptor::set_handshake_timeout`](accept::Acceptor::set_handshake_timeout) to
change the default three-second timeout. All Actix TLS acceptors on a worker share its handshake
limit.
"#
)]
#![doc(html_logo_url = "https://actix.rs/img/logo.png")]
#![doc(html_favicon_url = "https://actix.rs/favicon.ico")]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "accept")]
pub mod accept;

#[cfg(feature = "connect")]
pub mod connect;
