//! One closed policy process. Only the authenticated Controller's fixed exec
//! entrypoint can reach this Pod-local control socket.
use super::*;
use crate::network::{read_engine_frame, write_engine_frame};
use spacesuit_core::network_control::{
    HostPolicyServices, KubernetesNetworkRole, KubernetesProgramDisposition, KubernetesProgramState,
};
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOCKET: &str = "/run/spacesuit/policy-services.sock";
const TIMEOUT: Duration = Duration::from_secs(3);

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "policy service identity or admission is invalid",
    )
}

struct PolicyProcess {
    configuration: PolicyConfiguration,
    nonce: Digest,
    executable: Digest,
    pod_uid: ObjectUid,
    node: String,
    activation: Option<PolicyActivation>,
    services: Option<HostPolicyServices>,
}

impl PolicyProcess {
    fn inspect(&self) -> io::Result<PolicyObservation> {
        let security = spacesuit_admission_supervisor::security_facts(Path::new("/proc/self"))?;
        if security.uid != 1000
            || security.gid != 1000
            || !security.root_is_mapped
            || !security.no_new_privileges
            || security.seccomp_mode != 2
            || security.effective_capabilities != 0
            || security.permitted_capabilities != 0
            || security.bounding_capabilities != 0
        {
            return Err(invalid());
        }
        Ok(PolicyObservation {
            configuration_digest: self.configuration.digest().map_err(|_| invalid())?,
            nonce: self.nonce.clone(),
            executable_digest: self.executable.clone(),
            network: serde_json::from_value(spacesuit_admission_supervisor::network_facts()?)
                .map_err(|_| invalid())?,
            security,
            healthy: self
                .services
                .as_ref()
                .is_some_and(HostPolicyServices::is_healthy),
            binding: self
                .activation
                .as_ref()
                .and_then(|activation| activation.baseline.binding.bindings.policy.clone()),
            peer: self
                .activation
                .as_ref()
                .and_then(|activation| activation.baseline.binding.bindings.policy_peer.clone()),
        })
    }

    fn activate(&mut self, activation: PolicyActivation) -> io::Result<()> {
        if let Some(current) = &self.activation {
            // Retrying a lost reply cannot replace a boot's immutable grants.
            if current.policy != activation.policy
                || current.nonce != activation.nonce
                || current.baseline.binding != activation.baseline.binding
                || current.baseline.program_digest != activation.baseline.program_digest
            {
                return Err(invalid());
            }
            return self
                .services
                .as_mut()
                .ok_or_else(invalid)?
                .recover()
                .map(|_| ())
                .map_err(|_| invalid());
        }
        let observed = self.inspect()?;
        let baseline = &activation.baseline;
        baseline.validate().map_err(|_| invalid())?;
        let target = &baseline.binding.target;
        let listeners = baseline
            .binding
            .bindings
            .policy
            .as_ref()
            .ok_or_else(invalid)?;
        let peer = baseline
            .binding
            .bindings
            .policy_peer
            .as_ref()
            .ok_or_else(invalid)?;
        let (namespace, interfaces) = observed
            .network
            .bind(&self.node, &target.pod_addresses)
            .map_err(|_| invalid())?;
        let observed_at: jiff::Timestamp = baseline
            .observed_at
            .as_str()
            .parse()
            .map_err(|_| invalid())?;
        let age = jiff::Timestamp::now().as_millisecond() - observed_at.as_millisecond();
        if activation.nonce != self.nonce
            || activation.policy.input != self.configuration.input
            || target.runtime_id.as_str() != self.configuration.runtime_id.as_str()
            || target.workload_namespace_uid != self.configuration.namespace_uid.as_str()
            || target.environment_id.as_str() != self.configuration.environment_id.as_str()
            || target.role != KubernetesNetworkRole::Policy
            || target.pod_uid != self.pod_uid.as_str()
            || target.node_name != self.node
            || target.admission_nonce_digest.as_ref() != Some(&self.nonce)
            || target.supervisor_identity_digest.as_ref() != Some(&self.executable)
            || target.network_namespace_identity_digest != namespace
            || target.interface_inventory_digest != interfaces
            || baseline.program_state != KubernetesProgramState::Matched
            || baseline.program_disposition != KubernetesProgramDisposition::Installed
            || baseline.program_digest.as_ref() != Some(&listeners.baseline_program_digest)
            || !(0..=i64::from(baseline.fresh_for_milliseconds)).contains(&age)
        {
            return Err(invalid());
        }
        let services = HostPolicyServices::start_kubernetes(
            &activation.policy,
            listeners,
            &peer.pod_addresses,
            &self.configuration.network.protected_addresses(),
            &self.configuration.network.protected_cidrs(),
        )
        .map_err(|_| invalid())?;
        self.activation = Some(activation);
        self.services = Some(services);
        Ok(())
    }
}

