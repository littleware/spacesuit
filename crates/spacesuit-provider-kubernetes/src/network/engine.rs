//! Node-local namespace effects. The Controller retains lifecycle/admission
//! authority; this engine owns only bounded volatile observations and held FDs.
mod node_files;
pub use node_files::{install_profile, remove_node_files};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use spacesuit_core::{
    configuration::Digest,
    host_control::Id,
    network_control::{
        KernelNetworkProgram, KubernetesEngineBinding, KubernetesNetworkBinding,
        KubernetesNetworkObservation, KubernetesPolicyServices, KubernetesProgramDisposition,
        KubernetesProgramState, Timestamp,
    },
};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use super::{contract::mismatch, namespace::Namespace, *};
use crate::{KubernetesError, KubernetesReason, ObjectUid};

const SOCKET: &str = "/run/spacesuit/network-engine.sock";
const PROFILE: &str = "/etc/spacesuit/node-profile.json";
const MAX_QUEUED_REQUESTS: usize = 8;
const IO_TIMEOUT: Duration = Duration::from_secs(30);
const OBSERVATION_PERIOD: Duration = Duration::from_secs(1);

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum LocalConnection {
    Health,
    Connect {
        #[serde(rename = "containerId")]
        container_id: String,
    },
}

struct Identity {
    runtime: Id,
    workload_namespace: ObjectUid,
    engine_namespace: ObjectUid,
    pod: ObjectUid,
    node: String,
    incarnation: Digest,
    executable: Digest,
    profile: Digest,
    maximum_targets: usize,
    network: crate::ClusterNetwork,
    container: Mutex<Option<String>>,
}

impl Identity {
    fn load() -> io::Result<Self> {
        fn variable(key: &str) -> io::Result<String> {
            std::env::var(key).map_err(|_| invalid("engine installation identity is incomplete"))
        }
        let mut nonce = [0; 32];
        getrandom::getrandom(&mut nonce)
            .map_err(|_| invalid("engine incarnation is unavailable"))?;
        let maximum_targets = variable("SPACESUIT_MAX_NETWORK_TARGETS")?
            .parse::<usize>()
            .ok()
            .filter(|count| (1..=2048).contains(count))
            .ok_or_else(|| invalid("engine target bound is invalid"))?;
        let network = variable("SPACESUIT_CLUSTER_NETWORK")?;
        if network.len() > 64 * 1024 {
            return Err(invalid("cluster network inventory exceeds its bound"));
        }
        let network: crate::ClusterNetwork = serde_json::from_str(&network)
            .map_err(|_| invalid("cluster network inventory is invalid"))?;
        network
            .validate()
            .map_err(|_| invalid("cluster network inventory is incomplete"))?;
        let identity = Self {
            runtime: Id::new(variable("SPACESUIT_RUNTIME_ID")?)
                .map_err(|_| invalid("engine RuntimeId is invalid"))?,
            workload_namespace: ObjectUid::new(variable("SPACESUIT_WORKLOAD_NAMESPACE_UID")?)
                .map_err(|_| invalid("workload namespace UID is invalid"))?,
            engine_namespace: ObjectUid::new(variable("SPACESUIT_ENGINE_NAMESPACE_UID")?)
                .map_err(|_| invalid("engine namespace UID is invalid"))?,
            pod: ObjectUid::new(variable("SPACESUIT_POD_UID")?)
                .map_err(|_| invalid("engine Pod UID is invalid"))?,
            node: variable("SPACESUIT_NODE_NAME")?,
            incarnation: Digest::of_bytes(&nonce),
            executable: executable_digest()?,
            profile: Digest::try_from(variable("SPACESUIT_PROFILE_DIGEST")?)
                .map_err(|_| invalid("engine profile digest is invalid"))?,
            maximum_targets,
            network,
            container: Mutex::new(None),
        };
        if identity.node.is_empty() || identity.node.len() > 253 {
            return Err(invalid("engine node identity is invalid"));
        }
        identity.health()?;
        Ok(identity)
    }

    fn health(&self) -> io::Result<()> {
        verify_authority()?;
        let profile: Value = serde_json::from_slice(&read_bounded(PROFILE, 1024 * 1024)?)
            .map_err(|_| invalid("installed node profile is invalid"))?;
        if Digest::of_json(&profile).map_err(|_| invalid("installed profile cannot be read"))?
            != self.profile
        {
            return Err(invalid(
                "installed node profile differs from its required digest",
            ));
        }
        Ok(())
    }

