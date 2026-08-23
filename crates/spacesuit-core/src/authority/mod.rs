//! Typed, grant-free provider facts used by capability compilation.

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::json;

use crate::configuration::{
    BackendCapabilityInput, CapabilityObservation, CapabilityPath, ConfigurationDocument,
    ConfigurationError, Digest, ErrorCode, ObservationConsistency, ObservationSupport,
    ProviderKind,
};

/// Docker daemon mode observed for an environment-private engine.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerDaemonMode {
    Rootless,
    Rootful,
}

/// The explicit host-engine decision whose exact realization was observed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostEngineAccess {
    Deny,
    Mediated,
    Raw,
}

/// One independently observable runtime-security leaf.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeControl {
    Privileged,
    NoNewPrivileges,
    LinuxCapabilities,
    Seccomp,
    UserNamespace,
    HostNamespaces,
    SysPtrace,
}

impl RuntimeControl {
    const fn capability(self) -> &'static str {
        match self {
            Self::Privileged => "capabilities.privilege.runtime.privileged",
            Self::NoNewPrivileges => "capabilities.privilege.runtime.noNewPrivileges",
            Self::LinuxCapabilities => "capabilities.privilege.runtime.linuxCapabilities",
            Self::Seccomp => "capabilities.privilege.runtime.seccomp",
            Self::UserNamespace => "capabilities.privilege.runtime.userNamespace",
            Self::HostNamespaces => "capabilities.privilege.runtime.hostNamespaces",
            Self::SysPtrace => "capabilities.privilege.runtime.debugging.sysPtrace",
        }
    }
}

/// Public GPU-selection shape. Specific device identities never enter this fact.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GpuSelectionKind {
    None,
    All,
    Specific,
    Mixed,
}

/// A host namespace that a private engine may require.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostNamespace {
    Network,
    Pid,
    Ipc,
    Uts,
    Cgroup,
}

impl HostNamespace {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Pid => "pid",
            Self::Ipc => "ipc",
            Self::Uts => "uts",
            Self::Cgroup => "cgroup",
        }
    }
}

/// Exact low-level authority a discovered private-engine mechanism requires.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case", tag = "kind", content = "value")]
pub enum PrivateEngineRequirement {
    Privileged,
    NoNewPrivilegesDisabled,
    LinuxCapability(String),
    SeccompUnconfined,
    SeccompCustom,
    HostUserNamespace,
    HostNamespace(HostNamespace),
    SysPtrace,
}

/// Exact, non-secret discovery result for an allowed private engine.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerPrivateEngineFacts {
    daemon_mode: DockerDaemonMode,
    storage_driver: String,
    snapshotter: Option<String>,
    privilege_requirements: BTreeSet<PrivateEngineRequirement>,
}

impl DockerPrivateEngineFacts {
    pub fn new(
        daemon_mode: DockerDaemonMode,
        storage_driver: impl Into<String>,
        snapshotter: Option<String>,
        privilege_requirements: impl IntoIterator<Item = PrivateEngineRequirement>,
    ) -> Result<Self, ConfigurationError> {
        let storage_driver = storage_driver.into();
        validate_provider_token(&storage_driver, "/authority/privateEngine/storageDriver")?;
        if let Some(value) = snapshotter.as_deref() {
            validate_provider_token(value, "/authority/privateEngine/snapshotter")?;
        }
        let privilege_requirements: BTreeSet<PrivateEngineRequirement> =
            privilege_requirements.into_iter().collect();
        for requirement in &privilege_requirements {
            if let PrivateEngineRequirement::LinuxCapability(name) = requirement {
                validate_linux_capability(name.as_str())?;
            }
        }
        Ok(Self {
            daemon_mode,
            storage_driver,
            snapshotter,
            privilege_requirements,
        })
    }

    fn validate_against(
        &self,
        configuration: &ConfigurationDocument,
    ) -> Result<(), ConfigurationError> {
        for requirement in &self.privilege_requirements {
            if !requirement_satisfied(configuration, requirement) {
                return Err(ConfigurationError::new(
                    ErrorCode::BackendUnsupported,
                    "capabilities.engines.private",
                    "private-engine requirements exceed effective runtime authority",
                    false,
                ));
            }
        }
        Ok(())
    }
}

