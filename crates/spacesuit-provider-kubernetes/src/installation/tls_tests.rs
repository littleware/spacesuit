use super::*;
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection,
    crypto::ring,
    pki_types::{CertificateDer, PrivateKeyDer},
};
use spacesuit_core::runtime_control::{
    RuntimeControllerControlRequest, read_runtime_controller_frame, write_runtime_controller_frame,
};
use std::{io::Cursor, sync::Arc};

fn deployment() -> Deployment {
    let mut deployment: Deployment =
        serde_json::from_value(crate::test_support::deployment()).unwrap();
    deployment.control_tls = Some(crate::ControlTls {
        controller_secret_name: crate::ObjectName::new("controller-tls").unwrap(),
        hub_secret_name: crate::ObjectName::new("hub-tls").unwrap(),
    });
    deployment
}

fn material(generation: &ControlCertificates, role: ControlTlsRole) -> ControlTlsMaterial {
    match role {
        ControlTlsRole::Controller => generation.controller_material(),
        ControlTlsRole::Hub => generation.hub_material(),
    }
    .unwrap()
}

fn client_config(
    generation: &ControlCertificates,
    server_role: ControlTlsRole,
) -> Arc<ClientConfig> {
    material(generation, server_role.peer())
        .client_config(&generation.identity(), server_role.peer())
        .unwrap()
}

fn server_config(generation: &ControlCertificates, role: ControlTlsRole) -> Arc<ServerConfig> {
    material(generation, role)
        .server_config(&generation.identity(), role)
        .unwrap()
}

fn exchange(
    generation: &ControlCertificates,
    role: ControlTlsRole,
    client: Arc<ClientConfig>,
    server: Arc<ServerConfig>,
) -> Result<(ClientConnection, ServerConnection), rustls::Error> {
    let mut client =
        ClientConnection::new(client, generation.identity().server_name(role).unwrap())?;
    let mut server = ServerConnection::new(server)?;
    // In-memory TLS records exercise the actual certificate and signature checks.
    for _ in 0..8 {
        let mut wire = Vec::new();
        client.write_tls(&mut wire).unwrap();
        if !wire.is_empty() {
            server.read_tls(&mut Cursor::new(wire)).unwrap();
            server.process_new_packets()?;
        }
        let mut wire = Vec::new();
        server.write_tls(&mut wire).unwrap();
        if !wire.is_empty() {
            client.read_tls(&mut Cursor::new(wire)).unwrap();
            client.process_new_packets()?;
        }
        if !client.is_handshaking() && !server.is_handshaking() {
            return Ok((client, server));
        }
    }
    panic!("TLS handshake did not finish");
}

