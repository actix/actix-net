# `actix-tls-rustls`

Rustls acceptors and connectors for Actix. The `accept` and `connect` features are enabled by default.

```toml
[dependencies]
actix-tls-rustls = "0.1"
rustls = { version = "0.23", default-features = false, features = ["std", "ring"] }
```

Use `actix_tls_rustls::accept::Acceptor` for servers and `actix_tls_rustls::connect::TlsConnector` for clients.

Select a Rustls crypto provider in your application. The example selects Ring. If multiple providers are enabled, install the intended provider before building a configuration or pass it to `builder_with_provider`.

The optional `native-roots` and `webpki-roots` features enable `connect` and provide helpers for building a client trust store. You can also supply your own store.

## Compatibility

Each adapter release supports one Rustls version. Choose a release that matches the Rustls types your application uses.

| `actix-tls-rustls` | `actix-tls` | `rustls` | `tokio-rustls` | `webpki-roots` | `rustls-native-certs` |
| ------------------ | ----------- | -------- | -------------- | -------------- | --------------------- |
| 0.1                | 4.x         | 0.23     | 0.26           | 0.26           | 0.8                   |

See the [migration guide](https://github.com/actix/actix-net/tree/main/actix-tls#migrating-from-3x) for Actix TLS 3.x applications.