    fn binding(&self, container: String) -> io::Result<KubernetesEngineBinding> {
        let binding = KubernetesEngineBinding {
            namespace_uid: self.engine_namespace.as_str().into(),
            pod_uid: self.pod.as_str().into(),
            container_id: container.clone(),
            incarnation_digest: self.incarnation.clone(),
            node_name: self.node.clone(),
        };
        binding
            .validate()
            .map_err(|_| invalid("engine container binding is invalid"))?;
        let mut observed = self
            .container
            .lock()
            .map_err(|_| invalid("engine state is unavailable"))?;
        if observed.as_ref().is_some_and(|known| known != &container) {
            return Err(invalid("engine container identity changed"));
        }
        *observed = Some(container);
        Ok(binding)
    }
}

struct Entry {
    namespace: Namespace,
    binding: KubernetesNetworkBinding,
    plan_fingerprint: Digest,
    expected_program: Digest,
    drifted: bool,
    removed: bool,
}

impl Entry {
    fn inspect(&mut self) -> NetworkEngineResult {
        let target = self.binding.target.clone();
        let outcome = self.namespace.within(|| {
            let interfaces = self.namespace.check_interfaces(&target);
            // An observation failure preserves installed protection. A positive
            // interface mismatch is drift and requires the same cutoff as rules.
            if let Err(error) = interfaces {
                if error.reason == KubernetesReason::TargetMismatch {
                    self.drifted = true;
                } else {
                    return Err(error);
                }
            }
            let observed = self.namespace.observe()?;
            if observed.program.as_ref() != Some(&self.expected_program) {
                self.drifted = true;
            }
            if self.drifted {
                let drop_all = KernelNetworkProgram::drop_all()
                    .map_err(|_| mismatch("drop-all compilation failed"))?;
                let digest = if observed.program.as_ref() == Some(drop_all.digest()) {
                    drop_all.digest().clone()
                } else {
                    self.namespace.install(&drop_all)?
                };
                Ok((
                    digest,
                    KubernetesProgramState::Mismatched,
                    KubernetesProgramDisposition::DropAll,
                    NetworkEngineState::DropAllPendingQuiescence,
                ))
            } else {
                Ok((
                    self.expected_program.clone(),
                    KubernetesProgramState::Matched,
                    KubernetesProgramDisposition::Installed,
                    NetworkEngineState::Installed,
                ))
            }
        });
        let (program_digest, program_state, program_disposition, state) = match outcome {
            Ok((digest, state, disposition, result)) => (Some(digest), state, disposition, result),
            Err(_) => (
                None,
                if self.drifted {
                    KubernetesProgramState::Mismatched
                } else {
                    KubernetesProgramState::Unverifiable
                },
                KubernetesProgramDisposition::Unknown,
                NetworkEngineState::Unverifiable,
            ),
        };
        NetworkEngineResult {
            target,
            state,
            observation: Some(KubernetesNetworkObservation {
                binding: self.binding.clone(),
                program_digest,
                program_state,
                program_disposition,
                // The Controller joins this rule observation with the policy
                // process observation; the node engine never invents liveness.
                policy_services: if self.binding.target.role
                    == spacesuit_core::network_control::KubernetesNetworkRole::Environment
                    && self.binding.bindings.policy.is_some()
                {
                    KubernetesPolicyServices::Unverifiable
                } else {
                    KubernetesPolicyServices::NotRequired
                },
                listener_binding_digest: (self.binding.target.role
                    == spacesuit_core::network_control::KubernetesNetworkRole::Environment)
                    .then(|| {
                        self.binding
                            .bindings
                            .policy
                            .as_ref()
                            .and_then(|binding| binding.canonical_digest().ok())
                    })
                    .flatten(),
                observed_at: now(),
                fresh_for_milliseconds: 1000,
            }),
        }
    }
}

type Entries = Arc<Mutex<BTreeMap<String, Arc<Mutex<Entry>>>>>;

