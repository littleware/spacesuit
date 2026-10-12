//! Private mutual TLS for the bounded Controller and Hub control endpoints.
//! Trust and the two identities are installation-local. This module has no
//! provider SDK, enrolment protocol, or administration dispatch.
mod acceptor;
pub use acceptor::{ControlTlsAcceptor, ControlTlsStream};
use std::{fmt, fs, io, io::Read, net::TcpStream, path::Path, sync::Arc, time::Duration};

use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, DistinguishedName,
    Error, RootCertStore, ServerConfig, SignatureScheme, StreamOwned,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{WebPkiSupportedAlgorithms, ring, verify_tls13_signature},
    pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime},
    server::danger::{ClientCertVerified, ClientCertVerifier},
};

use crate::configuration::Digest;
use zeroize::Zeroizing;

// DER OID values for id-kp-serverAuth and id-kp-clientAuth (RFC 5280).
const SERVER_AUTH: &[u8] = &[43, 6, 1, 5, 5, 7, 3, 1];
const CLIENT_AUTH: &[u8] = &[43, 6, 1, 5, 5, 7, 3, 2];
const MAX_MATERIAL_BYTES: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlTlsRole {
    Controller,
    Hub,
}

impl ControlTlsRole {
    pub const fn peer(self) -> Self {
        match self {
            Self::Controller => Self::Hub,
            Self::Hub => Self::Controller,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ControlTlsIdentity {
    pub controller: String,
    pub hub: String,
}

impl ControlTlsIdentity {
    /// The fingerprint binds the runtime and exact installation namespace UIDs.
    pub fn new(installation: &Digest) -> Self {
        let scope = &installation.as_str()[7..];
        // A DNS label is at most 63 bytes; keep the complete digest in two labels.
        let scope = format!("{}.{}", &scope[..32], &scope[32..]);
        Self {
            controller: format!("controller.{scope}.spacesuit.internal"),
            hub: format!("hub.{scope}.spacesuit.internal"),
        }
    }

    fn name(&self, role: ControlTlsRole) -> &str {
        match role {
            ControlTlsRole::Controller => &self.controller,
            ControlTlsRole::Hub => &self.hub,
        }
    }

    pub fn server_name(&self, role: ControlTlsRole) -> io::Result<ServerName<'static>> {
        ServerName::try_from(self.name(role).to_owned()).map_err(|_| invalid_material())
    }
}

/// A coherent projected generation. Private key Debug output is never exposed.
pub struct ControlTlsMaterial {
    authority: CertificateDer<'static>,
    certificate: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
}

impl fmt::Debug for ControlTlsMaterial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ControlTlsMaterial([private])")
    }
}

impl ControlTlsMaterial {
    pub fn from_der(authority: Vec<u8>, certificate: Vec<u8>, key: Vec<u8>) -> io::Result<Self> {
        let key = Zeroizing::new(key);
        if [&authority, &certificate, &*key]
            .into_iter()
            .any(|value| value.is_empty() || value.len() as u64 > MAX_MATERIAL_BYTES)
        {
            return Err(invalid_material());
        }
        Ok(Self {
            authority: authority.into(),
            certificate: certificate.into(),
            key: PrivateKeyDer::try_from(key.as_slice())
                .map_err(|_| invalid_material())?
                .clone_key(),
        })
    }