/// Whether discovery found an absent/denied private engine or one exact mechanism.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "state", content = "facts")]
pub enum PrivateEngineMechanism {
    Denied,
    Available(DockerPrivateEngineFacts),
}

/// Closed mechanism vocabulary for sensitive facts. Ordinary provider-native
/// leaves use a provider-specific native variant, never a free-form label.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "kind", content = "details")]
pub enum ReferenceMechanism {
    DockerHostEngine(HostEngineAccess),
    DockerPrivateEngine(PrivateEngineMechanism),
    DockerRuntime(RuntimeControl),
    DockerGpu(GpuSelectionKind),
    DockerNative,
    KubernetesTarget,
}

impl ReferenceMechanism {
    const fn provider(&self) -> ProviderKind {
        match self {
            Self::KubernetesTarget => ProviderKind::KubernetesTargets,
            Self::DockerHostEngine(_)
            | Self::DockerPrivateEngine(_)
            | Self::DockerRuntime(_)
            | Self::DockerGpu(_)
            | Self::DockerNative => ProviderKind::Docker,
        }
    }

    const fn public_code(&self) -> &'static str {
        match self {
            Self::DockerHostEngine(_) => "docker-host-engine-v1",
            Self::DockerPrivateEngine(_) => "docker-private-engine-v1",
            Self::DockerRuntime(_) => "docker-runtime-security-v1",
            Self::DockerGpu(_) => "docker-gpu-v1",
            Self::DockerNative => "docker-native-v1",
            Self::KubernetesTarget => "kubernetes-target-v1",
        }
    }
}

/// One fact bound to the exact parameters of one canonical capability.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReferenceCapabilityFact {
    capability: CapabilityPath,
    parameter_digest: Digest,
    support: ObservationSupport,
    consistency: ObservationConsistency,
    mechanism: ReferenceMechanism,
    provider_evidence_digest: Digest,
}

impl ReferenceCapabilityFact {
    pub fn new(
        configuration: &ConfigurationDocument,
        capability: &str,
        support: ObservationSupport,
        consistency: ObservationConsistency,
        mechanism: ReferenceMechanism,
        provider_evidence_digest: Digest,
    ) -> Result<Self, ConfigurationError> {
        let capability = CapabilityPath::from_name(capability)?;
        validate_mechanism(configuration, capability, &mechanism)?;
        Ok(Self {
            capability,
            parameter_digest: capability.parameter_digest(configuration)?,
            support,
            consistency,
            mechanism,
            provider_evidence_digest,
        })
    }
}

/// Immutable fact set used by reference tests and by real providers after
/// read-only discovery. It creates observations, never grants.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReferenceProviderSnapshot {
    provider: ProviderKind,
    observed_at: String,
    valid_until: String,
    facts: Vec<ReferenceCapabilityFact>,
}

impl ReferenceProviderSnapshot {
    pub fn new(
        provider: ProviderKind,
        observed_at: impl Into<String>,
        valid_until: impl Into<String>,
        mut facts: Vec<ReferenceCapabilityFact>,
    ) -> Result<Self, ConfigurationError> {
        if facts.is_empty() {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                "/authority/facts",
                "a provider snapshot must contain at least one fact",
                true,
            ));
        }
        facts.sort_by_key(|fact| fact.capability);
        if facts
            .windows(2)
            .any(|pair| pair[0].capability == pair[1].capability)
        {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                "/authority/facts",
                "a provider snapshot may contain only one fact per capability",
                true,
            ));
        }
        if facts
            .iter()
            .any(|fact| fact.mechanism.provider() != provider)
        {
            return Err(ConfigurationError::new(
                ErrorCode::ObservationInvalid,
                "/authority/provider",
                "a capability mechanism belongs to a different provider",
                true,
            ));
        }
        Ok(Self {
            provider,
            observed_at: observed_at.into(),
            valid_until: valid_until.into(),
            facts,
        })
    }

    pub fn into_backend_input(self) -> Result<BackendCapabilityInput, ConfigurationError> {
        let observations = self
            .facts
            .into_iter()
            .map(|fact| {
                let bound_evidence = Digest::of_json(&json!({
                    "mechanism": &fact.mechanism,
                    "providerEvidenceDigest": &fact.provider_evidence_digest,
                }))?;
                let observation_id = Digest::of_json(&json!({
                    "provider": self.provider,
                    "capability": fact.capability,
                    "parameterDigest": &fact.parameter_digest,
                    "mechanism": fact.mechanism.public_code(),
                    "evidenceDigest": &bound_evidence,
                    "observedAt": &self.observed_at,
                    "validUntil": &self.valid_until,
                }))?;
                Ok(CapabilityObservation {
                    observation_id: observation_id.as_str().to_owned(),
                    capability: fact.capability.as_str().to_owned(),
                    parameter_digest: fact.parameter_digest,
                    support: fact.support,
                    consistency: fact.consistency,
                    mechanism: fact.mechanism.public_code().to_owned(),
                    observed_at: self.observed_at.clone(),
                    valid_until: self.valid_until.clone(),
                    evidence_digest: bound_evidence,
                })
            })
            .collect::<Result<Vec<_>, ConfigurationError>>()?;
        BackendCapabilityInput::new(
            self.provider,
            "1.0.0",
            self.observed_at,
            self.valid_until,
            observations,
        )
    }
}