pub fn serve() -> io::Result<()> {
    let identity = Arc::new(Identity::load()?);
    fs::create_dir_all(Path::new(SOCKET).parent().expect("fixed socket parent"))?;
    // This socket is Pod-local scratch; after a container restart no old engine
    // is alive. Never replace an active endpoint.
    if Path::new(SOCKET).exists() {
        if UnixStream::connect(SOCKET).is_ok() {
            return Err(invalid("network engine is already running"));
        }
        fs::remove_file(SOCKET)?;
    }
    let listener = UnixListener::bind(SOCKET)?;
    fs::set_permissions(SOCKET, fs::Permissions::from_mode(0o600))?;
    let entries: Entries = Arc::default();
    let (queue, pending) = mpsc::sync_channel::<UnixStream>(MAX_QUEUED_REQUESTS);
    let request_identity = identity.clone();
    let request_entries = entries.clone();
    thread::Builder::new()
        .name("namespace-requests".into())
        .spawn(move || {
            while let Ok(stream) = pending.recv() {
                // A malformed/closed request gets no invented successful reply.
                let _ = handle_connection(stream, &request_identity, &request_entries);
            }
            std::process::abort();
        })?;
    thread::Builder::new()
        .name("namespace-inspection".into())
        .spawn(move || {
            loop {
                let started = Instant::now();
                let targets = match entries.lock() {
                    Ok(entries) => entries.values().cloned().collect::<Vec<_>>(),
                    Err(_) => std::process::abort(),
                };
                for target in targets {
                    let mut target = match target.lock() {
                        Ok(target) => target,
                        Err(_) => std::process::abort(),
                    };
                    if !target.removed {
                        let _ = target.inspect();
                    }
                }
                // One request worker plus one inspection worker means at most two
                // active namespace jobs. Incoming work cannot starve inspection.
                thread::sleep(OBSERVATION_PERIOD.saturating_sub(started.elapsed()));
            }
        })?;
    for stream in listener.incoming() {
        queue_connection(&queue, stream?)?;
    }
    Err(invalid("engine listener closed"))
}

fn queue_connection(queue: &mpsc::SyncSender<UnixStream>, stream: UnixStream) -> io::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    // A full queue closes the extra channel. Its caller observes uncertainty;
    // no namespace was selected and no operation was partially executed.
    let _ = queue.try_send(stream);
    Ok(())
}

fn handle_connection(
    mut stream: UnixStream,
    identity: &Identity,
    entries: &Entries,
) -> io::Result<()> {
    let mode: LocalConnection = read_engine_frame(&mut stream)?;
    let container = match mode {
        LocalConnection::Health => {
            let healthy = identity.health().is_ok();
            return write_engine_frame(&mut stream, &healthy);
        }
        LocalConnection::Connect { container_id } => container_id,
    };
    let engine = identity.binding(container)?;
    write_engine_frame(
        &mut stream,
        &NetworkEngineHello {
            schema_version: EngineVersion::V1,
            kind: HelloKind::Hello,
            engine: engine.clone(),
            executable_digest: identity.executable.clone(),
        },
    )?;
    let request: NetworkEngineRequest = read_engine_frame(&mut stream)?;
    request
        .validate(&identity.runtime, &identity.workload_namespace, &engine)
        .map_err(|_| invalid("engine request identity is invalid"))?;
    let target = request
        .target()
        .map_err(|_| invalid("engine target is invalid"))?
        .clone();
    let result = execute(&request, identity, entries).unwrap_or_else(|error| NetworkEngineResult {
        target,
        state: if error.may_have_mutated {
            NetworkEngineState::Unverifiable
        } else {
            NetworkEngineState::Failed
        },
        observation: None,
    });
    write_engine_frame(
        &mut stream,
        &NetworkEngineResponse {
            schema_version: EngineVersion::V1,
            kind: ResponseKind::Response,
            request_id: request.request_id,
            runtime_id: request.runtime_id,
            workload_namespace_uid: request.workload_namespace_uid,
            engine,
            operation: request.operation,
            result,
            observed_at: now(),
        },
    )
}

