//! Whose word counts for a certificate: the computer's.
//!
//! An Installation may have a certificate that only this computer's owner trusts. So HTTP
//! and the live connection ask the same system, or a member would sign in and then never
//! be connected.

use std::sync::Arc;

use rustls::{ClientConfig, crypto::aws_lc_rs};
use rustls_platform_verifier::BuilderVerifierExt;

pub(crate) fn of_the_system() -> Result<ClientConfig, rustls::Error> {
    let mut trust = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_platform_verifier()?
        .with_no_client_auth();
    trust.alpn_protocols = vec!["http/1.1".into()];
    Ok(trust)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use parking_lot::Mutex;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    use tokio::net::TcpListener;
    use tokio_rustls::TlsAcceptor;

    use super::*;
    use crate::{
        address::Address,
        keep::Keep,
        realtime::{Realtime, RealtimeEvent},
        session::Session,
    };

    /// Answers nobody, and writes down who accepted its certificate.
    struct Server {
        address: Address,
        certificate: CertificateDer<'static>,
        let_in: Arc<Mutex<Vec<bool>>>,
    }

    impl Server {
        async fn start() -> Self {
            let made = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
            let certificate = made.cert.der().clone();
            let key = PrivateKeyDer::try_from(made.signing_key.serialize_der()).unwrap();
            let config = rustls::ServerConfig::builder_with_provider(Arc::new(
                aws_lc_rs::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certificate.clone()], key)
            .unwrap();
            let acceptor = TlsAcceptor::from(Arc::new(config));
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let let_in = Arc::new(Mutex::new(Vec::new()));
            let seen = let_in.clone();
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let accepted = acceptor.accept(stream).await.is_ok();
                    seen.lock().push(accepted);
                }
            });
            Self {
                address: Address::typed(&format!("https://localhost:{port}")).unwrap(),
                certificate,
                let_in,
            }
        }

        /// What came of the connections since the last time. The server hears of a refusal
        /// a moment after this side made it.
        async fn heard(&self) -> Vec<bool> {
            for _ in 0..250 {
                let heard = std::mem::take(&mut *self.let_in.lock());
                if !heard.is_empty() {
                    return heard;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            panic!("nobody tried to connect");
        }

        /// Whether HTTP and the live connection accept the certificate.
        async fn is_trusted(&self, trust: ClientConfig) -> [bool; 2] {
            let session = Session::trusting(trust, self.address.clone(), Keep::nowhere()).unwrap();
            assert!(session.me().await.is_err());
            let http = self.heard().await;
            let (_realtime, mut events) = Realtime::connect(session);
            assert!(matches!(
                events.recv().await,
                Some(RealtimeEvent::Disconnected { .. })
            ));
            let live = self.heard().await;
            [http, live].map(|heard| heard.iter().all(|let_in| *let_in))
        }
    }

    #[tokio::test]
    async fn a_certificate_nobody_vouches_for_ends_both_connections() {
        let server = Server::start().await;
        let trust = of_the_system().unwrap();
        assert_eq!(server.is_trusted(trust).await, [false, false]);
    }

    /// The very same certificate, so it was refused for nothing else.
    #[tokio::test]
    async fn a_certificate_this_computer_knows_is_good_for_both_connections() {
        let server = Server::start().await;
        let mut known = rustls::RootCertStore::empty();
        known.add(server.certificate.clone()).unwrap();
        let mut trust = of_the_system().unwrap();
        trust.dangerous().set_certificate_verifier(
            rustls::client::WebPkiServerVerifier::builder_with_provider(
                Arc::new(known),
                Arc::new(aws_lc_rs::default_provider()),
            )
            .build()
            .unwrap(),
        );
        assert_eq!(server.is_trusted(trust).await, [true, true]);
    }
}
