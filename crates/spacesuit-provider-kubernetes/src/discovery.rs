//! Read-only installed-runtime facts. Node preparation remains owner-only.
use crate::{
    DefaultRuntimeQualification, Deployment, KubernetesClient, KubernetesError, KubernetesReason,
    KubernetesResourceSet, KubernetesTarget, ObjectName, PodSelection, PreparedSourceBindings,
};
use k8s_openapi::api::core::v1::Pod;
use kube::{Api, api::ListParams};
use serde::Serialize;
use spacesuit_core::{
    backend::{RuntimeDiscovery, RuntimeResources, RuntimeTarget},
    configuration::{
        BackendCapabilityInput, CapabilityObservation, CapabilityPath, ConfigurationDocument,
        ConfigurationError, Digest, KubernetesProviderBinding, ObservationConsistency,
        ObservationSupport, RuntimeSeccompConfiguration, RuntimeUserNamespaceConfiguration,
    },
    host_control::{HostControlError, Id},
    operations::{
        BackendCompatibility, CompatibilityVerdict, ContractRecordReference,
        EnvironmentStateRecord, ImageCompatibility, LifecycleState, ResolvedSchemaVersions,
        TargetArchitecture,
    },
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KubernetesDiscovery {
    target: KubernetesTarget,
    architecture: TargetArchitecture,
    deployment_digest: Digest,
    runtime_version: String,
    default_runtime: DefaultRuntimeQualification,
    shared_sources: bool,
    engines: Vec<PodSelection>,
}

impl KubernetesDiscovery {
    pub fn plan_binding(
        &self,
        deployment: &Deployment,
        sources: &PreparedSourceBindings,
    ) -> Result<KubernetesProviderBinding, KubernetesError> {
        sources.validate_for(deployment)?;
        let backend = deployment.backend_configuration()?;
        if self.deployment_digest != backend.deployment_digest {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "capability discovery does not match the selected deployment",
            ));
        }
        Ok(KubernetesProviderBinding {
            backend,
            qualification_digest: self.default_runtime.qualification_digest.clone(),
            source_bindings_digest: sources.digest()?,
        })
    }
}

impl KubernetesClient {
    // This precedes placement; the selected node still requires exact admission.
    pub(crate) fn require_engine_observation(
        &self,
        deployment: &Deployment,
    ) -> Result<(), KubernetesError> {
        let discovered = self.discover_runtime(deployment)?;
        observable_engine(
            discovered
                .engines
                .iter()
                .map(|selected| self.network_engine_hello(deployment, selected).map(|_| ())),
        )
    }

    pub fn discover_runtime(
        &self,
        deployment: &Deployment,
    ) -> Result<KubernetesDiscovery, KubernetesError> {
        self.check_installation(deployment)?;
        let version = self.call(
            "read Kubernetes version",
            false,
            self.api.apiserver_version(),
        )?;
        if !version.git_version.starts_with("v1.36.") || version.git_version.len() > 128 {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "installed runtime requires the qualified Kubernetes 1.36 API",
            ));
        }
        let pods: Api<Pod> = Api::namespaced(
            self.api.clone(),
            deployment.network_engine.namespace.name.as_str(),
        );
        let selector = format!(
            "{}=network-engine,{}={}",
            crate::installation::COMPONENT_LABEL,
            crate::installation::RUNTIME_LABEL,
            &Digest::of_text(deployment.runtime_id.as_str()).as_str()[7..39]
        );
        let pods = self.call(
            "observe installed namespace engines",
            false,
            pods.list(&ListParams::default().labels(&selector)),
        )?;
        let mut engines = Vec::new();
        for pod in pods {
            // Placement on any other node still needs that node's exact engine
            // and profile at launch. A pending new node is not a capability grant.
            if pod.metadata.deletion_timestamp.is_some()
                || !pod
                    .status
                    .as_ref()
                    .and_then(|status| status.conditions.as_ref())
                    .is_some_and(|conditions| {
                        conditions.iter().any(|condition| {
                            condition.type_ == "Ready" && condition.status == "True"
                        })
                    })
            {
                continue;
            }
            if !pod.spec.as_ref().is_some_and(|spec| {
                spec.containers.len() == 1
                    && spec.containers[0].name == "network-engine"
                    && spec.containers[0].image.as_deref()
                        == Some(deployment.network_engine.image.as_str())
            }) {
                return Err(KubernetesError::new(
                    KubernetesReason::ResourceConflict,
                    "installed engine image or container differs from qualification",
                ));
            }
            engines.push(crate::transport::select(
                deployment,
                &deployment.network_engine.namespace,
                pod,
                &ObjectName::new("network-engine")?,
            )?);
        }
        engines.sort_by(|left, right| left.node_name.cmp(&right.node_name));
        if engines.is_empty()
            || engines
                .windows(2)
                .any(|pair| pair[0].node_name == pair[1].node_name)
        {
            return Err(KubernetesError::new(
                KubernetesReason::SchedulingBlocked,
                "no unambiguous ready namespace engine is available",
            ));
        }
        self.check_installation(deployment)?;
        Ok(KubernetesDiscovery {
            // Machine-local kubeconfig paths never become capability evidence.
            target: KubernetesTarget::new(deployment, None)?,
            architecture: deployment.architecture(),
            deployment_digest: deployment.backend_configuration()?.deployment_digest,
            runtime_version: version.git_version,
            default_runtime: deployment.default_runtime.clone(),
            shared_sources: deployment.storage.sources_gib.is_some(),
            engines,
        })
    }
}