fn validate_mechanism(
    configuration: &ConfigurationDocument,
    capability: CapabilityPath,
    mechanism: &ReferenceMechanism,
) -> Result<(), ConfigurationError> {
    let name = capability.as_str();
    let valid = match mechanism {
        ReferenceMechanism::DockerHostEngine(access) => {
            name == "capabilities.engines.host"
                && configuration
                    .resolved_value()
                    .pointer("/capabilities/engines/host/access")
                    .and_then(serde_json::Value::as_str)
                    == Some(match access {
                        HostEngineAccess::Deny => "deny",
                        HostEngineAccess::Mediated => "mediated",
                        HostEngineAccess::Raw => "raw",
                    })
        }
        ReferenceMechanism::DockerPrivateEngine(state) => {
            let access = configuration
                .resolved_value()
                .pointer("/capabilities/engines/private/access")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("deny");
            match state {
                PrivateEngineMechanism::Denied => {
                    name == "capabilities.engines.private" && access == "deny"
                }
                PrivateEngineMechanism::Available(facts) => {
                    name == "capabilities.engines.private"
                        && access == "allow"
                        && facts.validate_against(configuration).is_ok()
                }
            }
        }
        ReferenceMechanism::DockerRuntime(control) => name == control.capability(),
        ReferenceMechanism::DockerGpu(kind) => {
            name == "capabilities.devices.gpus" && *kind == configured_gpu_kind(configuration)
        }
        ReferenceMechanism::DockerNative => {
            name != "capabilities.engines.host"
                && name != "capabilities.engines.private"
                && !name.starts_with("capabilities.privilege.runtime")
                && name != "capabilities.devices.gpus"
                && name != "capabilities.kubernetesIdentity"
        }
        ReferenceMechanism::KubernetesTarget => name == "capabilities.kubernetesIdentity",
    };
    if valid {
        return Ok(());
    }

    if let ReferenceMechanism::DockerPrivateEngine(PrivateEngineMechanism::Available(facts)) =
        mechanism
        && name == "capabilities.engines.private"
    {
        facts.validate_against(configuration)?;
    }
    Err(ConfigurationError::new(
        ErrorCode::ObservationInvalid,
        capability.as_str(),
        "provider mechanism does not exactly match the canonical capability request",
        true,
    ))
}

fn configured_gpu_kind(configuration: &ConfigurationDocument) -> GpuSelectionKind {
    let Some(gpus) = configuration
        .resolved_value()
        .pointer("/capabilities/devices/gpus")
    else {
        return GpuSelectionKind::None;
    };
    if gpus.get("enabled").and_then(serde_json::Value::as_bool) != Some(true) {
        return GpuSelectionKind::None;
    }
    let mut all = false;
    let mut specific = false;
    for grant in gpus
        .get("grants")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        match grant
            .pointer("/selection/mode")
            .and_then(serde_json::Value::as_str)
        {
            Some("all") => all = true,
            Some("specific") => specific = true,
            _ => {}
        }
    }
    match (all, specific) {
        (true, true) => GpuSelectionKind::Mixed,
        (true, false) => GpuSelectionKind::All,
        (false, true) => GpuSelectionKind::Specific,
        (false, false) => GpuSelectionKind::None,
    }
}

