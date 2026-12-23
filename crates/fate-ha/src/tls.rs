// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Which certificates to trust.

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, ring};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use rustls_platform_verifier::BuilderVerifierExt;

/// A TLS configuration that trusts what the operating system trusts, or anything at all.
///
/// The provider is handed over rather than installed process-wide, so nothing here can collide
/// with another part of the app that has already chosen one.
pub(crate) fn client_config(
    allow_invalid_certificate: bool,
) -> Result<Arc<ClientConfig>, rustls::Error> {
    #[expect(
        deprecated,
        reason = "ring builds without the C toolchain that the post-quantum provider needs"
    )]
    let provider = Arc::new(ring::default_provider());
    let builder = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()?;

    let builder = if allow_invalid_certificate {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(DangerouslyAcceptAnyCertificate(provider)))
    } else {
        builder.with_platform_verifier()?
    };
    Ok(Arc::new(builder.with_no_client_auth()))
}

/// Accepts any certificate, for a self-signed server on a home network whose owner asked for it.
///
/// The handshake signature is not checked either. Anybody can sign for a certificate they made up,
/// so checking protects nothing, and it would turn away the version 1 certificates that old
/// `openssl` recipes make, because reading the key out of one is already refused.
#[derive(Debug)]
struct DangerouslyAcceptAnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for DangerouslyAcceptAnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
