# `actix-tls-native-tls`

native-tls acceptors and connectors for Actix. The `accept` and `connect` features are enabled by default.

```toml
[dependencies]
actix-tls-native-tls = "0.1"
```

Use `actix_tls_native_tls::accept::Acceptor` for servers and `actix_tls_native_tls::connect::TlsConnector` for clients.

## Compatibility

| `actix-tls-native-tls` | `actix-tls` | `native-tls` | `tokio-native-tls` |
| ---------------------- | ----------- | ------------ | ------------------ |
| 0.1                    | 4.x         | 0.2          | 0.3                |

See the [migration guide](https://github.com/actix/actix-net/tree/main/actix-tls#migrating-from-3x) for Actix TLS 3.x applications.