fn requirement_satisfied(
    configuration: &ConfigurationDocument,
    requirement: &PrivateEngineRequirement,
) -> bool {
    let value = configuration.resolved_value();
    match requirement {
        PrivateEngineRequirement::Privileged => {
            value
                .pointer("/capabilities/privilege/runtime/privileged")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
        }
        PrivateEngineRequirement::NoNewPrivilegesDisabled => {
            value
                .pointer("/capabilities/privilege/runtime/noNewPrivileges")
                .and_then(serde_json::Value::as_bool)
                == Some(false)
        }
        PrivateEngineRequirement::LinuxCapability(name) => value
            .pointer("/capabilities/privilege/runtime/linuxCapabilities/add")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|values| values.iter().any(|value| value.as_str() == Some(name))),
        PrivateEngineRequirement::SeccompUnconfined => {
            value
                .pointer("/capabilities/privilege/runtime/seccomp/mode")
                .and_then(serde_json::Value::as_str)
                == Some("unconfined")
        }
        PrivateEngineRequirement::SeccompCustom => {
            value
                .pointer("/capabilities/privilege/runtime/seccomp/mode")
                .and_then(serde_json::Value::as_str)
                == Some("custom")
        }
        PrivateEngineRequirement::HostUserNamespace => {
            value
                .pointer("/capabilities/privilege/runtime/userNamespace")
                .and_then(serde_json::Value::as_str)
                == Some("host")
        }
        PrivateEngineRequirement::HostNamespace(namespace) => value
            .pointer("/capabilities/privilege/runtime/hostNamespaces")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|values| {
                values
                    .iter()
                    .any(|value| value.as_str() == Some(namespace.as_str()))
            }),
        PrivateEngineRequirement::SysPtrace => {
            value
                .pointer("/capabilities/privilege/runtime/debugging/sysPtrace")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
        }
    }
}

fn validate_provider_token(value: &str, path: &str) -> Result<(), ConfigurationError> {
    let valid = !value.is_empty()
        && value.len() <= 128
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if valid {
        Ok(())
    } else {
        Err(ConfigurationError::new(
            ErrorCode::ObservationInvalid,
            path,
            "provider mechanism identifiers must be bounded public tokens",
            true,
        ))
    }
}