pub fn serve() -> io::Result<()> {
    let mut bytes = Vec::new();
    File::open(CONFIGURATION)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Err(invalid());
    }
    let configuration: PolicyConfiguration =
        serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    configuration.validate().map_err(|_| invalid())?;
    let mut nonce = [0u8; 32];
    getrandom::getrandom(&mut nonce).map_err(|_| invalid())?;
    let mut process = PolicyProcess {
        configuration,
        nonce: Digest::of_bytes(&nonce),
        executable: crate::network::engine::executable_digest()?,
        pod_uid: ObjectUid::new(std::env::var("SPACESUIT_POD_UID").map_err(|_| invalid())?)
            .map_err(|_| invalid())?,
        node: std::env::var("SPACESUIT_NODE_NAME").map_err(|_| invalid())?,
        activation: None,
        services: None,
    };
    if process.node.is_empty() || process.node.len() > 253 {
        return Err(invalid());
    }
    process.inspect()?;
    fs::create_dir_all("/run/spacesuit")?;
    if Path::new(SOCKET).exists() {
        if UnixStream::connect(SOCKET).is_ok() {
            return Err(invalid());
        }
        fs::remove_file(SOCKET)?;
    }
    let listener = UnixListener::bind(SOCKET)?;
    fs::set_permissions(SOCKET, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    let mut next_recovery = Instant::now();
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_read_timeout(Some(TIMEOUT))?;
                stream.set_write_timeout(Some(TIMEOUT))?;
                let outcome = (|| {
                    match read_engine_frame(&mut stream)? {
                        PolicyRequest::Inspect => (),
                        PolicyRequest::Activate(activation) => process.activate(*activation)?,
                    }
                    write_engine_frame(&mut stream, &process.inspect()?)
                })();
                // Failed/uncertain requests close without an invented receipt.
                let _ = outcome;
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20))
            }
            Err(error) => return Err(error),
        }
        if Instant::now() >= next_recovery {
            if let Some(services) = &mut process.services {
                let _ = services.recover();
            }
            next_recovery = Instant::now() + Duration::from_secs(1);
        }
    }
}

fn exchange(request: &PolicyRequest) -> io::Result<PolicyObservation> {
    exchange_at(Path::new(SOCKET), request, Instant::now() + TIMEOUT)
}

fn connect_control(socket: &Path, deadline: Option<Instant>) -> io::Result<UnixStream> {
    loop {
        match UnixStream::connect(socket) {
            Ok(stream) => return Ok(stream),
            Err(error) => {
                let remaining = deadline
                    .filter(|_| {
                        matches!(
                            error.kind(),
                            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                        )
                    })
                    .map(|deadline| deadline.saturating_duration_since(Instant::now()))
                    .unwrap_or_default();
                if remaining.is_zero() {
                    return Err(error);
                }
                thread::sleep(Duration::from_millis(20).min(remaining));
            }
        }
    }
}

fn exchange_at(
    socket: &Path,
    request: &PolicyRequest,
    deadline: Instant,
) -> io::Result<PolicyObservation> {
    // Running precedes the control socket's publication. Only inspection may
    // await that socket; once connected, no request or response is replayed.
    let mut stream = connect_control(
        socket,
        matches!(request, PolicyRequest::Inspect).then_some(deadline),
    )?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    write_engine_frame(&mut stream, request)?;
    read_engine_frame(&mut stream)
}

