//! Tests for the Rustls native root certificate stores.

#![cfg(all(
    feature = "connect",
    any(
        feature = "rustls-0_22-native-roots",
        feature = "rustls-0_23-native-roots"
    )
))]

use std::{env, io, process::Command};

use actix_tls::connect;

#[test]
fn native_roots() {
    let expected = match env::var("ACTIX_TLS_TEST_NATIVE_ROOTS").as_deref() {
        Ok("valid") => Ok(1),
        Ok("invalid") => Err(io::ErrorKind::InvalidData),
        _ => {
            // Isolate each certificate environment from the test runner.
            for (case, file) in [
                ("valid", "examples/cert.pem"),
                ("invalid", "tests/invalid-cert.pem"),
            ] {
                let output = Command::new(env::current_exe().unwrap())
                    .env("ACTIX_TLS_TEST_NATIVE_ROOTS", case)
                    .env("SSL_CERT_FILE", file)
                    .env_remove("SSL_CERT_DIR")
                    .output()
                    .unwrap();

                assert!(output.status.success(), "{case}: {output:?}");
            }

            return;
        }
    };

    #[cfg(feature = "rustls-0_22-native-roots")]
    assert_eq!(
        connect::rustls_0_22::native_roots_cert_store()
            .map(|store| store.len())
            .map_err(|err| err.kind()),
        expected
    );

    #[cfg(feature = "rustls-0_23-native-roots")]
    assert_eq!(
        connect::rustls_0_23::native_roots_cert_store()
            .map(|store| store.len())
            .map_err(|err| err.kind()),
        expected
    );
}
