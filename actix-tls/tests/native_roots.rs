//! Tests for native root certificate loading.

#![cfg(all(
    feature = "connect",
    any(
        feature = "rustls-0_20-native-roots",
        feature = "rustls-0_21-native-roots"
    )
))]

use std::{env, io, process::Command};

use actix_tls::connect;

#[test]
fn invalid_native_root() {
    // Set SSL_CERT_FILE only in the child process.
    let cert = "tests/fixtures/invalid-cert.pem";

    if env::var("SSL_CERT_FILE").as_deref() != Ok(cert) {
        let status = Command::new(env::current_exe().unwrap())
            .env("SSL_CERT_FILE", cert)
            .status()
            .unwrap();

        assert!(status.success());
        return;
    }

    #[cfg(feature = "rustls-0_20-native-roots")]
    assert_eq!(
        connect::rustls_0_20::native_roots_cert_store()
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );

    #[cfg(feature = "rustls-0_21-native-roots")]
    assert_eq!(
        connect::rustls_0_21::native_roots_cert_store()
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
}
