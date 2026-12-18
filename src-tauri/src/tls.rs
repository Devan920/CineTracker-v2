use std::sync::{Arc, LazyLock};
use std::time::Duration;

use reqwest::header::HeaderMap;
use reqwest::{redirect, Client};
use rustls::crypto::ring;
use rustls::{ClientConfig, RootCertStore};

use crate::error::AppResult;

/// Shared pure-Rust `rustls` (`ring` + `webpki-roots`) client configuration.
/// Works identically across Android (`aarch64-linux-android`, `armv7-linux-androideabi`),
/// Linux CI runners, and Windows without requiring OpenSSL, CMake, or JNI verifier hooks.
static TLS_CONFIG: LazyLock<ClientConfig> = LazyLock::new(|| {
    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    // Explicitly use `ring` to keep Android NDK cross-compilation simple and free of CMake/aws-lc-sys.
    #[allow(deprecated)]
    let provider = Arc::new(ring::default_provider());
    ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("rustls default protocol versions must be valid")
        .with_root_certificates(root_store)
        .with_no_client_auth()
});

pub fn build_http_client(
    default_headers: HeaderMap,
    connect_timeout: Duration,
    timeout: Duration,
    max_redirects: usize,
) -> AppResult<Client> {
    let client = Client::builder()
        .use_preconfigured_tls(TLS_CONFIG.clone())
        .default_headers(default_headers)
        .connect_timeout(connect_timeout)
        .timeout(timeout)
        .redirect(redirect::Policy::limited(max_redirects))
        .build()?;
    Ok(client)
}
