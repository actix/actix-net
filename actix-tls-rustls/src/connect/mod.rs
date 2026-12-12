//! TLS connectors for each supported Rustls version.

#[cfg(any(
    feature = "rustls-0_20-webpki-roots",
    feature = "rustls-0_20-native-roots",
))]
pub mod rustls_0_20;

#[doc(hidden)]
#[cfg(any(
    feature = "rustls-0_20-webpki-roots",
    feature = "rustls-0_20-native-roots",
))]
pub use rustls_0_20 as rustls;

#[cfg(any(
    feature = "rustls-0_21-webpki-roots",
    feature = "rustls-0_21-native-roots",
))]
pub mod rustls_0_21;

#[cfg(feature = "rustls-0_22")]
pub mod rustls_0_22;

#[cfg(feature = "rustls-0_23")]
pub mod rustls_0_23;
