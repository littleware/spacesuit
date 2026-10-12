//! TC-CON-CONFIGURATION-POLICY-001: selected installation and ineffective engines.
use super::*;
use crate::configuration::{KubernetesBackendConfiguration, KubernetesNamespaceBinding};
use crate::host_control::Id;

fn binding() -> KubernetesProviderBinding {
    KubernetesProviderBinding {
        backend: KubernetesBackendConfiguration {
            runtime_id: Id::new("runtime").unwrap(),
            system_namespace: KubernetesNamespaceBinding {
                name: "system".into(),
                uid: "00000000-0000-0000-0000-000000000001".into(),
            },
            workload_namespace: KubernetesNamespaceBinding {
                name: "workloads".into(),
                uid: "00000000-0000-0000-0000-000000000002".into(),
            },
            deployment_digest: Digest::of_text("deployment"),
        },
        qualification_digest: Digest::of_text("qualification"),
        source_bindings_digest: Digest::of_text("sources"),
    }
}

fn public_configuration(engine: Value, strong: bool) -> ConfigurationDocument {
    ConfigurationDocument::from_yaml_bytes(
        &serde_json::to_vec(&json!({
            "schema_version": "1", "project": {"name": "project"}, "runtime": "cluster",
            "workspace": {"mode": "local-only"}, "container": {"engine": engine},
            "network": {"mode": if strong { "default-deny" } else { "default-allow" }},
        }))
        .unwrap(),
    )
    .unwrap()
}

fn input(
    configuration: &ConfigurationDocument,
    binding: &KubernetesProviderBinding,
) -> BackendCapabilityInput {
    let mut observations = super::tests::observations(configuration);
    for observation in &mut observations {
        if matches!(
            observation.capability.as_str(),
            "capabilities.engines.host" | "capabilities.engines.private"
        ) && match observation.capability.as_str() {
            "capabilities.engines.host" => configuration.host_engine_access() != "deny",
            _ => configuration.private_engine_access() != "deny",
        } {
            observation.support = ObservationSupport::Unsupported;
        }
    }
    BackendCapabilityInput::for_kubernetes(
        binding.backend.runtime_id.clone(),
        binding.backend.workload_namespace.uid.clone(),
        binding.qualification_digest.clone(),
        "2026-08-22T00:00:00Z",
        "2026-08-22T01:00:00Z",
        observations,
    )
    .unwrap()
}

fn compile(
    configuration: &ConfigurationDocument,
    binding: Option<&KubernetesProviderBinding>,
    input: &BackendCapabilityInput,
) -> Result<ResolvedPlan, ConfigurationError> {
    let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
    compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector: &selector,
            backend: input,
            provider_binding: binding,
            target_claims: &[],
            reserved_target_claims: &[],
            observed_now: "2026-08-22T00:30:00Z",
            git_context_resolutions: &[],
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )
}

#[test]
fn private_binding_preserves_public_identity_and_prepared_round_trip() {
    #[derive(Serialize, Deserialize)]
    struct Prepared(
        #[serde(
            serialize_with = "ConfigurationDocument::serialize_prepared",
            deserialize_with = "ConfigurationDocument::deserialize_prepared"
        )]
        ConfigurationDocument,
    );
    let public = public_configuration(
        json!({"host": "deny", "private": {"enabled": false}}),
        false,
    );
    let binding = binding();
    assert_eq!(
        serde_json::from_value::<KubernetesProviderBinding>(json!(binding)).unwrap(),
        binding
    );
    for (field, value) in [("kind", json!("unknown")), ("extra", json!(true))] {
        let mut invalid = json!(binding);
        invalid["backend"][field] = value;
        assert!(serde_json::from_value::<KubernetesProviderBinding>(invalid).is_err());
    }
    let bound = public.with_kubernetes_backend(&binding.backend).unwrap();
    assert_eq!(public.configuration_digest(), bound.configuration_digest());
    assert_eq!(
        public.canonical_bytes().unwrap(),
        bound.canonical_bytes().unwrap()
    );
    let bytes = serde_json::to_vec(&Prepared(bound.clone())).unwrap();
    let restored: Prepared = serde_json::from_slice(&bytes).unwrap();
    let plan = compile(&bound, Some(&binding), &input(&bound, &binding)).unwrap();
    assert!(plan.binds_configuration(&restored.0));
    assert!(!plan.binds_configuration(&public));
    assert_eq!(plan.contract_version(), "2.0.0");
    assert_eq!(plan.provider_binding(), Some(&binding));
    assert_eq!(
        plan.component_plan(ComponentKind::Backend).interface_id(),
        "IFC-BACKEND-KUBERNETES-PROVIDER-001"
    );
    let value = serde_json::to_value(&plan).unwrap();
    assert_eq!(
        serde_json::from_value::<ResolvedPlan>(value.clone()).unwrap(),
        plan
    );
    assert_eq!(value["providerBinding"]["backend"]["kind"], "kubernetes");

    let mut other = binding.clone();
    other.backend.workload_namespace.uid = "00000000-0000-0000-0000-000000000003".into();
    assert!(!plan.binds_configuration(&public.with_kubernetes_backend(&other.backend).unwrap()));
    other.backend.workload_namespace.uid = "invalid".into();
    assert!(public.with_kubernetes_backend(&other.backend).is_err());
}

