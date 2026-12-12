# `actix-tls-openssl`

OpenSSL acceptors and connectors for Actix. The `accept` and `connect` features are enabled by default.

```toml
[dependencies]
actix-tls-openssl = "0.1"
```

Use `actix_tls_openssl::accept::Acceptor` for servers and `actix_tls_openssl::connect::TlsConnector` for clients.

## Compatibility

| `actix-tls-openssl` | `actix-tls` | `openssl`                | `tokio-openssl` |
| ------------------- | ----------- | ------------------------ | --------------- |
| 0.1                 | 4.x         | 0.10.55 or later in 0.10 | 0.6             |

The `openssl` column refers to the Rust crate. The system OpenSSL library has its own version numbers.

See the [migration guide](https://github.com/actix/actix-net/tree/main/actix-tls#migrating-from-3x) for Actix TLS 3.x applications.
