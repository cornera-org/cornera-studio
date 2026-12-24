//! Devices make their own certificates, so no authority vouches for them.
//! Instead, a device has to come back with the one it had at first.

use crate::{Error, Result, hex};
use reqwest::blocking::{Client, ClientBuilder};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, aws_lc_rs, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

#[derive(Debug)]
pub struct Pin {
    fingerprint: OnceLock<String>,
    provider: CryptoProvider,
}

impl Pin {
    /// Without a fingerprint, the first certificate becomes the right one.
    pub fn new(fingerprint: Option<&str>) -> Arc<Self> {
        let known = OnceLock::new();
        if let Some(fingerprint) = fingerprint {
            let _ = known.set(fingerprint.to_owned());
        }
        Arc::new(Self {
            fingerprint: known,
            provider: aws_lc_rs::default_provider(),
        })
    }

    pub fn fingerprint(&self) -> Option<&str> {
        self.fingerprint.get().map(String::as_str)
    }

    pub fn client(self: &Arc<Self>) -> Result<Client> {
        let config = ClientConfig::builder_with_provider(Arc::new(self.provider.clone()))
            .with_safe_default_protocol_versions()
            .map_err(|_| Error::Protocol)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::clone(self) as _)
            .with_no_client_auth();
        ClientBuilder::new()
            .tls_backend_preconfigured(config)
            // The device is right here, whatever the system uses to go outside.
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            // Devices close them after 8 seconds.
            .pool_idle_timeout(Duration::from_secs(6))
            .build()
            .map_err(|_| Error::Protocol)
    }
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let found = hex(&Sha256::digest(certificate));
        if *self.fingerprint.get_or_init(|| found.clone()) == found {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(CertificateError::ApplicationVerificationFailure.into())
        }
    }

    // That it has the key of the certificate, too.

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls12_signature(message, certificate, signature, known)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, certificate, signature, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// What went wrong while asking.
pub fn failure(error: &reqwest::Error) -> Error {
    let refused = CertificateError::ApplicationVerificationFailure;
    let refused = rustls::Error::InvalidCertificate(refused);
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(it) = cause {
        if it.downcast_ref() == Some(&refused) {
            return Error::OtherDevice;
        }
        // The source of an I/O error is not the error inside of it.
        let inside = it
            .downcast_ref::<std::io::Error>()
            .and_then(|it| it.get_ref());
        cause = inside.map_or_else(|| it.source(), |it| Some(it));
    }
    if error.is_decode() {
        Error::Protocol
    } else {
        Error::Unreachable
    }
}