#[test]
fn default_engine_requests_remain_requested_but_never_effective() {
    for durability in ["durable", "replaceable", "ephemeral"] {
        let binding = binding();
        let bound = public_configuration(
            json!({"host": "raw", "private": {"enabled": true, "durability": durability}}),
            false,
        )
        .with_kubernetes_backend(&binding.backend)
        .unwrap();
        let plan = compile(&bound, Some(&binding), &input(&bound, &binding)).unwrap();
        let value = serde_json::to_value(&plan).unwrap();
        assert_eq!(value["engineAuthority"]["host"]["requestedAccess"], "raw");
        assert_eq!(value["engineAuthority"]["host"]["effectiveAccess"], "deny");
        assert!(
            value["engineAuthority"]["host"]
                .get("requestedEndpoint")
                .is_some()
        );
        assert!(
            value["engineAuthority"]["host"]
                .get("effectiveEndpoint")
                .is_none()
        );
        assert_eq!(
            value["engineAuthority"]["private"]["requestedAccess"],
            "allow"
        );
        assert_eq!(
            value["engineAuthority"]["private"]["requestedDurability"],
            durability
        );
        assert_eq!(
            value["engineAuthority"]["private"]["effectiveAccess"],
            "deny"
        );
        assert_eq!(
            value["engineAuthority"]["private"]["effectiveDurability"],
            "not-applicable"
        );
        for name in ["capabilities.engines.host", "capabilities.engines.private"] {
            let record = plan
                .requested
                .capability_records
                .iter()
                .find(|record| record.path.as_str() == name)
                .unwrap();
            assert_eq!(record.requested.decision, AuthorityDecision::Allow);
            assert_eq!(record.effective.decision, AuthorityDecision::Deny);
            assert!(record.suppressing_ancestor_provenance.is_none());
        }
    }
}

#[test]
fn strong_engine_grants_are_refused_with_the_specific_reason() {
    for (engine, path, reason) in [
        (
            json!({"host": "raw", "private": {"enabled": false}}),
            "capabilities.engines.host",
            "host container-engine access is unavailable in Kubernetes strong mode",
        ),
        (
            json!({"host": "deny", "private": {"enabled": true}}),
            "capabilities.engines.private",
            "private container-engine access is unavailable in Kubernetes strong mode",
        ),
    ] {
        let binding = binding();
        let bound = public_configuration(engine, true)
            .with_kubernetes_backend(&binding.backend)
            .unwrap();
        let error = compile(&bound, Some(&binding), &input(&bound, &binding)).unwrap_err();
        assert_eq!(
            (error.code, error.path.as_str(), error.message.as_str()),
            (ErrorCode::BackendUnsupported, path, reason)
        );
    }
    let binding = binding();
    let bound = public_configuration(json!({"host": "deny", "private": {"enabled": false}}), true)
        .with_kubernetes_backend(&binding.backend)
        .unwrap();
    compile(&bound, Some(&binding), &input(&bound, &binding)).unwrap();
}

