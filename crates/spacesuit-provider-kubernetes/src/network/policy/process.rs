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
    let mut stream = UnixStream::connect(SOCKET)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    write_engine_frame(&mut stream, request)?;
    read_engine_frame(&mut stream)
}

pub fn request() -> io::Result<()> {
    let request: PolicyRequest = read_engine_frame(io::stdin().lock())?;
    write_engine_frame(io::stdout().lock(), &exchange(&request)?)
}

pub fn health() -> io::Result<()> {
    if exchange(&PolicyRequest::Inspect)?.healthy {
        Ok(())
    } else {
        Err(invalid())
    }
}