#[test]
fn private_tls_exchanges_existing_frames_and_refuses_admin_or_plaintext() {
    // TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001, K22.
    let generation = ControlCertificates::issue(&deployment(), SystemTime::now()).unwrap();
    let role = ControlTlsRole::Controller;
    let (mut client, mut server) = exchange(
        &generation,
        role,
        client_config(&generation, role),
        server_config(&generation, role),
    )
    .unwrap();
    assert_eq!(
        client.protocol_version(),
        Some(rustls::ProtocolVersion::TLSv1_3)
    );
    assert_eq!(client.handshake_kind(), Some(rustls::HandshakeKind::Full));
    write_runtime_controller_frame(client.writer(), &RuntimeControllerControlRequest::Health)
        .unwrap();
    let mut wire = Vec::new();
    client.write_tls(&mut wire).unwrap();
    server.read_tls(&mut Cursor::new(wire)).unwrap();
    server.process_new_packets().unwrap();
    let request: RuntimeControllerControlRequest =
        read_runtime_controller_frame(server.reader()).unwrap();
    assert_eq!(request, RuntimeControllerControlRequest::Health);

    // A valid Hub still cannot use the private administration request schema.
    let admin = serde_json::json!({"kind":"register", "preparedInputs":{}});
    write_runtime_controller_frame(client.writer(), &admin).unwrap();
    let mut wire = Vec::new();
    client.write_tls(&mut wire).unwrap();
    server.read_tls(&mut Cursor::new(wire)).unwrap();
    server.process_new_packets().unwrap();
    assert!(
        read_runtime_controller_frame::<RuntimeControllerControlRequest>(server.reader()).is_err()
    );
    let mut plain_server = ServerConnection::new(server_config(&generation, role)).unwrap();
    let mut plain_request = Vec::new();
    write_runtime_controller_frame(&mut plain_request, &RuntimeControllerControlRequest::Health)
        .unwrap();
    let read = plain_server.read_tls(&mut Cursor::new(plain_request));
    assert!(read.is_err() || plain_server.process_new_packets().is_err());
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum InvalidPeer {
    Untrusted,
    WrongName,
    Wildcard,
    CommonNameOnly,
    WrongUsage,
    NoUsage,
    Expired,
    Future,
}

impl InvalidPeer {
    pub(crate) const ALL: [Self; 8] = [
        Self::Untrusted,
        Self::WrongName,
        Self::Wildcard,
        Self::CommonNameOnly,
        Self::WrongUsage,
        Self::NoUsage,
        Self::Expired,
        Self::Future,
    ];
}

/// Skip local identity validation so the receiving endpoint must reject the
/// certificate. The client still verifies that endpoint's installed authority.
pub(crate) fn invalid_client(
    generation: &ControlCertificates,
    role: ControlTlsRole,
    case: Option<InvalidPeer>,
) -> Arc<ClientConfig> {
    let leaf = case.map(|case| invalid_leaf(generation, role, false, case));
    raw_client(generation, leaf.as_ref())
}

fn invalid_leaf(
    generation: &ControlCertificates,
    role: ControlTlsRole,
    server: bool,
    case: InvalidPeer,
) -> IssuedCertificate {
    let names = generation.identity();
    let name = match role {
        ControlTlsRole::Controller => names.controller,
        ControlTlsRole::Hub => names.hub,
    };
    let mut params = CertificateParams::new(vec![name.clone()]).unwrap();
    let now = SystemTime::now();
    params.not_before = (now - Duration::from_secs(60)).into();
    params.not_after = (now + Duration::from_secs(3600)).into();
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![if server {
        ExtendedKeyUsagePurpose::ServerAuth
    } else {
        ExtendedKeyUsagePurpose::ClientAuth
    }];
    match case {
        InvalidPeer::Untrusted => {}
        InvalidPeer::WrongName => {
            params.subject_alt_names = vec![rcgen::SanType::DnsName(
                "wrong.spacesuit.internal".try_into().unwrap(),
            )]
        }
        InvalidPeer::Wildcard => {
            params.subject_alt_names = vec![rcgen::SanType::DnsName(
                format!("*.{}", name.split_once('.').unwrap().1)
                    .try_into()
                    .unwrap(),
            )]
        }
        InvalidPeer::CommonNameOnly => {
            params.subject_alt_names.clear();
            params.distinguished_name.push(DnType::CommonName, name);
        }
        InvalidPeer::WrongUsage => {
            params.extended_key_usages = vec![if server {
                ExtendedKeyUsagePurpose::ClientAuth
            } else {
                ExtendedKeyUsagePurpose::ServerAuth
            }]
        }
        InvalidPeer::NoUsage => params.extended_key_usages.clear(),
        InvalidPeer::Expired => {
            params.not_before = (now - Duration::from_secs(7200)).into();
            params.not_after = (now - Duration::from_secs(3600)).into();
        }
        InvalidPeer::Future => {
            params.not_before = (now + Duration::from_secs(3600)).into();
            params.not_after = (now + Duration::from_secs(7200)).into();
        }
    }
    let key = Zeroizing::new(KeyPair::generate().unwrap());
    let signer = Zeroizing::new(match case {
        InvalidPeer::Untrusted => KeyPair::generate().unwrap(),
        _ => KeyPair::try_from(generation.signing_key.as_slice()).unwrap(),
    });
    let mut issuer_params = CertificateParams::default();
    issuer_params
        .distinguished_name
        .push(DnType::CommonName, "Spacesuit private control");
    let issuer = Issuer::new(issuer_params, &*signer);
    let certificate = params.signed_by(&*key, &issuer).unwrap();
    IssuedCertificate {
        certificate: certificate.der().to_vec(),
        key: key.serialize_der(),
    }
}

fn raw_client(
    generation: &ControlCertificates,
    leaf: Option<&IssuedCertificate>,
) -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from(generation.authority.clone()))
        .unwrap();
    let builder = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(roots);
    Arc::new(match leaf {
        Some(leaf) => builder
            .with_client_auth_cert(
                vec![leaf.certificate.clone().into()],
                PrivateKeyDer::try_from(leaf.key.as_slice())
                    .unwrap()
                    .clone_key(),
            )
            .unwrap(),
        None => builder.with_no_client_auth(),
    })
}