#[test]
fn mismatched_installation_or_unverifiable_engine_observations_cannot_compile() {
    let binding = binding();
    let bound = public_configuration(json!({"host": "raw", "private": {"enabled": false}}), false)
        .with_kubernetes_backend(&binding.backend)
        .unwrap();
    let facts = input(&bound, &binding);
    assert!(compile(&bound, None, &facts).is_err());
    for field in [
        "runtimeId",
        "workloadNamespaceUid",
        "qualificationDigest",
        "provider",
    ] {
        let mut value = serde_json::to_value(&facts).unwrap();
        value[field] = match field {
            "runtimeId" => json!("another-runtime"),
            "workloadNamespaceUid" => json!("00000000-0000-0000-0000-000000000099"),
            "qualificationDigest" => json!(Digest::of_text("another-installation")),
            _ => json!("docker"),
        };
        let changed: BackendCapabilityInput = serde_json::from_value(value).unwrap();
        assert!(
            compile(&bound, Some(&binding), &changed).is_err(),
            "{field}"
        );
    }
    let mut unknown = facts.clone();
    unknown
        .observations
        .iter_mut()
        .find(|observation| observation.capability == "capabilities.engines.host")
        .unwrap()
        .support = ObservationSupport::Unverifiable;
    unknown.observation_set_digest =
        Digest::of_json(&serde_json::to_value(&unknown.observations).unwrap()).unwrap();
    assert_eq!(
        compile(&bound, Some(&binding), &unknown).unwrap_err().code,
        ErrorCode::BackendUnsupported
    );
}

#[test]
fn physical_binding_changes_change_the_applicable_plan_and_fingerprint() {
    let binding = binding();
    let public = public_configuration(
        json!({"host": "deny", "private": {"enabled": false}}),
        false,
    );
    let bound = public.with_kubernetes_backend(&binding.backend).unwrap();
    let first = compile(&bound, Some(&binding), &input(&bound, &binding)).unwrap();
    for (field, component) in [
        ("sources", ComponentKind::Projections),
        ("qualification", ComponentKind::Backend),
        ("deployment", ComponentKind::Backend),
    ] {
        let mut changed = binding.clone();
        match field {
            "sources" => changed.source_bindings_digest = Digest::of_text("new-sources"),
            "qualification" => changed.qualification_digest = Digest::of_text("new-qualification"),
            _ => changed.backend.deployment_digest = Digest::of_text("new-deployment"),
        }
        let bound = public.with_kubernetes_backend(&changed.backend).unwrap();
        let next = compile(&bound, Some(&changed), &input(&bound, &changed)).unwrap();
        assert_eq!(first.configuration_digest(), next.configuration_digest());
        assert_ne!(first.fingerprint(), next.fingerprint());
        assert_ne!(
            first.component_plan(component).plan_digest(),
            next.component_plan(component).plan_digest()
        );
    }
}