fn observable_engine(
    observations: impl Iterator<Item = Result<(), KubernetesError>>,
) -> Result<(), KubernetesError> {
    let mut unavailable = KubernetesError::new(
        KubernetesReason::ApiUnavailable,
        "no installed namespace engine is observable",
    );
    for observation in observations {
        match observation {
            Ok(()) => return Ok(()),
            Err(error)
                if matches!(
                    error.reason,
                    KubernetesReason::ApiUnavailable | KubernetesReason::PermissionDenied
                ) =>
            {
                unavailable = error
            }
            Err(error) => return Err(error),
        }
    }
    Err(unavailable)
}

impl RuntimeDiscovery<KubernetesResourceSet> for KubernetesDiscovery {
    fn target(&self) -> &KubernetesTarget {
        &self.target
    }
    fn architecture(&self) -> TargetArchitecture {
        self.architecture
    }

    fn capabilities(
        &self,
        configuration: &ConfigurationDocument,
        observed_at: &str,
        expires_at: &str,
    ) -> Result<BackendCapabilityInput, ConfigurationError> {
        let evidence =
            Digest::of_json(&serde_json::to_value(self).expect("typed discovery serializes"))?;
        let runtime = configuration.runtime_security();
        let strong = configuration.network_control_enabled();
        let mut facts = vec![
            (
                "capabilities.engines.host",
                configuration.host_engine_access() == "deny",
            ),
            (
                "capabilities.engines.private",
                configuration.private_engine_access() == "deny",
            ),
            ("capabilities.devices.gpus", !configuration.gpus_requested()),
            (
                "capabilities.privilege.runtime.privileged",
                !runtime.privileged,
            ),
            (
                "capabilities.privilege.runtime.noNewPrivileges",
                !strong || runtime.no_new_privileges,
            ),
            (
                "capabilities.privilege.runtime.linuxCapabilities",
                runtime.linux_capabilities.add.iter().all(|capability| {
                    !strong
                        && crate::installation::DEFAULT_CAPABILITIES.contains(&capability.as_str())
                }) && runtime
                    .linux_capabilities
                    .drop
                    .iter()
                    .any(|capability| capability == "ALL"),
            ),
            (
                "capabilities.privilege.runtime.seccomp",
                matches!(runtime.seccomp, RuntimeSeccompConfiguration::RuntimeDefault),
            ),
            (
                "capabilities.privilege.runtime.userNamespace",
                runtime.user_namespace != RuntimeUserNamespaceConfiguration::Host,
            ),
            (
                "capabilities.privilege.runtime.hostNamespaces",
                runtime.host_namespaces.is_empty(),
            ),
            (
                "capabilities.privilege.runtime.debugging.sysPtrace",
                !runtime.debugging.sys_ptrace,
            ),
        ];
        for capability in [
            "capabilities.hostInputs.copied",
            "capabilities.hostInputs.generated",
            "capabilities.hostInputs.environment",
            "capabilities.hostInputs.contexts",
            "capabilities.credentials.secrets",
            "capabilities.network.dns",
            "capabilities.network.egress",
            "capabilities.network.ingress",
        ] {
            facts.push((capability, true));
        }
        for (capability, writable) in [
            ("capabilities.hostInputs.liveReadOnly", false),
            ("capabilities.hostInputs.liveReadWrite", true),
        ] {
            facts.push((
                capability,
                !configuration.live_inputs_requested(writable) || self.shared_sources,
            ));
        }
        let observations = facts.into_iter().map(|(capability, supported)| {
            let parameter_digest = CapabilityPath::from_name(capability)?.parameter_digest(configuration)?;
            let evidence_digest = Digest::of_json(&serde_json::json!({
                "installation": evidence, "capability": capability, "parameters": parameter_digest,
                "supported": supported,
            }))?;
            Ok(CapabilityObservation {
                observation_id: Digest::of_json(&serde_json::json!({
                    "evidence": evidence_digest, "observedAt": observed_at, "validUntil": expires_at,
                }))?.as_str().to_owned(),
                capability: capability.into(), parameter_digest,
                support: if supported { ObservationSupport::Supported } else { ObservationSupport::Unsupported },
                consistency: ObservationConsistency::Consistent,
                mechanism: "kubernetes-qualified-runtime-v1".into(),
                observed_at: observed_at.into(), valid_until: expires_at.into(), evidence_digest,
            })
        }).collect::<Result<Vec<_>, ConfigurationError>>()?;
        BackendCapabilityInput::for_kubernetes(
            self.target.runtime_id().clone(),
            self.target.workload_namespace().uid.as_str().into(),
            self.default_runtime.qualification_digest.clone(),
            observed_at,
            expires_at,
            observations,
        )
    }