fn raw_server(leaf: &IssuedCertificate) -> Arc<ServerConfig> {
    Arc::new(
        ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf.certificate.clone().into()],
                PrivateKeyDer::try_from(leaf.key.as_slice())
                    .unwrap()
                    .clone_key(),
            )
            .unwrap(),
    )
}

#[test]
fn both_roles_reject_wrong_name_usage_and_validity_before_frames() {
    let generation = ControlCertificates::issue(&deployment(), SystemTime::now()).unwrap();
    for role in [ControlTlsRole::Controller, ControlTlsRole::Hub] {
        for case in InvalidPeer::ALL {
            assert!(
                exchange(
                    &generation,
                    role,
                    invalid_client(&generation, role.peer(), Some(case)),
                    server_config(&generation, role)
                )
                .is_err(),
                "{role:?} rejected client {case:?}"
            );
            let peer = invalid_leaf(&generation, role, true, case);
            assert!(
                exchange(
                    &generation,
                    role,
                    client_config(&generation, role),
                    raw_server(&peer)
                )
                .is_err(),
                "{role:?} rejected server {case:?}"
            );
        }
        assert!(
            exchange(
                &generation,
                role,
                raw_client(&generation, None),
                server_config(&generation, role)
            )
            .is_err()
        );
    }
}

#[test]
fn renewal_changes_trust_and_old_credentials_cannot_resume() {
    let deployment = deployment();
    let now = SystemTime::now();
    let old = ControlCertificates::issue(&deployment, now).unwrap();
    assert!(!old.renewal_due(now));
    let boundary = UNIX_EPOCH + Duration::from_secs(old.not_after) - RENEW_BEFORE;
    assert!(!old.renewal_due(boundary - Duration::from_secs(1)));
    assert!(old.renewal_due(boundary));
    let next = ControlCertificates::issue(&deployment, now).unwrap();
    assert_ne!(old.generation(), next.generation());
    assert_eq!(old.identity(), next.identity());
    for role in [ControlTlsRole::Controller, ControlTlsRole::Hub] {
        let old_client = client_config(&old, role);
        exchange(&old, role, old_client.clone(), server_config(&old, role)).unwrap();
        assert!(exchange(&old, role, old_client, server_config(&next, role)).is_err());
        assert!(
            exchange(
                &next,
                role,
                client_config(&next, role),
                server_config(&old, role)
            )
            .is_err()
        );
        let (_, server) = exchange(
            &next,
            role,
            client_config(&next, role),
            server_config(&next, role),
        )
        .unwrap();
        assert_eq!(server.handshake_kind(), Some(rustls::HandshakeKind::Full));
    }

    let secrets = next.secrets(&deployment).unwrap();
    assert_eq!(secrets[0].metadata.name.as_deref(), Some("controller-tls"));
    assert_eq!(secrets[1].metadata.name.as_deref(), Some("hub-tls"));
    for secret in secrets {
        assert_eq!(
            secret
                .data
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["ca.der", "cert.der", "key.der"]
        );
    }
    assert_eq!(format!("{next:?}"), "ControlCertificates([private])");
    let mut wrong_installation = deployment;
    wrong_installation.system_namespace.uid =
        crate::ObjectUid::new("00000000-0000-0000-0000-000000000099").unwrap();
    assert!(next.secrets(&wrong_installation).is_err());
}