fn execute(
    request: &NetworkEngineRequest,
    identity: &Identity,
    entries: &Entries,
) -> Result<NetworkEngineResult, KubernetesError> {
    let target = request.target()?;
    let key = target.pod_uid.clone();
    let current = entries
        .lock()
        .map_err(|_| mismatch("engine observations are unavailable"))?
        .get(&key)
        .cloned();
    match request.operation {
        NetworkEngineOperation::Apply => {
            let desired = request.desired.as_ref().expect("validated apply request");
            let program = desired.compile(&request.engine, &identity.network)?;
            if let Some(current) = current {
                let mut current = current
                    .lock()
                    .map_err(|_| mismatch("target observation is unavailable"))?;
                if current.binding.target != *target
                    || !current.binding.bindings.same_authority(&desired.bindings)
                    || current.plan_fingerprint != desired.plan_fingerprint
                {
                    return Err(mismatch("running target grants are immutable"));
                }
                let observation = current.inspect();
                if observation.state != NetworkEngineState::Installed {
                    return Ok(observation);
                }
                if current.expected_program != desired.expected_program_digest {
                    current
                        .namespace
                        .within(|| current.namespace.install(&program))?;
                    current.expected_program = desired.expected_program_digest.clone();
                }
                current.binding.bindings = desired.bindings.clone();
                return Ok(current.inspect());
            }
            if entries
                .lock()
                .map_err(|_| mismatch("engine observations are unavailable"))?
                .len()
                >= identity.maximum_targets
            {
                return Err(mismatch("engine target observation bound is full"));
            }
            let namespace =
                Namespace::find(target)?.ok_or_else(|| mismatch("bound namespace is absent"))?;
            let mut drifted = false;
            namespace.within(|| {
                if let Err(error) = namespace.check_interfaces(target) {
                    if error.reason == KubernetesReason::TargetMismatch {
                        drifted = true;
                    } else {
                        return Err(error);
                    }
                }
                let observed = namespace.observe()?;
                drifted |=
                    observed.owned_table && observed.program.as_ref() != Some(program.digest());
                if drifted {
                    // After an engine restart, retain matching kernel state but
                    // never silently repair a positively changed existing table.
                    drifted = true;
                    let drop_all = KernelNetworkProgram::drop_all()
                        .map_err(|_| mismatch("drop-all compilation failed"))?;
                    namespace.install(&drop_all)?;
                } else if !observed.owned_table {
                    namespace.install(&program)?;
                }
                Ok(())
            })?;
            let mut entry = Entry {
                namespace,
                binding: KubernetesNetworkBinding {
                    target: target.clone(),
                    engine: request.engine.clone(),
                    bindings: desired.bindings.clone(),
                },
                plan_fingerprint: desired.plan_fingerprint.clone(),
                expected_program: desired.expected_program_digest.clone(),
                drifted,
                removed: false,
            };
            let result = entry.inspect();
            entries
                .lock()
                .map_err(|_| mismatch("engine observations are unavailable"))?
                .insert(key, Arc::new(Mutex::new(entry)));
            Ok(result)
        }
        NetworkEngineOperation::Inspect => {
            let Some(current) = current else {
                return Ok(NetworkEngineResult {
                    target: target.clone(),
                    state: NetworkEngineState::Unverifiable,
                    observation: None,
                });
            };
            let mut current = current
                .lock()
                .map_err(|_| mismatch("target observation is unavailable"))?;
            if current.binding.target != *target {
                return Err(mismatch("inspection target identity changed"));
            }
            Ok(current.inspect())
        }
        NetworkEngineOperation::Remove => {
            // The request's closed quiescence proof was checked before dispatch.
            // Only the Controller, through its authenticated API-exec authority,
            // can supply it; the engine has no lifecycle or API credential.
            let removed = if let Some(current) = current {
                let mut current = current
                    .lock()
                    .map_err(|_| mismatch("target observation is unavailable"))?;
                if current.binding.target != *target {
                    return Err(mismatch("removal target identity changed"));
                }
                let removed = current.namespace.within(|| current.namespace.remove())?;
                current.removed = true;
                removed
            } else if let Some(namespace) = Namespace::find(target)? {
                namespace.within(|| {
                    namespace.check_interfaces(target)?;
                    namespace.remove()
                })?
            } else {
                false
            };
            entries
                .lock()
                .map_err(|_| mismatch("engine observations are unavailable"))?
                .remove(&key);
            Ok(NetworkEngineResult {
                target: target.clone(),
                state: if removed {
                    NetworkEngineState::Removed
                } else {
                    NetworkEngineState::Absent
                },
                observation: None,
            })
        }
    }
}

/// Called only through API exec into the selected engine container. The API
/// client fences that container before/after opening this channel and checks the
/// returned identity. No container ID is inferred from a private runtime socket.
pub fn connect(container_id: String) -> io::Result<()> {
    let mut stream = socket()?;
    write_engine_frame(&mut stream, &LocalConnection::Connect { container_id })?;
    let hello: NetworkEngineHello = read_engine_frame(&mut stream)?;
    write_engine_frame(io::stdout().lock(), &hello)?;
    let request: NetworkEngineRequest = read_engine_frame(io::stdin().lock())?;
    write_engine_frame(&mut stream, &request)?;
    let response: NetworkEngineResponse = read_engine_frame(&mut stream)?;
    write_engine_frame(io::stdout().lock(), &response)
}