    fn environment_state(
        &self,
        resources: &KubernetesResourceSet,
        plan: Digest,
        evidence: ContractRecordReference,
        updated_at: String,
    ) -> Result<EnvironmentStateRecord, HostControlError> {
        if self.target.fingerprint() != resources.target().fingerprint() {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let lifecycle = if resources.application_ready() {
            LifecycleState::Ready
        } else if resources.running() {
            LifecycleState::Starting
        } else if resources.compute_stopped() {
            LifecycleState::Stopped
        } else {
            LifecycleState::Unknown
        };
        EnvironmentStateRecord::new(
            resources.project_id().clone(),
            resources.environment_id().clone(),
            lifecycle,
            Some(plan),
            ResolvedSchemaVersions::current(),
            Some(BackendCompatibility {
                provider: "kubernetes".into(),
                runtime_name: Id::new("kubernetes")?,
                runtime_version: self.runtime_version.clone(),
                target_fingerprint: self.target.fingerprint().clone(),
                evidence: evidence.clone(),
                verdict: CompatibilityVerdict::Compatible,
            }),
            Some(ImageCompatibility {
                digest: resources.image().digest(),
                architecture: self.architecture(),
                evidence,
                verdict: CompatibilityVerdict::Compatible,
            }),
            None,
            None,
            resources.resource_observations()?,
            updated_at,
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    // TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001.
    use super::*;
    use kube::{Client, client::Body};
    use serde_json::{Value, json};
    use std::{
        convert::Infallible,
        sync::{Arc, Mutex},
    };

    #[derive(Clone, Copy)]
    pub(crate) enum Fault {
        None,
        Namespace,
        Forbidden,
        EngineImage,
        NoEngine,
        DuplicateNode,
        ExecForbidden,
    }

    pub(crate) fn client(
        deployment: &Deployment,
        fault: Fault,
    ) -> (KubernetesClient, Arc<Mutex<Vec<String>>>) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let deployment = deployment.clone();
        let runtime = deployment.runtime_id.clone();
        let service = tower::service_fn(move |request: http::Request<Body>| {
            let path = request.uri().path();
            recorded
                .lock()
                .unwrap()
                .push(format!("{} {path}", request.method()));
            let mut code = 200;
            let body = if path == "/version" {
                json!({"major":"1", "minor":"36", "gitVersion":"v1.36.2", "gitCommit":"fixture",
                    "gitTreeState":"clean", "buildDate":"2026-10-10T00:00:00Z", "goVersion":"go1.26",
                    "compiler":"gc", "platform":"linux/amd64"})
            } else if matches!(fault, Fault::ExecForbidden)
                && path.starts_with("/api/v1/namespaces/spacesuit-workloads/configmaps/")
            {
                assert_eq!(request.method(), http::Method::GET);
                code = 404;
                json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "reason":"NotFound", "code":404, "message":"policy configuration absent"})
            } else if path == "/api/v1/namespaces/spacesuit-engine/pods/engine-node/exec" {
                assert!(matches!(fault, Fault::ExecForbidden));
                code = 403;
                json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "reason":"Forbidden", "code":403, "message":"engine execution denied"})
            } else if matches!(
                path,
                "/api/v1/namespaces/spacesuit-engine/pods"
                    | "/api/v1/namespaces/spacesuit-engine/pods/engine-node"
            ) {
                let mut pod = json!({"apiVersion":"v1", "kind":"Pod", "metadata":{
                    "name":"engine-node", "namespace":deployment.network_engine.namespace.name,
                    "uid":"00000000-0000-0000-0000-000000000005",
                    "annotations": {"spacesuit.dev/runtime-id": deployment.runtime_id,
                        "spacesuit.dev/namespace-uid": deployment.network_engine.namespace.uid}
                }, "spec":{"nodeName":"node-1", "containers":[{"name":"network-engine", "image":deployment.network_engine.image}]},
                "status":{"conditions":[{"type":"Ready", "status":"True"}], "containerStatuses":[{
                    "name":"network-engine", "image":deployment.network_engine.image, "imageID":"sha256:fixture",
                    "containerID":"containerd://engine", "restartCount":0, "ready":true,
                    "state":{"running":{"startedAt":"2026-10-10T00:00:00Z"}}
                }]}});
                if matches!(fault, Fault::EngineImage) {
                    pod["spec"]["containers"][0]["image"] = json!("foreign-image");
                }
                if path.ends_with("/engine-node") {
                    pod
                } else {
                    let items = match fault {
                        Fault::NoEngine => vec![],
                        Fault::DuplicateNode => vec![pod.clone(), pod],
                        _ => vec![pod],
                    };
                    json!({"apiVersion":"v1", "kind":"PodList", "metadata":{}, "items":items})
                }
            } else {
                let namespace = [
                    &deployment.system_namespace,
                    &deployment.workload_namespace,
                    &deployment.network_engine.namespace,
                ]
                .into_iter()
                .find(|namespace| path == format!("/api/v1/namespaces/{}", namespace.name.as_str()))
                .expect("only approved reads");
                if matches!(fault, Fault::Forbidden) {
                    code = 403;
                    json!({"apiVersion":"v1", "kind":"Status", "status":"Failure", "reason":"Forbidden", "code":403, "message":"private server detail"})
                } else {
                    json!({"apiVersion":"v1", "kind":"Namespace", "metadata": {"name":namespace.name,
                        "uid": if matches!(fault, Fault::Namespace) { "00000000-0000-0000-0000-000000000099" } else { namespace.uid.as_str() }}})
                }
            };
            let response = http::Response::builder()
                .status(code)
                .body(Body::from(serde_json::to_vec(&body).unwrap()))
                .unwrap();
            async move { Ok::<_, Infallible>(response) }
        });
        let _entered = crate::client::executor().unwrap().enter();
        (
            KubernetesClient::with_test_api(runtime, Client::new(service, "unused")),
            requests,
        )
    }

    #[test]
    fn installed_architecture_comes_from_the_deployment_not_the_api_server() {
        for architecture in [TargetArchitecture::Arm64, TargetArchitecture::Amd64] {
            let mut deployment: Deployment =
                serde_json::from_value(crate::test_support::deployment()).unwrap();
            deployment.architecture = Some(architecture);
            let (client, _) = client(&deployment, Fault::None);
            let discovery = client.discover_runtime(&deployment).unwrap();
            assert_eq!(discovery.architecture(), architecture);
        }
    }

    fn configuration() -> ConfigurationDocument {
        ConfigurationDocument::from_yaml_bytes(
            br#"{
            "schema_version":"1", "project":{"name":"discovery"}, "runtime":"cluster",
            "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"raw"}}
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn engine_candidates_skip_only_unavailable_observation() {
        let mut attempts = 0;
        let observations = [
            Ok(()),
            Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "unused candidate",
            )),
        ];
        observable_engine(observations.into_iter().inspect(|_| attempts += 1)).unwrap();
        assert_eq!(attempts, 1);
        for reason in [
            KubernetesReason::ApiUnavailable,
            KubernetesReason::PermissionDenied,
        ] {
            let mut attempts = 0;
            let observations = [Err(KubernetesError::new(reason, "unavailable")), Ok(())];
            observable_engine(observations.into_iter().inspect(|_| attempts += 1)).unwrap();
            assert_eq!(attempts, 2);
            let errors = [reason, reason]
                .into_iter()
                .map(|reason| Err(KubernetesError::new(reason, "unavailable")));
            assert_eq!(observable_engine(errors).unwrap_err().reason, reason);
        }
        for reason in [
            KubernetesReason::TargetMismatch,
            KubernetesReason::ResourceConflict,
            KubernetesReason::UnsupportedCapability,
        ] {
            let mut attempts = 0;
            let observations = [
                Err(KubernetesError::new(reason, "invalid evidence")),
                Ok(()),
            ];
            let error =
                observable_engine(observations.into_iter().inspect(|_| attempts += 1)).unwrap_err();
            assert_eq!(error.reason, reason);
            assert_eq!(
                attempts, 1,
                "invalid engine evidence was masked by another candidate"
            );
        }
    }

    #[test]
    fn discovery_reads_only_its_installation_and_binds_capability_evidence() {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let (client, requests) = client(&deployment, Fault::None);
        let discovery = client.discover_runtime(&deployment).unwrap();
        let input = discovery
            .capabilities(
                &configuration(),
                "2026-10-10T00:00:00Z",
                "2026-10-10T00:05:00Z",
            )
            .unwrap();
        input.validate_at("2026-10-10T00:01:00Z").unwrap();
        assert_eq!(input.runtime_id, Some(deployment.runtime_id.clone()));
        assert_eq!(
            input.workload_namespace_uid.as_deref(),
            Some(deployment.workload_namespace.uid.as_str())
        );
        assert_eq!(
            input.qualification_digest,
            Some(deployment.default_runtime.qualification_digest.clone())
        );
        let supported = |capability| {
            input
                .observations
                .iter()
                .find(|value| value.capability == capability)
                .unwrap()
                .support
        };
        assert_eq!(
            supported("capabilities.engines.host"),
            ObservationSupport::Unsupported
        );
        assert_eq!(
            supported("capabilities.privilege.runtime.userNamespace"),
            ObservationSupport::Supported
        );
        assert_eq!(
            requests
                .lock()
                .unwrap()
                .iter()
                .filter(|request| request.contains("/namespaces/") && !request.ends_with("/pods"))
                .count(),
            6
        );
        assert!(requests.lock().unwrap().iter().all(|request| {
            [
                "GET /version",
                "GET /api/v1/namespaces/spacesuit-system",
                "GET /api/v1/namespaces/spacesuit-workloads",
                "GET /api/v1/namespaces/spacesuit-engine",
                "GET /api/v1/namespaces/spacesuit-engine/pods",
            ]
            .contains(&request.as_str())
        }));

        let mut changed = discovery.clone();
        changed.default_runtime.qualification_digest = Digest::of_text("new-installation");
        let changed = changed
            .capabilities(
                &configuration(),
                "2026-10-10T00:00:00Z",
                "2026-10-10T00:05:00Z",
            )
            .unwrap();
        assert_ne!(input.observation_set_digest, changed.observation_set_digest);
    }

    #[test]
    fn observed_installation_and_prepared_sources_compile_into_the_same_physical_plan() {
        use crate::PreparedSourceVersion;
        use spacesuit_core::configuration::{
            CompilationInputs, OperationalSelector, compile_resolved_plan,
        };
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let (client, _) = client(&deployment, Fault::None);
        let discovery = client.discover_runtime(&deployment).unwrap();
        let mut sources = PreparedSourceBindings {
            schema_version: PreparedSourceVersion::V1,
            runtime_id: deployment.runtime_id.clone(),
            workload_namespace_uid: deployment.workload_namespace.uid.clone(),
            bindings: vec![],
        };
        let binding = discovery.plan_binding(&deployment, &sources).unwrap();
        let configuration = configuration()
            .with_kubernetes_backend(&binding.backend)
            .unwrap();
        let capabilities = discovery
            .capabilities(
                &configuration,
                "2026-10-10T00:00:00Z",
                "2026-10-10T00:05:00Z",
            )
            .unwrap();
        let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
        let plan = compile_resolved_plan(
            &configuration,
            &CompilationInputs {
                selector: &selector,
                backend: &capabilities,
                provider_binding: Some(&binding),
                target_claims: &[],
                reserved_target_claims: &[],
                observed_now: "2026-10-10T00:01:00Z",
                git_context_resolutions: &[],
                owner_command_bindings: &[],
                owner_command_consents: &[],
            },
        )
        .unwrap();
        assert_eq!(plan.contract_version(), "2.0.0");
        assert_eq!(plan.provider_binding(), Some(&binding));
        assert!(plan.binds_configuration(&configuration));
        let mut changed = deployment.clone();
        changed.resources.controller.cpu_limit_milli += 1;
        assert!(discovery.plan_binding(&changed, &sources).is_err());
        sources.runtime_id = Id::new("other-runtime").unwrap();
        assert!(discovery.plan_binding(&deployment, &sources).is_err());
    }

    #[test]
    fn failed_or_ambiguous_discovery_never_produces_a_capability_snapshot() {
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        for (fault, reason) in [
            (Fault::Namespace, KubernetesReason::TargetMismatch),
            (Fault::Forbidden, KubernetesReason::PermissionDenied),
            (Fault::EngineImage, KubernetesReason::ResourceConflict),
            (Fault::NoEngine, KubernetesReason::SchedulingBlocked),
            (Fault::DuplicateNode, KubernetesReason::SchedulingBlocked),
        ] {
            let (client, _) = client(&deployment, fault);
            let error = client.discover_runtime(&deployment).unwrap_err();
            assert_eq!(error.reason, reason);
            assert!(!error.may_have_mutated);
            assert!(!error.to_string().contains("private server detail"));
        }
    }

    #[test]
    fn live_inputs_need_shared_storage_only_when_selected() {
        let mut deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        deployment.storage.sources_gib = None;
        let (client, _) = client(&deployment, Fault::None);
        let discovery = client.discover_runtime(&deployment).unwrap();
        let mut value: Value =
            serde_json::from_slice(&configuration().canonical_bytes().unwrap()).unwrap();
        value["mounts"] = json!({"read_write":[{"source":"./src", "target":"/workspace/src"}]});
        for (enabled, expected) in [
            (true, ObservationSupport::Unsupported),
            (false, ObservationSupport::Supported),
        ] {
            if !enabled {
                value.as_object_mut().unwrap().remove("mounts");
            }
            let configuration =
                ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
                    .unwrap();
            let input = discovery
                .capabilities(
                    &configuration,
                    "2026-10-10T00:00:00Z",
                    "2026-10-10T00:05:00Z",
                )
                .unwrap();
            assert_eq!(
                input
                    .observations
                    .iter()
                    .find(|fact| fact.capability == "capabilities.hostInputs.liveReadWrite")
                    .unwrap()
                    .support,
                expected
            );
        }
    }
}
