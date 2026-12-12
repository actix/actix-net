# `actix-tls-rustls`

Rustls acceptors and connectors for Actix. The `accept` and `connect` features are enabled by default.

```toml
[dependencies]
actix-tls-rustls = "1"
rustls = { version = "0.23", default-features = false, features = ["std", "ring"] }
```

Use `actix_tls_rustls::accept::rustls_0_23::Acceptor` for servers and `actix_tls_rustls::connect::rustls_0_23::TlsConnector` for clients.

Rustls 0.23 is enabled by default. The adapter leaves crypto provider selection to the application. The example selects Ring. If multiple providers are enabled, install the intended provider before building a configuration.

To use only Rustls 0.21, for example, set `default-features = false` and enable `accept`, `connect`, and `rustls-0_21`. Versions 0.20 through 0.23 can coexist. The legacy `rustls` alias selects 0.20.

Each version has `-native-roots` and `-webpki-roots` variants for client trust stores. Versions 0.20 and 0.21 include WebPKI roots with the base version feature. Versions 0.22 and 0.23 leave the root store to the caller unless a root feature is enabled.

See the [migration guide](https://github.com/actix/actix-net/tree/main/actix-tls#migrating-from-3x) for Actix TLS 3.x applications.
