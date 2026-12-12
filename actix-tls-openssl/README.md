# `actix-tls-openssl`

OpenSSL acceptors and connectors for Actix. The `accept` and `connect` features are enabled by default.

```toml
[dependencies]
actix-tls-openssl = "1"
```

Use `actix_tls_openssl::accept::Acceptor` for servers and `actix_tls_openssl::connect::TlsConnector` for clients.

See the [migration guide](https://github.com/actix/actix-net/tree/main/actix-tls#migrating-from-3x) for Actix TLS 3.x applications.
