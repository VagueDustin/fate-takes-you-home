// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Which servers get the token over an encrypted connection.

mod common;

use std::sync::Arc;

use common::{Listener, options_for, serve, soon};
use fate_fake_ha::{FakeHomeAssistant, House};
use fate_ha::{ClientOptions, ConnectionState, Hub};
use rcgen::{KeyPair, PublicKeyData};
use rustls::ServerConfig;
use rustls::crypto::ring;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::sign::{CertifiedKey, SingleCertAndKey};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio_rustls::TlsAcceptor;

/// Puts a self-signed HTTPS front on the server, as somebody's reverse proxy would.
async fn encrypt(server: &FakeHomeAssistant) -> String {
    let certified = rcgen::generate_simple_self_signed(["localhost".to_owned()])
        .expect("a certificate for this test alone");
    encrypt_with(server, certified.cert.der().clone(), &certified.signing_key).await
}

async fn encrypt_with(
    server: &FakeHomeAssistant,
    certificate: CertificateDer<'static>,
    key: &KeyPair,
) -> String {
    #[expect(deprecated, reason = "the provider the client uses")]
    let provider = Arc::new(ring::default_provider());
    let key = PrivatePkcs8KeyDer::from(key.serialize_der());
    let key = provider
        .key_provider
        .load_private_key(key.into())
        .expect("a key ring can use");
    // Handed over unchecked: the builder would refuse the certificates this is here to show.
    let identity = SingleCertAndKey::from(CertifiedKey::new(vec![certificate], key));
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("the default versions")
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(identity));

    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let behind = server.url().replace("http://", "");
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            if let Ok(mut outside) = acceptor.accept(stream).await {
                let mut inside = TcpStream::connect(&behind).await.expect("the server");
                let _ = copy_bidirectional(&mut outside, &mut inside).await;
            }
        }
    });
    format!("https://127.0.0.1:{port}")
}

#[tokio::test]
async fn a_self_signed_certificate_is_refused_before_the_token_is_sent() {
    let server = serve(House::empty()).await;
    let url = encrypt(&server).await;
    let hub = Hub::new(Handle::current(), |_| {});

    let outcome = hub.test_connection(options_for(&url, server.token()));
    let error = soon("a verdict", outcome)
        .await
        .expect_err("an untrusted certificate");

    assert!(error.to_string().contains("certificate"), "{error}");
    assert!(server.received().is_empty());
}

#[tokio::test]
async fn a_self_signed_certificate_is_accepted_when_asked_for() {
    let server = serve(House::empty()).await;
    let url = encrypt(&server).await;
    let mut listener = Listener::start(ClientOptions {
        allow_invalid_certificate: true,
        ..options_for(&url, server.token())
    });
    listener.reaches(ConnectionState::Connected).await;
    listener
        .client
        .get_states()
        .await
        .expect("a working connection");
}

/// One DER element.
fn der(tag: u8, contents: &[&[u8]]) -> Vec<u8> {
    let contents = contents.concat();
    let mut element = vec![tag];
    match u8::try_from(contents.len()).expect("a small certificate") {
        short @ ..0x80 => element.push(short),
        long => element.extend([0x81, long]),
    }
    element.extend(contents);
    element
}

/// A version 1 certificate, which is what `openssl x509 -req -signkey` has always made and what
/// many home servers still show. Nothing checks who signed it, so nobody did.
fn version_one_certificate(key: &KeyPair) -> CertificateDer<'static> {
    let algorithm = der(0x30, &[&[0x06, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 3, 2]]);
    let nobody = der(0x30, &[]);
    let validity = der(
        0x30,
        &[
            &der(0x17, &[b"200101000000Z"]),
            &der(0x17, &[b"400101000000Z"]),
        ],
    );
    let body = der(
        0x30,
        &[
            &der(0x02, &[&[1]]),
            &algorithm,
            &nobody,
            &validity,
            &nobody,
            &key.subject_public_key_info(),
        ],
    );
    der(0x30, &[&body, &algorithm, &der(0x03, &[&[0; 9]])]).into()
}

#[tokio::test]
async fn an_old_fashioned_certificate_is_accepted_when_asked_for() {
    let server = serve(House::empty()).await;
    let key = KeyPair::generate().expect("a key for this test alone");
    let url = encrypt_with(&server, version_one_certificate(&key), &key).await;
    let hub = Hub::new(Handle::current(), |_| {});

    let outcome = hub.test_connection(ClientOptions {
        allow_invalid_certificate: true,
        ..options_for(&url, server.token())
    });
    soon("a verdict", outcome)
        .await
        .expect("a certificate nobody checks");
}