pub fn health() -> io::Result<()> {
    let mut stream = socket()?;
    write_engine_frame(&mut stream, &LocalConnection::Health)?;
    if read_engine_frame::<bool>(&mut stream)? {
        Ok(())
    } else {
        Err(invalid("network engine is not ready"))
    }
}

fn socket() -> io::Result<UnixStream> {
    let stream = UnixStream::connect(SOCKET)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    Ok(stream)
}

pub(crate) fn executable_digest() -> io::Result<Digest> {
    let mut source = File::open("/proc/self/exe")?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let length = source.read(&mut buffer)?;
        if length == 0 {
            break;
        }
        digest.update(&buffer[..length]);
    }
    let mut encoded = String::from("sha256:");
    for byte in digest.finalize() {
        use std::fmt::Write as _;
        write!(&mut encoded, "{byte:02x}").expect("formatting a fixed digest");
    }
    Digest::try_from(encoded).map_err(|_| invalid("engine executable digest is invalid"))
}

fn read_bounded(path: &str, maximum: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > maximum {
        return Err(invalid("engine input exceeds its bound"));
    }
    Ok(bytes)
}

fn verify_authority() -> io::Result<()> {
    let status = String::from_utf8(read_bounded("/proc/self/status", 65536)?)
        .map_err(|_| invalid("engine process authority is unavailable"))?;
    let field = |name| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .map(str::trim)
    };
    let capabilities = (1_u64 << 12) | (1_u64 << 21); // CAP_NET_ADMIN and CAP_SYS_ADMIN.
    for name in ["CapEff:", "CapPrm:", "CapBnd:"] {
        if field(name).and_then(|value| u64::from_str_radix(value, 16).ok()) != Some(capabilities) {
            return Err(invalid(
                "engine process capabilities differ from the fixed contract",
            ));
        }
    }
    if field("Uid:").is_none_or(|value| value.split_whitespace().any(|id| id != "1000"))
        || field("Gid:").is_none_or(|value| value.split_whitespace().any(|id| id != "1000"))
        || field("NoNewPrivs:") != Some("1")
    {
        return Err(invalid(
            "engine process identity or privilege floor is invalid",
        ));
    }
    Ok(())
}

fn now() -> Timestamp {
    Timestamp::new(jiff::Timestamp::now().to_string()).expect("system timestamp")
}
fn invalid(detail: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn saturated_request_queue_closes_only_excess_channels_and_recovers() {
        // TC-SEC-BACKEND-KUBERNETES-001 / K35: exercise the serving admission
        // path with its worker held, including actual peer EOF and recovery.
        let (queue, pending) = mpsc::sync_channel(MAX_QUEUED_REQUESTS);
        let mut peers = Vec::new();
        for index in 0..MAX_QUEUED_REQUESTS {
            let (mut peer, stream) = UnixStream::pair().unwrap();
            peer.write_all(&[index as u8]).unwrap();
            queue_connection(&queue, stream).unwrap();
            peers.push(peer);
        }
        let (mut rejected, stream) = UnixStream::pair().unwrap();
        rejected
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        queue_connection(&queue, stream).unwrap();
        assert_eq!(rejected.read(&mut [0]).unwrap(), 0);
        let mut first = pending.try_recv().unwrap();
        assert_eq!(first.read_timeout().unwrap(), Some(IO_TIMEOUT));
        assert_eq!(first.write_timeout().unwrap(), Some(IO_TIMEOUT));
        let mut byte = [u8::MAX];
        first.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [0]);
        let (mut recovered, stream) = UnixStream::pair().unwrap();
        recovered.write_all(&[MAX_QUEUED_REQUESTS as u8]).unwrap();
        queue_connection(&queue, stream).unwrap();
        let mut received = Vec::new();
        for mut stream in pending.try_iter() {
            stream.read_exact(&mut byte).unwrap();
            received.push(byte[0]);
        }
        assert_eq!(
            received,
            (1..=MAX_QUEUED_REQUESTS as u8).collect::<Vec<_>>()
        );
    }
}
