//! TLS configuration shared by the SMTP and IMAP listeners (STARTTLS and implicit TLS).

use std::sync::Arc;

use rustls::ServerConfig;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

use crate::config::SmtpConfig;

pub fn server_config(cfg: &SmtpConfig) -> anyhow::Result<Arc<ServerConfig>> {
    let (certs, key) = match (&cfg.tls_cert, &cfg.tls_key) {
        (Some(cert), Some(key)) => {
            let certs = CertificateDer::pem_file_iter(cert)
                .map_err(|e| anyhow::anyhow!("cannot read {}: {e}", cert.display()))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| anyhow::anyhow!("invalid certificate {}: {e}", cert.display()))?;
            let key = PrivateKeyDer::from_pem_file(key).map_err(|e| anyhow::anyhow!("invalid private key {}: {e}", key.display()))?;
            (certs, key)
        }
        _ => {
            tracing::info!(hostname = %cfg.hostname, "using a self-signed certificate for TLS");
            let generated = rcgen::generate_simple_self_signed(vec![cfg.hostname.clone(), "localhost".into()])?;
            let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(generated.key_pair.serialize_der()));
            (vec![generated.cert.der().clone()], key)
        }
    };
    let config = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certs, key)?;
    Ok(Arc::new(config))
}