#[test]
fn incoherent_or_expired_local_material_never_opens_an_endpoint() {
    let deployment = deployment();
    let now = SystemTime::now();
    let good = ControlCertificates::issue(&deployment, now).unwrap();
    let other = ControlCertificates::issue(&deployment, now).unwrap();
    let mixed = ControlTlsMaterial::from_der(
        good.authority.clone(),
        good.controller.certificate.clone(),
        other.controller.key.clone(),
    )
    .unwrap();
    assert!(
        mixed
            .server_config(&good.identity(), ControlTlsRole::Controller)
            .is_err()
    );
    for issued in [
        now - LIFETIME - Duration::from_secs(60),
        now + CLOCK_SKEW + Duration::from_secs(60),
    ] {
        let invalid = ControlCertificates::issue(&deployment, issued).unwrap();
        assert!(invalid.secrets(&deployment).is_err());
    }
}

#[test]
fn retiring_a_generation_closes_open_connections_and_buffered_frames() {
    for role in [ControlTlsRole::Controller, ControlTlsRole::Hub] {
        retire_generation(role);
    }
}

fn retire_generation(role: ControlTlsRole) {
    use spacesuit_core::runtime_control::private_tls::ControlTlsAcceptor;
    use std::{
        io::Read,
        net::{TcpListener, TcpStream},
        sync::mpsc,
        thread,
    };
    let deployment = deployment();
    let old = ControlCertificates::issue(&deployment, SystemTime::now()).unwrap();
    let next = ControlCertificates::issue(&deployment, SystemTime::now()).unwrap();
    let acceptor = ControlTlsAcceptor::default();
    acceptor
        .install(&material(&old, role), &old.identity(), role)
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server_acceptor = acceptor.clone();
    let (accepted_tx, accepted_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (retired_tx, retired_rx) = mpsc::channel();
    let server = thread::spawn(move || {
        let socket = listener.accept().unwrap().0;
        // Model a socket accepted from a nonblocking macOS listener. Delay the
        // client's first TLS bytes so an inherited WouldBlock cannot pass.
        socket.set_nonblocking(true).unwrap();
        accepted_tx.send(()).unwrap();
        let mut stream = server_acceptor
            .accept(socket, Duration::from_secs(3))
            .unwrap();
        assert_eq!(server_acceptor.confirmed_generation().unwrap(), None);
        let request: RuntimeControllerControlRequest =
            read_runtime_controller_frame(&mut stream).unwrap();
        assert_eq!(request, RuntimeControllerControlRequest::Health);
        write_runtime_controller_frame(&mut stream, &request).unwrap();
        stream.confirm_request().unwrap();
        ready_tx.send(()).unwrap();
        retired_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(stream.read(&mut [0_u8; 1]).is_err());
    });
    let socket = TcpStream::connect_timeout(&address, Duration::from_secs(3)).unwrap();
    accepted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    thread::sleep(Duration::from_millis(25));
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    socket
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let client = ClientConnection::new(
        client_config(&old, role),
        old.identity().server_name(role).unwrap(),
    )
    .unwrap();
    let mut stream = rustls::StreamOwned::new(client, socket);
    write_runtime_controller_frame(&mut stream, &RuntimeControllerControlRequest::Health).unwrap();
    let response: RuntimeControllerControlRequest =
        read_runtime_controller_frame(&mut stream).unwrap();
    assert_eq!(response, RuntimeControllerControlRequest::Health);
    ready_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(
        acceptor.confirmed_generation().unwrap(),
        Some(old.generation())
    );
    acceptor
        .install(&material(&next, role), &next.identity(), role)
        .unwrap();
    assert_eq!(acceptor.generation().unwrap(), Some(next.generation()));
    assert_eq!(acceptor.confirmed_generation().unwrap(), None);
    retired_tx.send(()).unwrap();
    assert!(!matches!(stream.read(&mut [0_u8; 1]), Ok(count) if count > 0));
    server.join().unwrap();
    acceptor.close().unwrap();
    assert_eq!(acceptor.generation().unwrap(), None);
}