    /// Kubernetes switches the projected volume's `..data` symlink atomically.
    /// Resolve it once so a reload cannot combine keys from different generations.
    /// A removed or incomplete generation is an error, never a partial reload.
    pub fn load_projected(directory: &Path) -> io::Result<Self> {
        let generation =
            fs::canonicalize(directory.join("..data")).map_err(|_| invalid_material())?;
        let read = |name: &str| -> io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            fs::File::open(generation.join(name))
                .map_err(|_| invalid_material())?
                .take(MAX_MATERIAL_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| invalid_material())?;
            Ok(bytes)
        };
        Self::from_der(read("ca.der")?, read("cert.der")?, read("key.der")?)
    }

    /// Authority identity is shared by both roles. Renewal changes the authority,
    /// so revocation removes old trust without a CRL or a second credential store.
    pub fn generation(&self) -> Digest {
        Digest::of_bytes(self.authority.as_ref())
    }

    pub fn server_config(
        &self,
        identity: &ControlTlsIdentity,
        role: ControlTlsRole,
    ) -> io::Result<Arc<ServerConfig>> {
        self.verify_local(identity.name(role), SERVER_AUTH)?;
        let mut config = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| invalid_material())?
            .with_client_cert_verifier(Arc::new(PeerVerifier::new(
                &self.authority,
                identity.name(role.peer()),
            )?))
            .with_single_cert(vec![self.certificate.clone()], self.key.clone_key())
            .map_err(|_| invalid_material())?;
        config.max_early_data_size = 0;
        config.send_tls13_tickets = 0;
        config.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
        Ok(Arc::new(config))
    }

    pub fn client_config(
        &self,
        identity: &ControlTlsIdentity,
        role: ControlTlsRole,
    ) -> io::Result<Arc<ClientConfig>> {
        self.verify_local(identity.name(role), CLIENT_AUTH)?;
        let mut config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| invalid_material())?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PeerVerifier::new(
                &self.authority,
                identity.name(role.peer()),
            )?))
            .with_client_auth_cert(vec![self.certificate.clone()], self.key.clone_key())
            .map_err(|_| invalid_material())?;
        config.enable_early_data = false;
        config.resumption = rustls::client::Resumption::disabled();
        Ok(Arc::new(config))
    }

    /// Authenticate an already connected socket before any operation frames.
    /// Address resolution belongs to the caller; peer identity comes only from
    /// the selected installation and the opposite fixed service role.
    pub fn connect(
        &self,
        identity: &ControlTlsIdentity,
        role: ControlTlsRole,
        mut socket: TcpStream,
        timeout: Duration,
    ) -> io::Result<StreamOwned<ClientConnection, TcpStream>> {
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(timeout))?;
        let mut connection = ClientConnection::new(
            self.client_config(identity, role)?,
            identity.server_name(role.peer())?,
        )
        .map_err(|_| invalid_material())?;
        while connection.is_handshaking() {
            connection.complete_io(&mut socket)?;
        }
        Ok(StreamOwned::new(connection, socket))
    }

    fn verify_local(&self, name: &str, usage: &'static [u8]) -> io::Result<()> {
        PeerVerifier::new(&self.authority, name)?
            .verify(&self.certificate, &[], UnixTime::now(), usage)
            .map_err(|_| invalid_material())
    }
}

fn invalid_material() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "private control TLS material is invalid",
    )
}

#[derive(Debug)]
struct PeerVerifier {
    roots: RootCertStore,
    name: ServerName<'static>,
    exact_dns_name: String,
    algorithms: WebPkiSupportedAlgorithms,
    subjects: Vec<DistinguishedName>,
}

impl PeerVerifier {
    fn new(authority: &CertificateDer<'_>, name: &str) -> io::Result<Self> {
        let mut roots = RootCertStore::empty();
        roots
            .add(authority.clone().into_owned())
            .map_err(|_| invalid_material())?;
        let name = ServerName::try_from(name.to_owned()).map_err(|_| invalid_material())?;
        let ServerName::DnsName(dns_name) = &name else {
            return Err(invalid_material());
        };
        Ok(Self {
            subjects: roots.subjects(),
            roots,
            exact_dns_name: dns_name.as_ref().to_owned(),
            name,
            algorithms: ring::default_provider().signature_verification_algorithms,
        })
    }

    fn verify(
        &self,
        certificate: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
        usage: &'static [u8],
    ) -> Result<(), Error> {
        let invalid =
            |_| Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure);
        let end = webpki::EndEntityCert::try_from(certificate).map_err(invalid)?;
        end.verify_for_usage(
            self.algorithms.all,
            &self.roots.roots,
            intermediates,
            now,
            webpki::KeyUsage::required(usage),
            None,
            None,
        )
        .map_err(invalid)?;
        end.verify_is_valid_for_subject_name(&self.name)
            .map_err(invalid)?;
        // WebPKI performs standard name verification above. This additional
        // installation policy excludes wildcard/alternate DNS identities.
        if !end
            .valid_dns_names()
            .eq(std::iter::once(self.exact_dns_name.as_str()))
        {
            return Err(Error::InvalidCertificate(CertificateError::NotValidForName));
        }
        Ok(())
    }

    fn signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, certificate, signature, &self.algorithms)
    }
}

impl ServerCertVerifier for PeerVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        _ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if server_name != &self.name {
            return Err(Error::InvalidCertificate(CertificateError::NotValidForName));
        }
        self.verify(end_entity, intermediates, now, SERVER_AUTH)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("private control requires TLS 1.3".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

impl ClientCertVerifier for PeerVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &self.subjects
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        self.verify(end_entity, intermediates, now, CLIENT_AUTH)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("private control requires TLS 1.3".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}