fn validate_linux_capability(value: &str) -> Result<(), ConfigurationError> {
    let valid = value != "ALL"
        && value != "SYS_PTRACE"
        && value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_uppercase())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
    if valid {
        Ok(())
    } else {
        Err(ConfigurationError::new(
            ErrorCode::ObservationInvalid,
            "/authority/privateEngine/privilegeRequirements",
            "private-engine Linux capability requirements must use the canonical safe form",
            true,
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn fixture() -> ConfigurationDocument {
        ConfigurationDocument::from_path(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/configuration/valid/minimal.yaml"),
        )
        .unwrap()
    }

    fn explicit_sensitive_fixture() -> ConfigurationDocument {
        let source = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/configuration/valid/minimal.yaml"),
        )
        .unwrap()
        .replace("\r\n", "\n")
        .replace(
            "        kind: selected-backend\n",
            "        kind: selected-backend\n    private:\n      access: allow\n      durability: ephemeral\n      resources:\n        cpuMilli: 1000\n        memoryBytes: 1073741824\n        processLimit: 256\n        storageBytes: 4294967296\n  privilege:\n    enabled: true\n    mode: direct-root\n    runtime:\n      privileged: true\n      noNewPrivileges: false\n      linuxCapabilities:\n        add: [NET_ADMIN]\n        drop: [ALL]\n      seccomp:\n        mode: unconfined\n        acknowledged: true\n      userNamespace: host\n      hostNamespaces: [network]\n      debugging:\n        sysPtrace: true\n  devices:\n    enabled: true\n    items: []\n    gpus:\n      enabled: true\n      grants:\n        - id: primary-gpu\n          vendor: nvidia\n          selection:\n            mode: specific\n            deviceIds: [gpu-private-identity]\n          functions: [compute, utility]\n",
        );
        ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap()
    }

    #[test]
    fn sensitive_capabilities_require_their_exact_typed_mechanism() {
        let configuration = fixture();
        let error = ReferenceCapabilityFact::new(
            &configuration,
            "capabilities.engines.host",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerNative,
            Digest::of_text("provider-inspection"),
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::ObservationInvalid);
    }

    #[test]
    fn provider_snapshot_is_deterministic_and_uses_digest_observation_ids() {
        let configuration = fixture();
        let fact = ReferenceCapabilityFact::new(
            &configuration,
            "capabilities.engines.host",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerHostEngine(HostEngineAccess::Raw),
            Digest::of_text("provider-inspection"),
        )
        .unwrap();
        let make = || {
            ReferenceProviderSnapshot::new(
                ProviderKind::Docker,
                "2026-08-22T00:00:00Z",
                "2026-08-22T01:00:00Z",
                vec![fact.clone()],
            )
            .unwrap()
            .into_backend_input()
            .unwrap()
        };
        let first = make();
        let second = make();
        assert_eq!(first, second);
        assert!(Digest::try_from(first.observations[0].observation_id.clone()).is_ok());
    }

    #[test]
    fn private_engine_requirements_cannot_broaden_runtime_authority() {
        let configuration = fixture();
        let facts = DockerPrivateEngineFacts::new(
            DockerDaemonMode::Rootful,
            "overlay2",
            None,
            [PrivateEngineRequirement::Privileged],
        )
        .unwrap();
        let error = ReferenceCapabilityFact::new(
            &configuration,
            "capabilities.engines.private",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerPrivateEngine(PrivateEngineMechanism::Available(facts)),
            Digest::of_text("provider-inspection"),
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::BackendUnsupported);
    }

    #[test]
    fn wrong_provider_cannot_substitute_for_the_selected_capability() {
        let configuration = fixture();
        let fact = ReferenceCapabilityFact::new(
            &configuration,
            "capabilities.engines.host",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerHostEngine(HostEngineAccess::Raw),
            Digest::of_text("provider-inspection"),
        )
        .unwrap();
        let error = ReferenceProviderSnapshot::new(
            ProviderKind::KubernetesTargets,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            vec![fact],
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::ObservationInvalid);
    }

    #[test]
    fn sensitive_fact_shapes_match_exact_configuration_without_leaking_gpu_identity() {
        let configuration = explicit_sensitive_fixture();
        for control in [
            RuntimeControl::Privileged,
            RuntimeControl::NoNewPrivileges,
            RuntimeControl::LinuxCapabilities,
            RuntimeControl::Seccomp,
            RuntimeControl::UserNamespace,
            RuntimeControl::HostNamespaces,
            RuntimeControl::SysPtrace,
        ] {
            ReferenceCapabilityFact::new(
                &configuration,
                control.capability(),
                ObservationSupport::Supported,
                ObservationConsistency::Consistent,
                ReferenceMechanism::DockerRuntime(control),
                Digest::of_text("runtime-inspection"),
            )
            .unwrap();
        }

        let private = DockerPrivateEngineFacts::new(
            DockerDaemonMode::Rootful,
            "overlay2",
            Some("containerd".to_owned()),
            [
                PrivateEngineRequirement::Privileged,
                PrivateEngineRequirement::NoNewPrivilegesDisabled,
                PrivateEngineRequirement::LinuxCapability("NET_ADMIN".to_owned()),
                PrivateEngineRequirement::SeccompUnconfined,
                PrivateEngineRequirement::HostUserNamespace,
                PrivateEngineRequirement::HostNamespace(HostNamespace::Network),
                PrivateEngineRequirement::SysPtrace,
            ],
        )
        .unwrap();
        ReferenceCapabilityFact::new(
            &configuration,
            "capabilities.engines.private",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerPrivateEngine(PrivateEngineMechanism::Available(private)),
            Digest::of_text("private-engine-inspection"),
        )
        .unwrap();

        let gpu = ReferenceCapabilityFact::new(
            &configuration,
            "capabilities.devices.gpus",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerGpu(GpuSelectionKind::Specific),
            Digest::of_text("gpu-inspection"),
        )
        .unwrap();
        assert!(
            ReferenceCapabilityFact::new(
                &configuration,
                "capabilities.devices.gpus",
                ObservationSupport::Supported,
                ObservationConsistency::Consistent,
                ReferenceMechanism::DockerGpu(GpuSelectionKind::All),
                Digest::of_text("gpu-inspection"),
            )
            .is_err()
        );
        let input = ReferenceProviderSnapshot::new(
            ProviderKind::Docker,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            vec![gpu],
        )
        .unwrap()
        .into_backend_input()
        .unwrap();
        assert!(
            !serde_json::to_string(&input)
                .unwrap()
                .contains("gpu-private-identity")
        );
    }
}