fn request_at(
    socket: &Path,
    input: impl Read,
    output: impl io::Write,
    deadline: Instant,
) -> io::Result<PolicyRequestOutcome> {
    let request: PolicyRequest = read_engine_frame(input)?;
    let observed = match exchange_at(socket, &request, deadline) {
        Ok(observed) => observed,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::WouldBlock
                    | io::ErrorKind::TimedOut
            ) =>
        {
            return Ok(PolicyRequestOutcome::TransportUnavailable);
        }
        Err(error) => return Err(error),
    };
    write_engine_frame(output, &observed)?;
    Ok(PolicyRequestOutcome::Complete)
}

pub fn request() -> io::Result<PolicyRequestOutcome> {
    request_at(
        Path::new(SOCKET),
        io::stdin().lock(),
        io::stdout().lock(),
        Instant::now() + TIMEOUT,
    )
}

pub fn health() -> io::Result<()> {
    if exchange(&PolicyRequest::Inspect)?.healthy {
        Ok(())
    } else {
        Err(invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, path::PathBuf};

    struct SocketPath(PathBuf);
    impl SocketPath {
        fn new() -> Self {
            let mut nonce = [0; 16];
            getrandom::getrandom(&mut nonce).unwrap();
            Self(std::env::temp_dir().join(format!(
                "spacesuit-policy-{}.sock",
                &Digest::of_bytes(&nonce).as_str()[7..31]
            )))
        }
    }
    impl Drop for SocketPath {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn accept(listener: &UnixListener) -> UnixStream {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + TIMEOUT;
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
                    return stream;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "test request did not arrive");
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("test accept failed: {error}"),
            }
        }
    }

    fn observation() -> PolicyObservation {
        let digest = Digest::of_text("socket-fixture");
        serde_json::from_value(serde_json::json!({
            "configurationDigest":digest, "nonce":digest, "executableDigest":digest,
            "network":{"namespaceDevice":1,"namespaceInode":2,"interfaces":[]},
            "security":{"uid":1000,"gid":1000,"rootIsMapped":true,"noNewPrivileges":true,
                "seccompMode":2,"effectiveCapabilities":0,"permittedCapabilities":0,"boundingCapabilities":0},
            "healthy":false,"binding":null,"peer":null
        })).unwrap()
    }

    fn inspect(
        socket: &Path,
        output: impl Write,
        deadline: Instant,
    ) -> io::Result<PolicyRequestOutcome> {
        let mut bytes = Vec::new();
        write_engine_frame(&mut bytes, &PolicyRequest::Inspect).unwrap();
        request_at(socket, bytes.as_slice(), output, deadline)
    }

    #[test]
    fn inspect_waits_for_delayed_socket_and_sends_one_request() {
        // TC-INT-BACKEND-KUBERNETES-001 / K33: Running may precede local serving.
        let socket = SocketPath::new();
        thread::scope(|scope| {
            let server = scope.spawn(|| {
                thread::sleep(Duration::from_millis(40));
                let listener = UnixListener::bind(&socket.0).unwrap();
                let mut stream = accept(&listener);
                assert_eq!(read_engine_frame::<PolicyRequest>(&mut stream).unwrap(), PolicyRequest::Inspect);
                write_engine_frame(&mut stream, &observation()).unwrap();
                let mut extra = [0; 1];
                assert_eq!(stream.read(&mut extra).unwrap(), 0);
                assert!(matches!(listener.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock));
            });
            let mut output = Vec::new();
            assert_eq!(
                inspect(&socket.0, &mut output, Instant::now() + TIMEOUT).unwrap(),
                PolicyRequestOutcome::Complete
            );
            assert_eq!(
                read_engine_frame::<PolicyObservation>(output.as_slice()).unwrap(),
                observation()
            );
            server.join().unwrap();
        });
    }

    #[test]
    fn absent_and_refused_sockets_stop_at_the_connect_deadline() {
        for refused in [false, true] {
            let socket = SocketPath::new();
            if refused {
                drop(UnixListener::bind(&socket.0).unwrap());
            }
            let deadline = Instant::now() + Duration::from_millis(40);
            let error = connect_control(&socket.0, Some(deadline)).unwrap_err();
            assert_eq!(
                error.kind(),
                if refused {
                    io::ErrorKind::ConnectionRefused
                } else {
                    io::ErrorKind::NotFound
                }
            );
            assert!(Instant::now() >= deadline);
            let mut output = Vec::new();
            assert_eq!(
                inspect(&socket.0, &mut output, deadline).unwrap(),
                PolicyRequestOutcome::TransportUnavailable
            );
            assert!(output.is_empty());
        }
    }

    #[test]
    fn permanent_errors_and_no_wait_connections_return_immediately() {
        let socket = SocketPath::new();
        let start = Instant::now();
        // Activate passes no startup deadline, even while the socket is absent.
        assert_eq!(
            connect_control(&socket.0, None).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        fs::write(&socket.0, b"").unwrap();
        let mut output = Vec::new();
        assert_eq!(
            inspect(&socket.0.join("child"), &mut output, start + TIMEOUT)
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotADirectory
        );
        assert!(output.is_empty());
        assert!(start.elapsed() < TIMEOUT / 2);
    }

    #[test]
    fn disconnected_or_malformed_response_never_replays_inspection() {
        for malformed in [false, true] {
            let socket = SocketPath::new();
            let listener = UnixListener::bind(&socket.0).unwrap();
            listener.set_nonblocking(true).unwrap();
            thread::scope(|scope| {
                let server = scope.spawn(|| {
                    let mut stream = accept(&listener);
                    assert_eq!(
                        read_engine_frame::<PolicyRequest>(&mut stream).unwrap(),
                        PolicyRequest::Inspect
                    );
                    if malformed {
                        stream.write_all(&[0; 4]).unwrap();
                    }
                });
                let mut output = Vec::new();
                let error = inspect(&socket.0, &mut output, Instant::now() + TIMEOUT).unwrap_err();
                assert!(output.is_empty());
                assert_eq!(
                    error.kind(),
                    if malformed {
                        io::ErrorKind::InvalidData
                    } else {
                        io::ErrorKind::UnexpectedEof
                    }
                );
                server.join().unwrap();
                assert!(
                    matches!(listener.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
                );
            });
        }
    }

    #[test]
    fn stalled_socket_is_unavailable_without_response_or_replay() {
        let socket = SocketPath::new();
        let listener = UnixListener::bind(&socket.0).unwrap();
        let (release, wait) = std::sync::mpsc::channel();
        thread::scope(|scope| {
            let server_listener = &listener;
            let server = scope.spawn(move || {
                let mut stream = accept(server_listener);
                assert_eq!(
                    read_engine_frame::<PolicyRequest>(&mut stream).unwrap(),
                    PolicyRequest::Inspect
                );
                wait.recv_timeout(TIMEOUT + Duration::from_secs(1)).unwrap();
            });
            let mut output = Vec::new();
            assert_eq!(
                inspect(&socket.0, &mut output, Instant::now() + TIMEOUT).unwrap(),
                PolicyRequestOutcome::TransportUnavailable
            );
            assert!(output.is_empty());
            release.send(()).unwrap();
            server.join().unwrap();
            assert!(
                matches!(listener.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
            );
        });
    }

    #[test]
    fn malformed_input_and_failed_output_are_not_socket_loss() {
        let socket = SocketPath::new();
        let mut output = Vec::new();
        assert_eq!(
            request_at(&socket.0, &[0; 4][..], &mut output, Instant::now())
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert!(output.is_empty());
        struct FailedOutput;
        impl Write for FailedOutput {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::WouldBlock.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let listener = UnixListener::bind(&socket.0).unwrap();
        thread::scope(|scope| {
            let server = scope.spawn(|| {
                let mut stream = accept(&listener);
                assert_eq!(
                    read_engine_frame::<PolicyRequest>(&mut stream).unwrap(),
                    PolicyRequest::Inspect
                );
                write_engine_frame(&mut stream, &observation()).unwrap();
            });
            assert_eq!(
                inspect(&socket.0, FailedOutput, Instant::now() + TIMEOUT)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::WouldBlock
            );
            server.join().unwrap();
        });
    }
}