#[test]
fn plan_variants_require_their_own_provider_component_and_binding() {
    let binding = binding();
    let public = public_configuration(
        json!({"host": "deny", "private": {"enabled": false}}),
        false,
    );
    let bound = public.with_kubernetes_backend(&binding.backend).unwrap();
    let kubernetes = compile(&bound, Some(&binding), &input(&bound, &binding)).unwrap();
    let docker_input = BackendCapabilityInput::new(
        ProviderKind::Docker,
        "1.0.0",
        "2026-08-22T00:00:00Z",
        "2026-08-22T01:00:00Z",
        super::tests::observations(&public),
    )
    .unwrap();
    let docker = compile(&public, None, &docker_input).unwrap();

    for (plan, version, matching, other) in [
        (
            &docker,
            "1.0.0",
            "IFC-BACKEND-DOCKER-PROVIDER-001",
            "IFC-BACKEND-KUBERNETES-PROVIDER-001",
        ),
        (
            &kubernetes,
            "2.0.0",
            "IFC-BACKEND-KUBERNETES-PROVIDER-001",
            "IFC-BACKEND-DOCKER-PROVIDER-001",
        ),
    ] {
        let value = serde_json::to_value(plan).unwrap();
        assert_eq!(value["contractVersion"], version);
        assert_eq!(value["componentPlans"]["backend"]["interfaceId"], matching);
        assert_eq!(
            serde_json::from_value::<ResolvedPlan>(value.clone()).unwrap(),
            *plan
        );

        let mut mixed = value.clone();
        mixed["componentPlans"]["backend"]["interfaceId"] = json!(other);
        assert!(schema::validate_resolved_plan(&mixed).is_err());
        // A correct fingerprint cannot make an invalid provider pairing valid.
        mixed.as_object_mut().unwrap().remove("fingerprint");
        mixed["fingerprint"] = json!(Digest::of_json(&mixed).unwrap());
        assert!(serde_json::from_value::<ResolvedPlan>(mixed).is_err());

        let mut invalid_version = value.clone();
        invalid_version["contractVersion"] = json!("9.9.9");
        assert!(schema::validate_resolved_plan(&invalid_version).is_err());
        let mut invalid_binding = value;
        if version == "1.0.0" {
            assert!(invalid_binding.get("providerBinding").is_none());
            invalid_binding["providerBinding"] = json!(binding);
        } else {
            invalid_binding
                .as_object_mut()
                .unwrap()
                .remove("providerBinding");
        }
        assert!(schema::validate_resolved_plan(&invalid_binding).is_err());
    }
}

#[test]
fn physical_bindings_are_covered_by_the_serialized_plan_fingerprint() {
    let binding = binding();
    let bound = public_configuration(
        json!({"host": "deny", "private": {"enabled": false}}),
        false,
    )
    .with_kubernetes_backend(&binding.backend)
    .unwrap();
    let plan = compile(&bound, Some(&binding), &input(&bound, &binding)).unwrap();
    let value = serde_json::to_value(plan).unwrap();
    for (path, replacement) in [
        (
            "/providerBinding/backend/runtimeId",
            json!("another-runtime"),
        ),
        (
            "/providerBinding/backend/workloadNamespace/uid",
            json!("00000000-0000-0000-0000-000000000099"),
        ),
        (
            "/providerBinding/backend/deploymentDigest",
            json!(Digest::of_text("changed")),
        ),
        (
            "/providerBinding/qualificationDigest",
            json!(Digest::of_text("changed")),
        ),
        (
            "/providerBinding/sourceBindingsDigest",
            json!(Digest::of_text("changed")),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        schema::validate_resolved_plan(&changed).unwrap();
        let error = ResolvedPlan::try_from(changed).unwrap_err();
        assert_eq!(error.path, "/resolvedPlan/fingerprint", "{path}");
    }
}

#[test]
fn embedded_binding_and_plan_variants_match_the_canonical_contract() {
    let canonical: Value = serde_json::from_str(include_str!(
        "../../../../../spec/system/interfaces/configuration-policy/schema.json"
    ))
    .unwrap();
    let kube: Value = serde_json::from_str(include_str!(
        "../../../../../spec/system/interfaces/backend-kubernetes/schema.json"
    ))
    .unwrap();
    let embedded: Value = serde_json::from_str(super::super::PLAN_SCHEMA).unwrap();
    for name in [
        "BackendConfiguration",
        "DockerBackendConfiguration",
        "ResolvedPlan",
        "DockerResolvedPlan",
        "KubernetesResolvedPlan",
        "ComponentPlan",
        "ComponentPlans",
    ] {
        assert_eq!(embedded["$defs"][name], canonical["$defs"][name], "{name}");
    }
    let mut backend = canonical["$defs"]["KubernetesBackendConfiguration"].clone();
    for property in ["systemNamespace", "workloadNamespace"] {
        backend["properties"][property] = json!({"$ref": "#/$defs/KubernetesNamespaceBinding"});
    }
    assert_eq!(embedded["$defs"]["KubernetesBackendConfiguration"], backend);
    assert_eq!(
        embedded["$defs"]["KubernetesNamespaceBinding"],
        kube["$defs"]["Namespace"]
    );
}
