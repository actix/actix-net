//! Tests for Rustls acceptor.

#![cfg(all(feature = "accept", feature = "rustls-0_23",))]

#[cfg(feature = "openssl")]
extern crate tls_openssl as openssl;

use core::future::ready;
use std::{io::BufReader, sync::mpsc, time::Duration};

use actix_server::TestServer;
use actix_service::ServiceFactoryExt as _;
use actix_tls::accept::{
    rustls_0_23::{reexports::ServerConfig, Acceptor, TlsStream},
    TlsError,
};
use rustls_pemfile::{certs, pkcs8_private_keys};
use rustls_pki_types_1::PrivateKeyDer;
use tokio::net::TcpStream;
use tokio_rustls_026::rustls::crypto::aws_lc_rs;

fn new_cert_and_key() -> (String, String) {
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_owned(), "localhost".to_owned()])
            .unwrap();

    let key = signing_key.serialize_pem();
    let cert = cert.pem();

    (cert, key)
}

fn rustls_server_config(cert: String, key: String) -> ServerConfig {
    // Load TLS key and cert files

    let cert = &mut BufReader::new(cert.as_bytes());
    let key = &mut BufReader::new(key.as_bytes());

    let cert_chain = certs(cert).collect::<Result<Vec<_>, _>>().unwrap();
    let mut keys = pkcs8_private_keys(key)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();

    let mut config = ServerConfig::builder_with_provider(aws_lc_rs::default_provider().into())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(cert_chain, PrivateKeyDer::Pkcs8(keys.remove(0)))
        .unwrap();

    config.alpn_protocols = vec![b"http/1.1".to_vec()];

    config
}

#[cfg(all(feature = "connect", feature = "openssl"))]
#[actix_rt::test]
async fn accepts_connections() {
    use actix_service::Service as _;
    use actix_tls::connect::Connection;
    let (cert, key) = new_cert_and_key();

    let srv = TestServer::start({
        let cert = cert.clone();
        let key = key.clone();

        move || {
            let tls_acceptor = Acceptor::new(rustls_server_config(cert.clone(), key.clone()));

            tls_acceptor
                .map_err(|err| println!("Rustls error: {err:?}"))
                .and_then(move |_stream: TlsStream<TcpStream>| ready(Ok(())))
        }
    });

    use actix_tls::connect::openssl::TlsConnector;
    use openssl::{
        ssl::{SslConnector, SslMethod},
        x509::X509,
    };

    let mut builder = SslConnector::builder(SslMethod::tls()).unwrap();
    builder
        .cert_store_mut()
        .add_cert(X509::from_pem(cert.as_bytes()).unwrap())
        .unwrap();
    builder.set_alpn_protos(b"\x08http/1.1").unwrap();

    let connector = TlsConnector::service(builder.build());
    let conn = connector
        .call(Connection::new("localhost", srv.connect().unwrap()))
        .await
        .unwrap();
    assert_eq!(conn.hostname(), "localhost");
    assert_eq!(conn.ssl().selected_alpn_protocol(), Some(&b"http/1.1"[..]));
}

#[cfg(feature = "connect")]
#[actix_rt::test]
async fn rustls_connector_bracketed_ipv6() {
    use actix_service::Service as _;
    use actix_tls::connect::{rustls_0_23::TlsConnector, Connection};
    use tokio_rustls_026::rustls::{ClientConfig, RootCertStore};

    // Use IPv4 loopback for transport, but verify the IPv6 address in the certificate.
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["::1".to_owned()]).unwrap();
    let config = rustls_server_config(cert.pem(), signing_key.serialize_pem());

    let srv = TestServer::start(move || {
        Acceptor::new(config.clone())
            .map_err(|err| println!("Rustls error: {err:?}"))
            .and_then(|_stream: TlsStream<TcpStream>| ready(Ok(())))
    });

    let mut roots = RootCertStore::empty();
    roots.add(cert.der().clone()).unwrap();

    let client = ClientConfig::builder_with_provider(aws_lc_rs::default_provider().into())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();

    let host = format!("[::1]:{}", srv.port());
    let conn = TlsConnector::service(client.into())
        .call(Connection::new(host.clone(), srv.connect().unwrap()))
        .await
        .unwrap();

    assert_eq!(conn.hostname(), "[::1]");
    assert_eq!(conn.request(), &host);
}

#[cfg(all(feature = "connect", feature = "native-tls"))]
#[actix_rt::test]
async fn accepts_native_tls_connector() {
    use actix_service::Service as _;
    use actix_tls::connect::{native_tls::TlsConnector, Connection};
    use tokio_native_tls::native_tls;

    let (cert, key) = new_cert_and_key();
    let root = native_tls::Certificate::from_pem(cert.as_bytes()).unwrap();
    let config = rustls_server_config(cert, key);

    let srv = TestServer::start(move || {
        Acceptor::new(config.clone())
            .map_err(|err| println!("Rustls error: {err:?}"))
            .and_then(|_stream: TlsStream<TcpStream>| ready(Ok(())))
    });

    let client = native_tls::TlsConnector::builder()
        .add_root_certificate(root)
        .build()
        .unwrap();
    let connector = TlsConnector::new(client);
    let conn = connector
        .call(Connection::new("localhost", srv.connect().unwrap()))
        .await
        .unwrap();

    assert_eq!(conn.hostname(), "localhost");
}

#[actix_rt::test]
async fn handshake_timeout() {
    let (cert, key) = new_cert_and_key();
    let (tx, rx) = mpsc::channel();

    let srv = TestServer::start({
        let cert = cert.clone();
        let key = key.clone();

        move || {
            let tx = tx.clone();
            let mut tls_acceptor = Acceptor::new(rustls_server_config(cert.clone(), key.clone()));
            tls_acceptor.set_handshake_timeout(Duration::from_millis(50));

            tls_acceptor
                .map_err(move |err| {
                    let _ = tx.send(err);
                })
                .and_then(move |_stream: TlsStream<TcpStream>| ready(Ok(())))
        }
    });

    let _sock = srv
        .connect()
        .expect("cannot connect to test server")
        .into_std()
        .unwrap();

    let err = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("server should emit timeout error for stalled handshake");

    assert!(matches!(err, TlsError::Timeout));
}

#[actix_rt::test]
async fn handshake_error() {
    use tokio::io::AsyncWriteExt as _;

    let (cert, key) = new_cert_and_key();
    let config = rustls_server_config(cert, key);
    let (tx, rx) = mpsc::channel();

    let srv = TestServer::start(move || {
        let tx = tx.clone();

        Acceptor::new(config.clone())
            .map_err(move |err| {
                let _ = tx.send(err);
            })
            .and_then(|_stream: TlsStream<TcpStream>| ready(Ok(())))
    });

    let mut sock = srv.connect().expect("cannot connect to test server");

    // Send a complete TLS record with an invalid content type.
    sock.write_all(&[0xff, 0x03, 0x03, 0x00, 0x01, 0x00])
        .await
        .unwrap();

    let err = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("server should emit error for malformed TLS record");

    assert!(matches!(err, TlsError::Tls(err) if err.kind() == std::io::ErrorKind::InvalidData));
}
