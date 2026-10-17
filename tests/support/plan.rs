// Typed plans for physical-boundary and Controller tests. This synthetic
// supported snapshot arranges a compilable plan; it is not an expected result
// or evidence that a physical provider actually supports these capabilities.
pub fn compile(
    configuration: &spacesuit_core::configuration::ConfigurationDocument,
) -> spacesuit_core::configuration::ResolvedPlan {
    compile_with_evidence(configuration, "fixture")
}

pub fn compile_with_evidence(
    configuration: &spacesuit_core::configuration::ConfigurationDocument,
    evidence: &str,
) -> spacesuit_core::configuration::ResolvedPlan {
    compile_with_binding(configuration, evidence, None)
}

pub fn compile_with_binding(
    configuration: &spacesuit_core::configuration::ConfigurationDocument,
    evidence: &str,
    binding: Option<&spacesuit_core::configuration::KubernetesProviderBinding>,
) -> spacesuit_core::configuration::ResolvedPlan {
    compile_with_binding_and_claims(configuration, evidence, binding, &[])
}

pub fn compile_with_binding_and_claims(
    configuration: &spacesuit_core::configuration::ConfigurationDocument,
    evidence: &str,
    binding: Option<&spacesuit_core::configuration::KubernetesProviderBinding>,
    target_claims: &[spacesuit_core::configuration::TargetClaim],
) -> spacesuit_core::configuration::ResolvedPlan {
    use spacesuit_core::configuration::{
        BackendCapabilityInput, CapabilityObservation, CapabilityPath, CompilationInputs, Digest,
        ObservationConsistency, ObservationSupport, OperationalSelector, ProviderKind,
        compile_resolved_plan,
    };
    let observed = "2026-10-01T00:00:00Z";
    let valid_until = "2026-10-01T01:00:00Z";
    let observations = [
        "capabilities.engines.host",
        "capabilities.engines.private",
        "capabilities.devices.gpus",
        "capabilities.hostInputs.copied",
        "capabilities.hostInputs.generated",
        "capabilities.hostInputs.liveReadOnly",
        "capabilities.hostInputs.liveReadWrite",
        "capabilities.hostInputs.environment",
        "capabilities.hostInputs.contexts",
        "capabilities.credentials.secrets",
        "capabilities.network.dns",
        "capabilities.network.egress",
        "capabilities.network.ingress",
        "capabilities.privilege.runtime.privileged",
        "capabilities.privilege.runtime.noNewPrivileges",
        "capabilities.privilege.runtime.linuxCapabilities",
        "capabilities.privilege.runtime.seccomp",
        "capabilities.privilege.runtime.userNamespace",
        "capabilities.privilege.runtime.hostNamespaces",
        "capabilities.privilege.runtime.debugging.sysPtrace",
        "capabilities.radio",
    ]
    .into_iter()
    .map(|name| CapabilityObservation {
        observation_id: format!("test-{}", name.replace('.', "-")),
        capability: name.to_owned(),
        parameter_digest: CapabilityPath::from_name(name)
            .unwrap()
            .parameter_digest(configuration)
            .unwrap(),
        support: ObservationSupport::Supported,
        consistency: ObservationConsistency::Consistent,
        mechanism: "test-fixture".to_owned(),
        observed_at: observed.to_owned(),
        valid_until: valid_until.to_owned(),
        evidence_digest: Digest::of_text(&format!("{evidence}:{name}")),
    })
    .collect();
    let backend = match binding {
        Some(binding) => BackendCapabilityInput::for_kubernetes(
            binding.backend.runtime_id.clone(),
            binding.backend.workload_namespace.uid.clone(),
            binding.qualification_digest.clone(),
            observed,
            valid_until,
            observations,
        ),
        None => BackendCapabilityInput::new(
            ProviderKind::Docker,
            "1.0.0",
            observed,
            valid_until,
            observations,
        ),
    }
    .unwrap();
    let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
    compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            provider_binding: binding,
            target_claims,
            reserved_target_claims: &[],
            observed_now: observed,
            git_context_resolutions: &[],
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )
    .unwrap()
}
