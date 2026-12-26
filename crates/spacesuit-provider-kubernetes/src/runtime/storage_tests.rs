//! TC-CON-BACKEND-KUBERNETES-001 / K07, K18: independent retained claims.
use super::*;
use spacesuit_core::{
    backend::{ContainerImage, DevContainerAttachIdentity, RuntimeProvider},
    configuration::{ConfigurationDocument, KubernetesProviderBinding, ResolvedPlan},
    operations::{DestructiveOperation, DurabilityScope},
    projections::PreparedProjectionSet,
};
use std::{
    convert::Infallible,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

#[allow(dead_code)]
mod plan_fixture {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/plan.rs"
    ));
}

fn provider(claim: Option<PersistentVolumeClaim>) -> (KubernetesRuntimeProvider, Arc<AtomicUsize>) {
    provider_objects(
        claim
            .into_iter()
            .map(|claim| serde_json::to_value(claim).unwrap())
            .collect(),
    )
}

fn collection_path(object: &Value) -> String {
    let (prefix, resource) = match object["kind"].as_str().unwrap() {
        "StatefulSet" => ("/apis/apps/v1", "statefulsets"),
        "PersistentVolumeClaim" => ("/api/v1", "persistentvolumeclaims"),
        "Service" => ("/api/v1", "services"),
        "ConfigMap" => ("/api/v1", "configmaps"),
        _ => panic!("unsupported fixture object"),
    };
    format!(
        "{prefix}/namespaces/{}/{resource}",
        object["metadata"]["namespace"].as_str().unwrap()
    )
}

fn provider_objects(objects: Vec<Value>) -> (KubernetesRuntimeProvider, Arc<AtomicUsize>) {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let namespaces = [
        deployment.system_namespace.clone(),
        deployment.workload_namespace.clone(),
        deployment.network_engine.namespace.clone(),
    ];
    let writes = Arc::new(AtomicUsize::new(0));
    let observed_writes = writes.clone();
    let objects = Arc::new(Mutex::new(objects));
    let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
        let namespaces = namespaces.clone();
        let objects = objects.clone();
        let observed_writes = observed_writes.clone();
        async move {
            if request.method() != http::Method::GET {
                observed_writes.fetch_add(1, Ordering::Relaxed);
            }
            let (request, body) = request.into_parts();
            let input = body.collect_bytes().await.unwrap();
            let mut objects = objects.lock().unwrap();
            let namespace = namespaces.iter().find(|namespace| {
                request.uri.path() == format!("/api/v1/namespaces/{}", namespace.name.as_str())
            });
            let (code, body) = if let Some(namespace) = namespace {
                (
                    200,
                    json!({"apiVersion":"v1","kind":"Namespace","metadata":{"name":namespace.name,"uid":namespace.uid}}),
                )
            } else if request
                .uri
                .query()
                .is_some_and(|query| query.contains("watch=true"))
            {
                assert_eq!(request.method, http::Method::GET);
                let index = objects
                    .iter()
                    .position(|object| {
                        !object["metadata"]["deletionTimestamp"].is_null()
                            && request.uri.path() == collection_path(object)
                            && request.uri.query().unwrap().contains(&format!(
                                "metadata.name%3D{}",
                                object["metadata"]["name"].as_str().unwrap()
                            ))
                    })
                    .expect("watch targets the exact pending object");
                let removed = objects.remove(index);
                assert!(request.uri.query().unwrap().contains("resourceVersion=2"));
                (200, json!({"type":"DELETED","object":removed}))
            } else if let Some(index) = objects.iter().position(|object| {
                request.uri.path()
                    == format!(
                        "{}/{}",
                        collection_path(object),
                        object["metadata"]["name"].as_str().unwrap()
                    )
            }) {
                let object = objects[index].clone();
                if request.method == http::Method::DELETE {
                    let deletion: Value = serde_json::from_slice(&input).unwrap();
                    assert_eq!(deletion["preconditions"]["uid"], object["metadata"]["uid"]);
                    assert_eq!(
                        deletion["preconditions"]["resourceVersion"],
                        object["metadata"]["resourceVersion"]
                    );
                    // API acceptance precedes ordinary deletion. Keep the
                    // receipt visible until the exact-resource watch observes GC.
                    objects[index]["metadata"]["deletionTimestamp"] = json!("2026-10-11T00:00:00Z");
                    objects[index]["metadata"]["resourceVersion"] = json!("2");
                } else {
                    assert_eq!(request.method, http::Method::GET);
                }
                (200, object)
            } else {
                (
                    404,
                    json!({"apiVersion":"v1","kind":"Status","status":"Failure","reason":"NotFound","message":"missing","code":404}),
                )
            };
            let response = http::Response::builder()
                .status(code)
                .body(kube::client::Body::from(serde_json::to_vec(&body).unwrap()))
                .unwrap();
            Ok::<_, Infallible>(response)
        }
    });
    let _entered = crate::client::executor().unwrap().enter();
    let client = KubernetesClient {
        api: kube::Client::new(service, "unused"),
        runtime_id: deployment.runtime_id.clone(),
    };
    (
        KubernetesRuntimeProvider::new(client, deployment).unwrap(),
        writes,
    )
}

fn request(
    deployment: &Deployment,
    workspace: &str,
    codex: &str,
) -> (ResolvedPlan, RuntimeWorkspaceRequest<KubernetesResourceSet>) {
    request_configuration(deployment, workspace, codex, "default-allow")
}

fn request_configuration(
    deployment: &Deployment,
    workspace: &str,
    codex: &str,
    network: &str,
) -> (ResolvedPlan, RuntimeWorkspaceRequest<KubernetesResourceSet>) {
    request_attribution(deployment, workspace, codex, network, None)
}

fn request_attribution(
    deployment: &Deployment,
    workspace: &str,
    codex: &str,
    network: &str,
    attribution: Option<&str>,
) -> (ResolvedPlan, RuntimeWorkspaceRequest<KubernetesResourceSet>) {
    let mut configuration = json!({
        "schema_version":"1","project":{"name":"retained-storage"},"runtime":"qualification",
        "workspace":{"mode":"local-only"},"storage":{"workspace":workspace,"codex_home":codex},
        "container":{"engine":{"host":"deny","private":{"enabled":false}}},"network":{"mode":network}
    });
    if let Some(attribution) = attribution {
        configuration["agents"] = json!({"codex":{"commit_attribution":attribution}});
    }
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&configuration).unwrap())
            .unwrap()
            .with_kubernetes_backend(&deployment.backend_configuration().unwrap())
            .unwrap();
    let sources = PreparedSourceBindings {
        schema_version: PreparedSourceVersion::V1,
        runtime_id: deployment.runtime_id.clone(),
        workload_namespace_uid: deployment.workload_namespace.uid.clone(),
        bindings: Vec::new(),
    };
    let binding = KubernetesProviderBinding {
        backend: deployment.backend_configuration().unwrap(),
        qualification_digest: deployment.default_runtime.qualification_digest.clone(),
        source_bindings_digest: sources.digest().unwrap(),
    };
    let claims = spacesuit_core::projections::projection_target_claims(&configuration).unwrap();
    let plan = plan_fixture::compile_with_binding_and_claims(
        &configuration,
        "storage-fixture",
        Some(&binding),
        &claims,
    );
    let prepared = spacesuit_core::projections::prepare_projection_set(
        spacesuit_core::projections::compile_projection_manifest(&configuration, &plan).unwrap(),
        &std::env::current_dir().unwrap(),
    )
    .unwrap();
    let request = RuntimeWorkspaceRequest {
        workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan).unwrap(),
        codex_egress: configuration.network_control_enabled().then(|| {
            spacesuit_core::network_control::resolve_active_codex_egress(
                &configuration,
                spacesuit_core::projections::CodexAuthenticationMode::ApiKey,
            )
            .unwrap()
        }),
        configuration,
        environment_instance: Default::default(),
        image: ContainerImage::new(deployment.images.controller.as_str()).unwrap(),
        image_root_layout: Some(
            spacesuit_core::backend::ImageRootLayout::new(
                ContainerImage::new(deployment.images.controller.as_str()).unwrap(),
                ["etc", "home", "opt", "usr", "var", "workspace"]
                    .map(String::from)
                    .to_vec(),
            )
            .unwrap(),
        ),
        dev_container_attach: DevContainerAttachIdentity::for_project_root(
            &std::env::current_dir().unwrap(),
        )
        .unwrap(),
        projections: PreparedProjectionSet {
            mounts: Vec::new(),
            environment: Vec::new(),
            files: Vec::new(),
            context_injection: Vec::new(),
            forwarded_secrets: Vec::new(),
            authentication: None,
            managed_codex_requirements: prepared.managed_codex_requirements,
        },
        prior: None,
        rebuild: false,
        cleanup: None,
    };
    (plan, request)
}

fn recorded(
    provider: &KubernetesRuntimeProvider,
    request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
    objects: &Objects,
) -> KubernetesResourceSet {
    static NEXT_UID: AtomicUsize = AtomicUsize::new(1000);
    let mut pod = objects.workload.metadata.clone();
    pod.name = Some(format!("{}-0", pod.name.unwrap()));
    pod.uid = None;
    let mut metadata = vec![
        (ResourceKind::StatefulSet, objects.workload.metadata.clone()),
        (ResourceKind::Pod, pod),
        (ResourceKind::Service, objects.service.metadata.clone()),
        (ResourceKind::ConfigMap, objects.bootstrap.metadata.clone()),
    ];
    metadata.extend(
        objects
            .claims
            .iter()
            .map(|claim| (ResourceKind::PersistentVolumeClaim, claim.metadata.clone())),
    );
    if let Some(policy) = &objects.policy {
        metadata.extend([
            (ResourceKind::ConfigMap, policy.config.metadata.clone()),
            (ResourceKind::Service, policy.service.metadata.clone()),
            (ResourceKind::Pod, policy.pod.metadata.clone()),
        ]);
    }
    let resources = metadata
        .into_iter()
        .map(|(kind, mut metadata)| {
            metadata.uid.get_or_insert_with(|| {
                format!(
                    "00000000-0000-0000-0000-{:012}",
                    NEXT_UID.fetch_add(1, Ordering::Relaxed)
                )
            });
            metadata.resource_version = Some("1".into());
            receipt(&provider.deployment, kind, &metadata).unwrap()
        })
        .collect();
    KubernetesResourceSet::from_observation(
        provider.target.clone(),
        request.environment_instance.clone(),
        objects.workspace_id.clone(),
        objects.nonce.clone(),
        request.image.clone(),
        objects.user.clone(),
        if objects.policy.is_some() {
            PrivilegeMode::Strong
        } else {
            PrivilegeMode::Default
        },
        KubernetesProviderResponseExtension {
            kind: ProviderResponseKind::KubernetesResponse,
            runtime_id: provider.deployment.runtime_id.clone(),
            namespace: provider.deployment.workload_namespace.clone(),
            observation: ObservationState::Present,
            resources,
            application_ready: false,
            reason: None,
            physical: None,
            deletions: Vec::new(),
        },
        None,
    )
    .unwrap()
}

#[test]
fn fresh_strong_policy_read_checks_installation_before_configmap_access() {
    use crate::discovery::tests::{Fault, client};

    let (fixture, _) = provider(None);
    let (plan, request) = request_configuration(
        &fixture.deployment,
        "container",
        "container",
        "default-deny",
    );
    assert!(request.prior.is_none() && request.projections.mounts.is_empty());
    let mut expected = [
        &fixture.deployment.system_namespace,
        &fixture.deployment.workload_namespace,
        &fixture.deployment.network_engine.namespace,
    ]
    .map(|namespace| format!("GET /api/v1/namespaces/{}", namespace.name.as_str()));
    let (client, requests) = client(&fixture.deployment, Fault::Namespace);
    let provider = KubernetesRuntimeProvider::new(client, fixture.deployment).unwrap();
    let operation = Id::new("policy-namespace-replaced").unwrap();
    let effect = RuntimeEffect::new(&operation, "launch", &plan).unwrap();
    let failure = provider
        .realize_environment(&effect, &request)
        .err()
        .expect("replaced installation must refuse policy reads");
    assert_eq!(failure.diagnostic.unwrap().code, "K8S_TARGET_MISMATCH");
    assert!(!failure.may_have_mutated);
    let mut requests = requests.lock().unwrap().clone();
    requests.sort();
    expected.sort();
    assert_eq!(requests, expected);
}

#[test]
fn unavailable_engine_refuses_fresh_and_retained_boots_before_resource_writes() {
    use crate::discovery::tests::{Fault, client};

    for network in ["default-allow", "default-deny"] {
        let (fixture, _) = provider(None);
        let (plan, request) =
            request_configuration(&fixture.deployment, "container", "container", network);
        let effect = RuntimeEffect::new(&Id::new("engine-loss").unwrap(), "launch", &plan).unwrap();
        let objects = build(&fixture, &effect, &request).unwrap();
        let mut retained = recorded(&fixture, &request, &objects);
        retained.record_stopped();
        let (client, requests) = client(&fixture.deployment, Fault::ExecForbidden);
        let provider = KubernetesRuntimeProvider::new(client, fixture.deployment).unwrap();
        let failure = provider
            .realize_environment(&effect, &request)
            .err()
            .expect("unavailable engine must refuse realization");
        assert_eq!(failure.diagnostic.unwrap().code, "K8S_PERMISSION_DENIED");
        assert!(!failure.may_have_mutated);
        let error = provider.start_environment(&effect, &retained).unwrap_err();
        assert_eq!(error.reason, KubernetesReason::PermissionDenied);
        assert!(!error.may_have_mutated);
        let requests = requests.lock().unwrap();
        assert!(requests.iter().any(|request| request.ends_with("/exec")));
        assert!(
            requests.iter().all(|request| {
                request.starts_with("GET ")
                    || (request.starts_with("POST ") && request.ends_with("/exec"))
            }),
            "engine loss allowed a resource mutation"
        );
    }
}

fn stopped_objects(
    fixture: &KubernetesRuntimeProvider,
    original: &KubernetesResourceSet,
) -> Vec<Value> {
    original
        .handles()
        .iter()
        .filter(|handle| handle.kind != ResourceKind::Pod)
        .map(|handle| {
            let mut meta = metadata(
                &fixture.deployment,
                &handle.owner,
                handle.scope,
                &handle.intent_digest,
            );
            meta.name = Some(handle.name.as_str().into());
            meta.uid = Some(handle.uid.as_str().into());
            meta.resource_version = Some(handle.resource_version.clone());
            let mut object = json!({
                "apiVersion": if handle.kind == ResourceKind::StatefulSet { "apps/v1" } else { "v1" },
                "kind": format!("{:?}", handle.kind), "metadata": meta,
            });
            if handle.kind == ResourceKind::StatefulSet {
                object["metadata"]["generation"] = json!(1);
                object["spec"] = json!({"replicas":0,"selector":{},"template":{}});
                object["status"] = json!({"replicas":0,"readyReplicas":0,"observedGeneration":1});
            }
            object
        })
        .collect()
}

#[test]
fn revoked_stop_observation_retains_independent_halt_and_cutoff_proof() {
    let (fixture, _) = provider(None);
    let original = boot::admission_tests::drifted_resources();
    let pending = boot::record_quiescence(&original, None).unwrap();
    let (provider, writes) = provider_objects(stopped_objects(&fixture, &pending));
    let stopped = provider.observe_environment(&pending).unwrap();
    let admission = stopped.admission_snapshot().unwrap();
    assert!(stopped.compute_stopped());
    assert_eq!(
        admission.observation,
        spacesuit_core::host_control::AdmissionObservation::Revoked
    );
    assert_eq!(
        admission.binding,
        original.admission_snapshot().unwrap().binding
    );
    let quiescence = admission.quiescence.as_ref().unwrap();
    assert_eq!(
        quiescence.proof.state,
        spacesuit_core::network_control::QuiesceState::Stopped
    );
    assert_eq!(
        quiescence.cutoff_program_digest,
        pending
            .admission_snapshot()
            .unwrap()
            .quiescence
            .as_ref()
            .unwrap()
            .cutoff_program_digest
    );
    serde_json::from_value::<KubernetesResourceSet>(serde_json::to_value(stopped).unwrap())
        .unwrap();
    assert_eq!(writes.load(Ordering::Relaxed), 0);

    let workload = handle(&pending, ResourceKind::StatefulSet, ResourceScope::Compute).unwrap();
    let (missing, _) = provider_objects(Vec::new());
    assert!(missing.wait_compute_stopped(workload).unwrap().is_none());
    assert!(missing.observe_environment(&pending).is_err());
}

#[test]
fn revoked_cleanup_observation_requires_halt_proof_and_preserves_checkpoint() {
    let (fixture, _) = provider(None);
    let pending =
        boot::record_quiescence(&boot::admission_tests::drifted_resources(), None).unwrap();
    let objects = stopped_objects(&fixture, &pending);
    let (present, writes) = provider_objects(objects.clone());
    let stopped = present.observe_cleanup_resources(&pending).unwrap();
    let stopped: KubernetesResourceSet =
        serde_json::from_value(serde_json::to_value(stopped).unwrap()).unwrap();
    assert!(stopped.compute_stopped());
    assert_eq!(writes.load(Ordering::Relaxed), 0);

    let (missing, writes) = provider_objects(
        objects
            .into_iter()
            .filter(|object| object["kind"] != "StatefulSet")
            .collect(),
    );
    assert!(missing.observe_cleanup_resources(&pending).is_err());
    // A durable halt checkpoint can precede physical-state retirement.
    let checkpoint = pending
        .with_admission(stopped.admission_snapshot().cloned())
        .unwrap();
    assert!(!checkpoint.compute_stopped());
    let replayed = missing.observe_cleanup_resources(&checkpoint).unwrap();
    assert!(replayed.compute_stopped());
    assert_eq!(
        replayed.admission_snapshot(),
        checkpoint.admission_snapshot()
    );
    serde_json::from_value::<KubernetesResourceSet>(serde_json::to_value(replayed).unwrap())
        .unwrap();
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn revoked_stop_checkpoints_halt_before_network_cleanup_failure() {
    let (fixture, _) = provider(None);
    let original = boot::admission_tests::drifted_resources();
    let (plan, _) = request(&fixture.deployment, "container", "container");
    let operation = Id::new("revoked-stop").unwrap();
    let effect = RuntimeEffect::new(&operation, "stop", &plan).unwrap();
    let mut objects = stopped_objects(&fixture, &original);
    let workload = objects
        .iter_mut()
        .find(|object| object["kind"] == "StatefulSet")
        .unwrap();
    workload["spec"]["persistentVolumeClaimRetentionPolicy"] =
        json!({"whenDeleted":"Delete","whenScaled":"Retain"});
    workload["spec"]["updateStrategy"] = json!({"type":"OnDelete"});
    let (mut provider, writes) = provider_objects(objects);
    let checkpoints = Arc::new(Mutex::new(Vec::new()));
    let observed = checkpoints.clone();
    provider.set_progress_recorder(Some(Arc::new(move |_, resources| {
        observed.lock().unwrap().push(resources.clone());
        Ok(())
    })));
    let error = provider.stop_environment(&effect, &original).unwrap_err();
    assert!(error.may_have_mutated);
    let checkpoints = checkpoints.lock().unwrap();
    assert_eq!(checkpoints.len(), 2);
    let before = checkpoints[0]
        .admission_snapshot()
        .unwrap()
        .quiescence
        .as_ref()
        .unwrap();
    let after = checkpoints[1]
        .admission_snapshot()
        .unwrap()
        .quiescence
        .as_ref()
        .unwrap();
    assert_eq!(
        before.proof.state,
        spacesuit_core::network_control::QuiesceState::CriticalUncontained
    );
    assert_eq!(
        after.proof.state,
        spacesuit_core::network_control::QuiesceState::Stopped
    );
    assert!(after.cutoff_program_digest.is_some());
    assert_eq!(after.cutoff_program_digest, before.cutoff_program_digest);
    assert_eq!(after.request, before.request);
    let reopened: KubernetesResourceSet =
        serde_json::from_value(serde_json::to_value(&checkpoints[1]).unwrap()).unwrap();
    assert_eq!(reopened, checkpoints[1]);
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn environment_removal_waits_for_owned_deletion_and_replays_without_mutation() {
    // TC-ACC-BACKEND-KUBERNETES-002 / K27: ordinary Kubernetes GC can follow
    // DELETE acceptance; completion requires the exact selected objects gone.
    let (fixture, _) = provider(None);
    let (plan, request) = request(&fixture.deployment, "container", "container");
    let operation = Id::new("environment-removal").unwrap();
    let effect = RuntimeEffect::new(&operation, "remove", &plan).unwrap();
    let mut original = recorded(
        &fixture,
        &request,
        &build(&fixture, &effect, &request).unwrap(),
    );
    original.record_stopped();
    let preview = spacesuit_core::backend::removal_preview(
        DestructiveOperation::Remove,
        &original,
        plan.fingerprint(),
        vec![
            DurabilityScope::Compute,
            DurabilityScope::Workspace,
            DurabilityScope::CodexSession,
            DurabilityScope::Engine,
        ],
    )
    .unwrap();
    let objects = stopped_objects(&fixture, &original);
    let object_count = objects.len();
    let (provider, writes) = provider_objects(objects);
    for _ in 0..2 {
        let response = provider
            .remove_environment_resources(&effect, &original, &preview, operation.clone())
            .unwrap();
        let deletions = response.payload.unwrap();
        assert_eq!(deletions.len(), preview.selected_candidates().count());
        assert!(deletions.iter().all(|deletion| matches!(
            deletion.outcome,
            spacesuit_core::backend::DeletionOutcome::Absent
                | spacesuit_core::backend::DeletionOutcome::Deleted
        )));
        assert!(provider.remaining_resources(&original).unwrap().is_empty());
        assert_eq!(writes.load(Ordering::Relaxed), object_count);
    }
}

#[test]
fn controller_image_upgrade_preserves_retained_effects_and_refuses_stale_creation() {
    // FR-BACKEND-KUBERNETES-006-OPERATIONS / K24. Observe and reconcile the
    // original environment without replacing its accepted binding or intent.
    let (fixture, _) = provider(None);
    let (plan, request) = request(&fixture.deployment, "container", "container");
    let effect = RuntimeEffect::new(&Id::new("system-upgrade").unwrap(), "inspect", &plan).unwrap();
    let original = recorded(
        &fixture,
        &request,
        &build(&fixture, &effect, &request).unwrap(),
    );
    let retained = RuntimeWorkspaceRequest {
        prior: Some(original.clone()),
        ..request.clone()
    };
    let object_intent = |objects: Objects| {
        json!({
            "owner": objects.owner, "intent": objects.intent,
            "workspace": objects.workspace_id, "nonce": objects.nonce,
            "workload": objects.workload, "claims": objects.claims,
            "service": objects.service, "bootstrap": objects.bootstrap,
        })
    };
    let expected = object_intent(build(&fixture, &effect, &retained).unwrap());
    let objects = stopped_objects(&fixture, &original);
    let (mut upgraded, writes) = provider_objects(objects);
    upgraded.deployment.images.controller = ImagePin::new(format!(
        "ghcr.io/spacesuitdev/spacesuit-runtime-controller@sha256:{}",
        "b".repeat(64)
    ))
    .unwrap();
    assert_ne!(
        upgraded
            .deployment
            .backend_configuration()
            .unwrap()
            .deployment_digest,
        plan.provider_binding().unwrap().backend.deployment_digest,
    );
    let response = upgraded.inspect(&effect, original.clone()).unwrap();
    let observed = response.payload.unwrap();
    assert!(observed.compute_stopped());
    assert_eq!(observed.handles(), original.handles());
    assert_eq!(observed.image(), original.image());
    assert_eq!(
        observed.identity_fingerprint(),
        original.identity_fingerprint()
    );
    assert_eq!(
        object_intent(build(&upgraded, &effect, &retained).unwrap()),
        expected,
    );
    assert_eq!(
        build(&upgraded, &effect, &request).err().unwrap().reason,
        KubernetesReason::TargetMismatch
    );

    let mut rolled_back = upgraded.clone();
    rolled_back.deployment.images.controller = fixture.deployment.images.controller.clone();
    assert_eq!(
        object_intent(build(&rolled_back, &effect, &retained).unwrap()),
        expected,
    );

    for boundary in ["runtime", "system", "workload", "engine", "qualification"] {
        let mut changed = upgraded.clone();
        let uid = ObjectUid::new("00000000-0000-0000-0000-999999999999").unwrap();
        match boundary {
            "runtime" => changed.deployment.runtime_id = Id::new("changed-runtime").unwrap(),
            "system" => changed.deployment.system_namespace.uid = uid,
            "workload" => changed.deployment.workload_namespace.uid = uid,
            "engine" => changed.deployment.network_engine.namespace.uid = uid,
            "qualification" => {
                changed.deployment.default_runtime.qualification_digest =
                    Digest::of_text("changed-qualification");
            }
            _ => unreachable!(),
        }
        changed.target = KubernetesTarget::new(&changed.deployment, None).unwrap();
        assert_eq!(
            changed
                .effect_request(&effect, &original, ProviderOperation::Start, None)
                .unwrap_err()
                .reason,
            KubernetesReason::TargetMismatch,
            "{boundary}",
        );
        assert_eq!(
            build(&changed, &effect, &retained).err().unwrap().reason,
            KubernetesReason::TargetMismatch,
            "{boundary}",
        );
    }

    let mut changed_configuration = retained.clone();
    changed_configuration.configuration =
        request_configuration(&fixture.deployment, "volume", "container", "default-allow")
            .1
            .configuration;
    assert_eq!(
        build(&upgraded, &effect, &changed_configuration)
            .err()
            .unwrap()
            .reason,
        KubernetesReason::TargetMismatch,
    );

    let mut changed_sources = plan.provider_binding().unwrap().clone();
    changed_sources.source_bindings_digest = Digest::of_text("changed-source-binding");
    let claims =
        spacesuit_core::projections::projection_target_claims(&request.configuration).unwrap();
    let changed_plan = plan_fixture::compile_with_binding_and_claims(
        &request.configuration,
        "storage-fixture",
        Some(&changed_sources),
        &claims,
    );
    let changed_effect =
        RuntimeEffect::new(&effect.operation_id, "reconcile", &changed_plan).unwrap();
    assert_eq!(
        build(&upgraded, &changed_effect, &retained)
            .err()
            .unwrap()
            .reason,
        KubernetesReason::TargetMismatch,
    );
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn storage_modes_mount_independent_claims_without_masking_the_environment_disk() {
    let (provider, writes) = provider(None);
    for (workspace, codex, scopes) in [
        ("container", "container", vec!["environment"]),
        ("volume", "container", vec!["environment", "workspace"]),
        ("container", "volume", vec!["environment", "codex-home"]),
        (
            "volume",
            "volume",
            vec!["environment", "workspace", "codex-home"],
        ),
    ] {
        let (plan, request) = request(&provider.deployment, workspace, codex);
        let effect = RuntimeEffect::new(
            &Id::new("storage-launch").unwrap(),
            "ensure-workspace",
            &plan,
        )
        .unwrap();
        let mut objects = build(&provider, &effect, &request).unwrap();
        let actual: Vec<_> = objects
            .claims
            .iter()
            .map(|claim| {
                claim.metadata.annotations.as_ref().unwrap()[crate::resources::SCOPE_ANNOTATION]
                    .as_str()
            })
            .collect();
        assert_eq!(actual, scopes);
        assert!(
            objects
                .claims
                .iter()
                .all(|claim| claim.metadata.owner_references.is_none())
        );
        let roots = ["etc", "home", "opt", "usr", "workspace"].map(str::to_owned);
        seeded_template(&mut objects.workload, &roots, false).unwrap();
        let pod = objects
            .workload
            .spec
            .as_ref()
            .unwrap()
            .template
            .spec
            .as_ref()
            .unwrap();
        assert!(pod.init_containers.is_none());
        let mounts = pod.containers[0].volume_mounts.as_ref().unwrap();
        let visible = mounts
            .iter()
            .find(|mount| mount.mount_path == "/workspace")
            .unwrap();
        let acquisition = mounts
            .iter()
            .find(|mount| mount.mount_path == crate::runtime::workspace::WORKSPACE_STORE)
            .unwrap();
        assert_eq!(acquisition.name, visible.name);
        assert_eq!(acquisition.sub_path, visible.sub_path);
        for (path, mode, volume) in [
            ("/workspace", workspace, "workspace"),
            ("/home/developer/.codex", codex, "codex-home"),
        ] {
            let matching: Vec<_> = mounts
                .iter()
                .filter(|mount| mount.mount_path == path)
                .collect();
            if mode == "volume" {
                assert_eq!(matching.len(), 1);
                assert_eq!(matching[0].name, volume);
                assert_eq!(matching[0].sub_path.as_deref(), Some("data"));
            } else if path == "/workspace" {
                assert_eq!(matching.len(), 1);
                assert_eq!(matching[0].name, "environment");
            } else {
                assert!(matching.is_empty());
                assert!(
                    mounts
                        .iter()
                        .any(|mount| mount.mount_path == "/home" && mount.name == "environment")
                );
            }
        }
    }
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn input_targets_cannot_cover_provider_control_files_before_cluster_mutation() {
    // FR-BACKEND-KUBERNETES-003-INPUTS / NFR-PLATFORM-SEC-004: selected inputs
    // cannot mask the immutable supervisor or the private workspace data view.
    let (provider, writes) = provider(None);
    for target in ["/", "/spacesuit", "/spacesuit/workspace"] {
        for copied in [false, true] {
            let (plan, mut request) = request(&provider.deployment, "container", "container");
            let effect =
                RuntimeEffect::new(&Id::new("input-target-check").unwrap(), "realize", &plan)
                    .unwrap();
            if copied {
                request.projections.files.push(serde_json::from_value(json!({
                    "projectionId":"selected-file", "targetClaimIdDigest":Digest::of_text("file-claim"),
                    "targetPath":target, "permissions":256, "sourceVersion":format!("auth-source-{}", "1".repeat(32)),
                    "integrityDigest":Digest::of_bytes(b"synthetic"), "content":"c3ludGhldGlj"
                })).unwrap());
            } else {
                request.projections.mounts.push(serde_json::from_value(json!({
                    "projectionId":"selected-directory", "targetClaimIdDigest":Digest::of_text("mount-claim"),
                    "sourcePath":"/synthetic/source", "sourcePathDigest":Digest::of_text("source"),
                    "entryType":"directory", "targetPath":target, "writable":true
                })).unwrap());
            }
            let Err(error) = build(&provider, &effect, &request) else {
                panic!("protected target accepted");
            };
            assert_eq!(error.reason, KubernetesReason::ResourceConflict);
            assert!(!error.may_have_mutated);
        }
    }
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn changed_acquisition_settings_preserve_retained_identity_and_checkout() {
    // FR-WORKSPACE-003-DURABILITY: configuration never resets retained work.
    use crate::resources::{WorkspacePhase, WorkspaceProgress};
    let (provider, writes) = provider(None);
    let (plan, mut request) = request(&provider.deployment, "container", "container");
    let effect =
        RuntimeEffect::new(&Id::new("workspace-progress").unwrap(), "realize", &plan).unwrap();
    let objects = build(&provider, &effect, &request).unwrap();
    let progress = WorkspaceProgress {
        plan: request.workspace.local_plan().unwrap().clone(),
        phase: WorkspacePhase::Ready,
    };
    let resources = recorded(&provider, &request, &objects)
        .with_workspace_progress(Some(progress.clone()))
        .unwrap();
    let resources: KubernetesResourceSet =
        serde_json::from_value(serde_json::to_value(resources).unwrap()).unwrap();
    let observed = resources
        .observed(KubernetesProviderResponseExtension {
            kind: ProviderResponseKind::KubernetesResponse,
            runtime_id: provider.deployment.runtime_id.clone(),
            namespace: provider.deployment.workload_namespace.clone(),
            observation: ObservationState::Present,
            resources: resources.handles().to_vec(),
            application_ready: false,
            reason: None,
            physical: None,
            deletions: Vec::new(),
        })
        .unwrap();
    assert_eq!(observed.workspace_progress(), Some(&progress));
    request.configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
        "schema_version":"1", "project":{"name":"retained-storage"}, "runtime":"qualification",
        "workspace":{"mode":"remote","repository":{"url":"https://example.test/changed.git"}},
        "container":{"engine":{"host":"deny","private":{"enabled":false}}},"network":{"mode":"default-allow"}
    })).unwrap()).unwrap().with_kubernetes_backend(&provider.deployment.backend_configuration().unwrap()).unwrap();
    let changed_plan = plan_fixture::compile_with_binding(
        &request.configuration,
        "storage-fixture",
        plan.provider_binding(),
    );
    request.workspace =
        spacesuit_core::workspace::prepare_workspace(&request.configuration, &changed_plan)
            .unwrap();
    assert_ne!(
        request.workspace.workspace_id(),
        observed.workspace_id().as_str()
    );
    request.prior = Some(observed.clone());
    request.rebuild = true;
    let effect = RuntimeEffect::new(
        &Id::new("changed-workspace-settings").unwrap(),
        "realize",
        &changed_plan,
    )
    .unwrap();
    let changed = build(&provider, &effect, &request).unwrap();
    assert_eq!(changed.workspace_id, *observed.workspace_id());
    assert_eq!(changed.nonce, *observed.creation_nonce());
    assert!(changed.workspace_retained);
    let successor = recorded(&provider, &request, &changed)
        .with_workspace_progress(Some(progress.clone()))
        .unwrap();
    assert!(observed.lineage_matches(&successor, None));
    for retained in observed
        .handles()
        .iter()
        .filter(|handle| handle.kind == ResourceKind::PersistentVolumeClaim)
    {
        assert!(successor.handles().iter().any(|handle| handle == retained));
    }
    // This fixture cannot execute commands. Reuse must preserve the entire set
    // without checking out the new source or requiring a Git process at all.
    let kept = provider
        .acquire_workspace(&effect, &request, successor.clone(), None)
        .unwrap();
    assert_eq!(kept, successor);
    assert_eq!(kept.workspace_progress(), Some(&progress));
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn strong_runtime_activation_returns_a_definitive_refusal_without_mutation() {
    // TC-ACC-BACKEND-KUBERNETES-001 / K23: the shared updater recognizes
    // deferral only as a failed effect with no mutation receipts.
    use spacesuit_core::{
        backend::{CodexUpdateRequest, ProviderStatus, RuntimePackageActivation},
        codex::CodexRuntimeIdentity,
        operations::TargetArchitecture,
    };
    let (mut provider, writes) = provider(None);
    let (plan, request) = request_configuration(
        &provider.deployment,
        "container",
        "container",
        "default-deny",
    );
    let effect = RuntimeEffect::new(
        &Id::new("deferred-codex-update").unwrap(),
        "reconcile",
        &plan,
    )
    .unwrap();
    let resources = recorded(
        &provider,
        &request,
        &build(&provider, &effect, &request).unwrap(),
    );
    let previous = CodexRuntimeIdentity {
        primary_container_id: resources.primary_ownership().resource_id.clone(),
        installed_path: spacesuit_core::codex::package::CODEX_INSTALL_PATH.into(),
        release: "1.0.0".into(),
        architecture: TargetArchitecture::Amd64,
        runtime_digest: Digest::of_text("installed-package"),
    };
    let archive = b"synthetic deferred package".to_vec();
    let input = CodexUpdateRequest::new(
        resources,
        previous,
        "1.1.0".into(),
        TargetArchitecture::Amd64,
        Digest::of_bytes(&archive),
        archive,
    )
    .unwrap();
    let response = provider.activate_runtime_package(&effect, input).unwrap();
    assert_eq!(response.envelope.status, ProviderStatus::Failed);
    assert!(response.envelope.receipts.is_empty());
    assert!(response.envelope.error.is_some());
    assert!(matches!(
        response.payload,
        Some(RuntimePackageActivation::Refused { .. })
    ));
    response
        .envelope
        .validate_integrity(&response.extension)
        .unwrap();
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn retained_claims_keep_uid_and_receipt_until_the_exact_scope_is_removed() {
    let (provider, _) = provider(None);
    let (plan, request) = request(&provider.deployment, "volume", "volume");
    let effect = RuntimeEffect::new(
        &Id::new("storage-launch").unwrap(),
        "ensure-workspace",
        &plan,
    )
    .unwrap();
    let objects = build(&provider, &effect, &request).unwrap();
    let mut prior = recorded(&provider, &request, &objects);
    prior.record_stopped();
    let cleanup = spacesuit_core::backend::removal_preview(
        DestructiveOperation::Recreate,
        &prior,
        plan.fingerprint(),
        vec![DurabilityScope::Workspace],
    )
    .unwrap();
    let changed_intent = Digest::of_text("new image intent");
    for scope in [
        ResourceScope::Environment,
        ResourceScope::Workspace,
        ResourceScope::CodexHome,
    ] {
        let expected = prior
            .handles()
            .iter()
            .find(|handle| handle.scope == scope)
            .unwrap();
        let claim = storage_claim(
            &provider.deployment,
            &objects.owner,
            &changed_intent,
            scope,
            Some(&prior),
            None,
        )
        .unwrap();
        assert_eq!(claim.metadata.uid.as_deref(), Some(expected.uid.as_str()));
        assert_eq!(
            claim.metadata.annotations.as_ref().unwrap()[crate::resources::INTENT_ANNOTATION],
            expected.intent_digest.as_str()
        );
        let replacement = storage_claim(
            &provider.deployment,
            &objects.owner,
            &changed_intent,
            scope,
            Some(&prior),
            Some(&cleanup),
        )
        .unwrap();
        assert_eq!(
            replacement.metadata.uid.is_none(),
            scope == ResourceScope::Workspace
        );
    }
}

#[test]
fn missing_or_replaced_retained_claim_is_never_created_or_adopted() {
    let (fixture, _) = provider(None);
    let (plan, request) = request(&fixture.deployment, "volume", "volume");
    let effect = RuntimeEffect::new(
        &Id::new("storage-launch").unwrap(),
        "ensure-workspace",
        &plan,
    )
    .unwrap();
    let objects = build(&fixture, &effect, &request).unwrap();
    let prior = recorded(&fixture, &request, &objects);
    let desired = storage_claim(
        &fixture.deployment,
        &objects.owner,
        &objects.intent,
        ResourceScope::Workspace,
        Some(&prior),
        None,
    )
    .unwrap();
    let mut observed = desired.clone();
    observed.metadata.resource_version = Some("2".into());
    let mut replacement = observed.clone();
    replacement.metadata.uid = Some("00000000-0000-0000-0000-000000000099".into());
    for (current, reason) in [
        (Some(observed), None),
        (None, Some(KubernetesReason::StorageUnavailable)),
        (Some(replacement), Some(KubernetesReason::ResourceConflict)),
    ] {
        let (provider, writes) = provider(current);
        let result = ensure(&provider, ResourceKind::PersistentVolumeClaim, &desired);
        assert_eq!(result.err().map(|error| error.reason), reason);
        assert_eq!(writes.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn captured_environment_is_primary_only_and_its_value_binds_launch_intent() {
    let (provider, writes) = provider(None);
    let (plan, mut request) = request(&provider.deployment, "container", "container");
    let operation = Id::new("environment-launch").unwrap();
    let effect = RuntimeEffect::new(&operation, "ensure-workspace", &plan).unwrap();
    request.projections.environment = vec![environment_binding("private fixture value")];
    let captured = build(&provider, &effect, &request).unwrap();
    let spec = captured
        .workload
        .spec
        .as_ref()
        .unwrap()
        .template
        .spec
        .as_ref()
        .unwrap();
    let environment = spec.containers[0].env.as_ref().unwrap();
    assert!(
        environment
            .iter()
            .any(|entry| entry.name == "PROJECT_SETTING"
                && entry.value.as_deref() == Some("private fixture value"))
    );
    assert!(
        spec.init_containers
            .as_ref()
            .unwrap()
            .iter()
            .all(|container| container.env.is_none())
    );
    assert!(
        !serde_json::to_string(&captured.workload.metadata)
            .unwrap()
            .contains("private fixture value")
    );
    assert_eq!(
        captured.intent,
        build(&provider, &effect, &request).unwrap().intent
    );
    request.projections.environment = vec![environment_binding("changed private fixture value")];
    assert_ne!(
        captured.intent,
        build(&provider, &effect, &request).unwrap().intent
    );
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

fn environment_binding(value: &str) -> spacesuit_core::projections::ProjectionEnvironment {
    serde_json::from_value(json!({
        "projectionId":"test-environment",
        "targetClaimIdDigest":Digest::of_text("captured-environment-target"),
        "name":"PROJECT_SETTING",
        "value":value,
        "valueDigest":Digest::of_text(value),
    }))
    .unwrap()
}

#[test]
fn configuration_successor_preserves_data_ownership_and_rejects_unselected_replacements() {
    let (provider, _) = provider(None);
    let (plan, mut request) = request(&provider.deployment, "volume", "volume");
    let original = Id::new("original-configuration").unwrap();
    let updated = Id::new("updated-configuration").unwrap();
    let old_effect = RuntimeEffect::new(&original, "ensure-workspace", &plan).unwrap();
    let new_effect = RuntimeEffect::new(&updated, "ensure-workspace", &plan).unwrap();
    let old_objects = build(&provider, &old_effect, &request).unwrap();
    let prior = recorded(&provider, &request, &old_objects);
    request.prior = Some(prior.clone());
    request.projections.environment = vec![environment_binding("new configured value")];
    let desired = build(&provider, &new_effect, &request).unwrap();
    let mut record = serde_json::to_value(recorded(&provider, &request, &desired)).unwrap();
    for handle in record["resources"].as_array_mut().unwrap() {
        if handle["kind"] == "Pod" {
            handle["uid"] = json!("00000000-0000-0000-0000-000000000098");
        }
    }
    let next: KubernetesResourceSet = serde_json::from_value(record.clone()).unwrap();
    assert_ne!(prior.primary_ownership(), next.primary_ownership());
    assert!(prior.lineage_matches(&next, None));
    request.prior = Some(next.clone());
    let replay = build(&provider, &new_effect, &request).unwrap();
    assert_eq!(replay.intent, desired.intent);
    assert_eq!(replay.owner, desired.owner);
    for scope in [
        ResourceScope::Environment,
        ResourceScope::Workspace,
        ResourceScope::CodexHome,
        ResourceScope::Compute,
    ] {
        let mut changed = record.clone();
        let handle = changed["resources"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|handle| handle["scope"] == scope.as_str() && handle["kind"] != "Pod")
            .unwrap();
        handle["uid"] = json!("00000000-0000-0000-0000-000000000099");
        let replaced: KubernetesResourceSet = serde_json::from_value(changed).unwrap();
        assert!(!prior.lineage_matches(&replaced, None), "{scope:?}");
    }
}

#[test]
fn storage_changes_keep_source_claims_until_commit_and_mount_them_only_during_seed() {
    let (provider, writes) = provider(None);
    for (network, before_storage, after_storage) in [
        (
            "default-allow",
            ["container", "container"],
            ["volume", "container"],
        ),
        (
            "default-allow",
            ["volume", "volume"],
            ["volume", "container"],
        ),
        (
            "default-deny",
            ["volume", "container"],
            ["container", "volume"],
        ),
    ] {
        let (old_plan, original) = request_configuration(
            &provider.deployment,
            before_storage[0],
            before_storage[1],
            network,
        );
        let (new_plan, mut request) = request_configuration(
            &provider.deployment,
            after_storage[0],
            after_storage[1],
            network,
        );
        let original_operation = Id::new("storage-original").unwrap();
        let transfer_operation = Id::new("storage-transfer").unwrap();
        let old_effect =
            RuntimeEffect::new(&original_operation, "ensure-workspace", &old_plan).unwrap();
        let effect =
            RuntimeEffect::new(&transfer_operation, "ensure-workspace", &new_plan).unwrap();
        let before = build(&provider, &old_effect, &original).unwrap();
        let prior = recorded(&provider, &original, &before);
        request.prior = Some(prior.clone());
        let mut desired = build(&provider, &effect, &request).unwrap();
        assert!(desired.seed_needed);
        let spec = desired
            .workload
            .spec
            .as_ref()
            .unwrap()
            .template
            .spec
            .as_ref()
            .unwrap();
        let seed = &spec.init_containers.as_ref().unwrap()[0];
        assert_eq!(
            seed.command.as_ref().unwrap()[8],
            "no",
            "storage alone preserves the installed filesystem"
        );
        for retired in &desired.retired_claims {
            let name = format!("previous-{}", retired.scope.as_str());
            let volume = spec
                .volumes
                .as_ref()
                .unwrap()
                .iter()
                .find(|volume| volume.name == name)
                .unwrap();
            let source = volume.persistent_volume_claim.as_ref().unwrap();
            assert_eq!(source.claim_name, retired.name.as_str());
            assert_eq!(source.read_only, Some(true));
            assert!(
                seed.volume_mounts
                    .as_ref()
                    .unwrap()
                    .iter()
                    .any(|mount| mount.name == name && mount.read_only == Some(true))
            );
            assert!(
                !spec.containers[0]
                    .volume_mounts
                    .as_ref()
                    .unwrap()
                    .iter()
                    .any(|mount| mount.name == name)
            );
        }
        let next = recorded(&provider, &request, &desired)
            .with_retired_claims(desired.retired_claims.clone())
            .unwrap();
        assert!(prior.lineage_matches(&next, None));
        assert_eq!(next.retired_claims(), desired.retired_claims);
        assert_eq!(
            next.resource_observations().unwrap().len(),
            next.owned_handles().count()
        );
        let decoded: KubernetesResourceSet =
            serde_json::from_value(serde_json::to_value(&next).unwrap()).unwrap();
        assert_eq!(decoded, next);
        for scope in [ResourceScope::Environment, ResourceScope::Compute] {
            let old = prior
                .handles()
                .iter()
                .find(|handle| handle.scope == scope && handle.kind != ResourceKind::Pod)
                .unwrap();
            let current = next
                .handles()
                .iter()
                .find(|handle| handle.kind == old.kind && handle.scope == scope)
                .unwrap();
            assert_eq!(old.uid, current.uid);
        }
        let roots = if network == "default-deny" {
            vec!["home", "opt", "workspace"]
        } else {
            vec!["etc", "home", "opt", "usr", "workspace"]
        };
        seeded_template(
            &mut desired.workload,
            &roots.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            network == "default-deny",
        )
        .unwrap();
        let running = desired
            .workload
            .spec
            .as_ref()
            .unwrap()
            .template
            .spec
            .as_ref()
            .unwrap();
        assert!(running.init_containers.is_none());
        assert!(
            running
                .volumes
                .as_ref()
                .unwrap()
                .iter()
                .all(|volume| !volume.name.starts_with("previous-"))
        );
        request.prior = Some(next.clone());
        let replay = build(&provider, &effect, &request).unwrap();
        assert_eq!(replay.intent, desired.intent);
        assert!(!replay.seed_needed);
        if next.has_pending_storage_transfer() {
            assert!(
                !prior
                    .lineage_matches(&next.clone().with_retired_claims(Vec::new()).unwrap(), None)
            );
            request.projections.environment = vec![environment_binding("next configuration")];
            assert!(matches!(
                build(&provider, &effect, &request),
                Err(KubernetesError {
                    reason: KubernetesReason::StateIncompatible,
                    ..
                })
            ));
        }
    }
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn transferred_claim_retirement_checks_successor_and_exact_sources_and_replays_partial_cleanup() {
    let (fixture, _) = provider(None);
    let (old_plan, original) = request(&fixture.deployment, "volume", "volume");
    let (new_plan, mut request) = request(&fixture.deployment, "container", "container");
    let old_operation = Id::new("storage-original").unwrap();
    let new_operation = Id::new("storage-transfer").unwrap();
    let old_effect = RuntimeEffect::new(&old_operation, "ensure-workspace", &old_plan).unwrap();
    let effect = RuntimeEffect::new(&new_operation, "ensure-workspace", &new_plan).unwrap();
    let before = build(&fixture, &old_effect, &original).unwrap();
    request.prior = Some(recorded(&fixture, &original, &before));
    let desired = build(&fixture, &effect, &request).unwrap();
    let next = recorded(&fixture, &request, &desired)
        .with_retired_claims(desired.retired_claims.clone())
        .unwrap();
    assert_eq!(next.retired_claims().len(), 2);
    let objects = next.owned_handles().filter(|handle| matches!(handle.kind,
        ResourceKind::StatefulSet | ResourceKind::PersistentVolumeClaim)).map(|handle| {
        let mut meta = metadata(&fixture.deployment, &handle.owner, handle.scope, &handle.intent_digest);
        meta.name = Some(handle.name.as_str().into());
        meta.uid = Some(handle.uid.as_str().into());
        meta.resource_version = Some(handle.resource_version.clone());
        json!({"apiVersion":if handle.kind == ResourceKind::StatefulSet { "apps/v1" } else { "v1" },
            "kind":format!("{:?}", handle.kind),"metadata":meta})
    }).collect::<Vec<_>>();
    for (scenario, error, writes) in [
        ("intact", None, 2),
        ("already-retired", None, 0),
        (
            "missing-successor",
            Some(KubernetesReason::StorageUnavailable),
            0,
        ),
        (
            "foreign-source",
            Some(KubernetesReason::ResourceConflict),
            0,
        ),
        (
            "partial-retirement",
            Some(KubernetesReason::ResourceConflict),
            1,
        ),
    ] {
        let mut observed = objects.clone();
        observed.retain(|object| {
            let scope = object["metadata"]["annotations"][crate::resources::SCOPE_ANNOTATION]
                .as_str()
                .unwrap();
            !(scenario == "missing-successor" && scope == "environment"
                || scenario == "already-retired" && matches!(scope, "workspace" | "codex-home"))
        });
        if matches!(scenario, "foreign-source" | "partial-retirement") {
            let scope = if scenario == "foreign-source" {
                "workspace"
            } else {
                "codex-home"
            };
            let changed = observed
                .iter_mut()
                .find(|object| {
                    object["metadata"]["annotations"][crate::resources::SCOPE_ANNOTATION] == scope
                })
                .unwrap();
            changed["metadata"]["uid"] = json!("00000000-0000-0000-0000-000000000099");
        }
        let (provider, observed_writes) = provider_objects(observed);
        let result = provider.complete_storage_transfer(&next);
        match error {
            Some(reason) => {
                let error = result.unwrap_err();
                assert_eq!(error.reason, reason, "{scenario}");
                assert_eq!(error.may_have_mutated, writes > 0, "{scenario}");
            }
            None => {
                let completed = result.unwrap();
                assert!(!completed.has_pending_storage_transfer());
                assert_eq!(
                    completed.identity_fingerprint().unwrap(),
                    next.identity_fingerprint().unwrap()
                );
                for current in next.handles().iter().filter(|handle| {
                    matches!(
                        handle.kind,
                        ResourceKind::StatefulSet | ResourceKind::PersistentVolumeClaim
                    )
                }) {
                    assert!(
                        provider
                            .client
                            .inspect_resource(&provider.deployment, current)
                            .unwrap()
                            .is_some()
                    );
                }
            }
        }
        assert_eq!(
            observed_writes.load(Ordering::Relaxed),
            writes,
            "{scenario}"
        );
    }
    let mut invalid = serde_json::to_value(&next).unwrap();
    invalid["retiredClaims"][0] = serde_json::to_value(
        handle(
            &next,
            ResourceKind::PersistentVolumeClaim,
            ResourceScope::Environment,
        )
        .unwrap(),
    )
    .unwrap();
    assert!(serde_json::from_value::<KubernetesResourceSet>(invalid).is_err());
}

#[derive(Default)]
struct ReconfigurationApi {
    workload: Value,
    patches: Vec<Value>,
    bootstrap: Option<Value>,
    bootstrap_deletions: Vec<Value>,
    bootstrap_creations: Vec<Value>,
    lost_bootstrap_delete_reply: bool,
    lost_bootstrap_create_reply: bool,
    lost_reply: bool,
    primary: bool,
}

#[test]
fn privilege_changes_reseed_offline_with_pinned_storage_and_new_receipts() {
    let (provider, writes) = provider(None);
    for (before_mode, after_mode) in [
        ("default-allow", "default-deny"),
        ("default-deny", "default-allow"),
    ] {
        let (old_plan, original) =
            request_configuration(&provider.deployment, "volume", "container", before_mode);
        let (new_plan, mut request) =
            request_configuration(&provider.deployment, "volume", "container", after_mode);
        let old_operation = Id::new("configuration-original").unwrap();
        let new_operation = Id::new("configuration-successor").unwrap();
        let old_effect = RuntimeEffect::new(&old_operation, "ensure-workspace", &old_plan).unwrap();
        let new_effect = RuntimeEffect::new(&new_operation, "ensure-workspace", &new_plan).unwrap();
        let before = build(&provider, &old_effect, &original).unwrap();
        let prior = recorded(&provider, &original, &before);
        request.prior = Some(prior.clone());
        let desired = build(&provider, &new_effect, &request).unwrap();
        assert!(desired.seed_needed);
        assert_ne!(desired.intent, before.intent);
        let spec = desired
            .workload
            .spec
            .as_ref()
            .unwrap()
            .template
            .spec
            .as_ref()
            .unwrap();
        let seed = spec.init_containers.as_ref().unwrap()[0]
            .command
            .as_ref()
            .unwrap();
        assert_eq!(seed[8], "yes");
        assert_eq!(
            spec.containers[0]
                .security_context
                .as_ref()
                .unwrap()
                .allow_privilege_escalation,
            Some(after_mode == "default-allow")
        );
        assert!(desired.bootstrap.metadata.uid.is_none());
        let next = recorded(&provider, &request, &desired);
        assert!(prior.lineage_matches(&next, None));
        for retained in prior
            .handles()
            .iter()
            .filter(|handle| handle.kind == ResourceKind::PersistentVolumeClaim)
        {
            assert_eq!(
                next.handles()
                    .iter()
                    .find(|handle| handle.scope == retained.scope),
                Some(retained)
            );
        }
        // Different privileges cannot be presented as the same intent.
        let mut unadvanced = serde_json::to_value(&next).unwrap();
        for handle in unadvanced["resources"].as_array_mut().unwrap() {
            if handle["scope"] == "compute" {
                handle["intentDigest"] = json!(before.intent);
            }
        }
        let unadvanced: KubernetesResourceSet = serde_json::from_value(unadvanced).unwrap();
        assert!(!prior.lineage_matches(&unadvanced, None));
        request.prior = Some(next);
        let replay = build(&provider, &new_effect, &request).unwrap();
        assert_eq!(replay.intent, desired.intent);
        assert!(!replay.seed_needed);
    }
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn managed_requirements_follow_strong_intent_across_retained_starts() {
    // TC-CON-BACKEND-KUBERNETES-001 / TC-ACC-PROJECTIONS-002: use the shared
    // renderer as input, then independently check the Kubernetes realization.
    let (provider, writes) = provider(None);
    let mut prior: Option<KubernetesResourceSet> = None;
    for (index, attribution) in [
        None,
        Some("Example One <one@example.test>"),
        Some("Example Two <two@example.test>"),
        None,
    ]
    .into_iter()
    .enumerate()
    {
        let (plan, mut request) = request_attribution(
            &provider.deployment,
            "volume",
            "volume",
            "default-deny",
            attribution,
        );
        request.prior = prior.clone();
        let operation = Id::new(format!("strong-requirements-{index}")).unwrap();
        let effect = RuntimeEffect::new(&operation, "ensure-workspace", &plan).unwrap();
        let objects = build(&provider, &effect, &request).unwrap();
        assert_eq!(objects.bootstrap.immutable, Some(true));
        let data = objects.bootstrap.data.as_ref().unwrap();
        let pod = objects
            .workload
            .spec
            .as_ref()
            .unwrap()
            .template
            .spec
            .as_ref()
            .unwrap();
        let mounts: Vec<_> = pod.containers[0]
            .volume_mounts
            .as_ref()
            .unwrap()
            .iter()
            .filter(|mount| mount.mount_path == "/etc/codex/requirements.toml")
            .collect();
        if let Some(prepared) = request.projections.managed_codex_requirements.clone() {
            let (digest, content) = prepared.into_parts();
            assert_eq!(
                data["requirements.toml"].as_bytes(),
                content.expose(<[u8]>::to_vec)
            );
            assert_eq!(
                Digest::of_bytes(data["requirements.toml"].as_bytes()),
                digest
            );
            assert_eq!(mounts.len(), 1);
            assert_eq!(mounts[0].name, "ssh");
            assert_eq!(mounts[0].sub_path.as_deref(), Some("requirements.toml"));
            assert_eq!(mounts[0].read_only, Some(true));
            let volume = pod
                .volumes
                .as_ref()
                .unwrap()
                .iter()
                .find(|volume| volume.name == "ssh")
                .unwrap();
            let source = volume.config_map.as_ref().unwrap();
            assert_eq!(
                source.name,
                objects.bootstrap.metadata.name.clone().unwrap()
            );
            assert_eq!(source.default_mode, Some(0o444));
        } else {
            assert!(!data.contains_key("requirements.toml"));
            assert!(mounts.is_empty());
        }
        assert_eq!(
            pod.init_containers.as_ref().unwrap()[0]
                .command
                .as_ref()
                .unwrap()[11],
            if attribution.is_some() {
                "present"
            } else {
                "absent"
            }
        );
        let next = recorded(&provider, &request, &objects);
        let bootstrap = handle(&next, ResourceKind::ConfigMap, ResourceScope::Bootstrap).unwrap();
        if let Some(previous) = &prior {
            let old_bootstrap =
                handle(previous, ResourceKind::ConfigMap, ResourceScope::Bootstrap).unwrap();
            assert_eq!(bootstrap.name, old_bootstrap.name);
            assert_ne!(bootstrap.uid, old_bootstrap.uid);
            assert_eq!(bootstrap.owner, objects.owner);
            assert_eq!(bootstrap.intent_digest, objects.intent);
            assert!(previous.lineage_matches(&next, None));
            for retained in previous
                .handles()
                .iter()
                .filter(|handle| handle.kind == ResourceKind::PersistentVolumeClaim)
            {
                assert_eq!(
                    next.handles()
                        .iter()
                        .find(|handle| handle.scope == retained.scope),
                    Some(retained)
                );
            }
        }
        request.prior = Some(next.clone());
        let restart_operation = Id::new(format!("strong-restart-{index}")).unwrap();
        let restart_effect =
            RuntimeEffect::new(&restart_operation, "ensure-workspace", &plan).unwrap();
        let mut restart = build(&provider, &restart_effect, &request).unwrap();
        assert!(!restart.seed_needed);
        assert_eq!(
            restart.bootstrap.metadata.uid.as_deref(),
            Some(bootstrap.uid.as_str())
        );
        assert_eq!(restart.bootstrap.data, objects.bootstrap.data);
        assert_eq!(restart.intent, objects.intent);
        seeded_template(
            &mut restart.workload,
            &layout(r#"["home","opt","workspace"]"#).unwrap(),
            true,
        )
        .unwrap();
        let restarted_pod = restart
            .workload
            .spec
            .as_ref()
            .unwrap()
            .template
            .spec
            .as_ref()
            .unwrap();
        assert!(restarted_pod.init_containers.is_none());
        let restarted_mounts: Vec<_> = restarted_pod.containers[0]
            .volume_mounts
            .as_ref()
            .unwrap()
            .iter()
            .filter(|mount| mount.mount_path == "/etc/codex/requirements.toml")
            .collect();
        assert_eq!(restarted_mounts, mounts);
        let mut foreign = serde_json::to_value(&next).unwrap();
        for handle in foreign["resources"].as_array_mut().unwrap() {
            if handle["scope"] == "bootstrap" {
                handle["uid"] = json!("00000000-0000-0000-0000-000000000089");
            }
        }
        assert!(!next.lineage_matches(&serde_json::from_value(foreign).unwrap(), None));
        prior = Some(next);
    }
    let (plan, request) = request_attribution(
        &provider.deployment,
        "volume",
        "volume",
        "default-allow",
        Some("Example One <one@example.test>"),
    );
    let operation = Id::new("default-requirements").unwrap();
    let effect = RuntimeEffect::new(&operation, "ensure-workspace", &plan).unwrap();
    let objects = build(&provider, &effect, &request).unwrap();
    assert!(
        !objects
            .bootstrap
            .data
            .as_ref()
            .unwrap()
            .contains_key("requirements.toml")
    );
    assert!(
        !objects
            .workload
            .spec
            .as_ref()
            .unwrap()
            .template
            .spec
            .as_ref()
            .unwrap()
            .containers[0]
            .volume_mounts
            .as_ref()
            .unwrap()
            .iter()
            .any(|mount| mount.mount_path == "/etc/codex/requirements.toml")
    );
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn explicit_image_refresh_advances_intent_and_preserves_all_claim_receipts() {
    let (provider, _) = provider(None);
    let (plan, original) = request(&provider.deployment, "volume", "volume");
    let old_operation = Id::new("image-original").unwrap();
    let new_operation = Id::new("image-replacement").unwrap();
    let old_effect = RuntimeEffect::new(&old_operation, "ensure-workspace", &plan).unwrap();
    let new_effect = RuntimeEffect::new(&new_operation, "ensure-workspace", &plan).unwrap();
    let before = build(&provider, &old_effect, &original).unwrap();
    let prior = recorded(&provider, &original, &before);
    for rebuild in [false, true] {
        let mut request = original.clone();
        request.prior = Some(prior.clone());
        request.rebuild = rebuild;
        if !rebuild {
            request.image = ContainerImage::new(format!(
                "registry.example.test/updated@sha256:{}",
                "a".repeat(64)
            ))
            .unwrap();
            request.image_root_layout = Some(
                spacesuit_core::backend::ImageRootLayout::new(
                    request.image.clone(),
                    original
                        .image_root_layout
                        .as_ref()
                        .unwrap()
                        .roots()
                        .to_vec(),
                )
                .unwrap(),
            );
            let mut unadvanced = serde_json::to_value(&prior).unwrap();
            unadvanced["image"] = serde_json::to_value(&request.image).unwrap();
            assert!(!prior.lineage_matches(&serde_json::from_value(unadvanced).unwrap(), None));
        }
        let desired = build(&provider, &new_effect, &request).unwrap();
        assert!(desired.seed_needed);
        assert_ne!(desired.intent, before.intent);
        let next = recorded(&provider, &request, &desired);
        assert!(prior.lineage_matches(&next, None));
        for retained in prior
            .handles()
            .iter()
            .filter(|handle| handle.kind == ResourceKind::PersistentVolumeClaim)
        {
            assert_eq!(
                next.handles()
                    .iter()
                    .find(|handle| handle.scope == retained.scope),
                Some(retained)
            );
        }
        request.prior = Some(next);
        let replay = build(&provider, &new_effect, &request).unwrap();
        assert_eq!(replay.intent, desired.intent);
    }
}

fn reconfiguration_provider(
    workload: StatefulSet,
    bootstrap: Option<ConfigMap>,
    lost_reply: bool,
) -> (KubernetesRuntimeProvider, Arc<Mutex<ReconfigurationApi>>) {
    let deployment: Deployment = serde_json::from_value(crate::test_support::deployment()).unwrap();
    let namespaces = [
        deployment.system_namespace.clone(),
        deployment.workload_namespace.clone(),
        deployment.network_engine.namespace.clone(),
    ];
    let path = format!(
        "/apis/apps/v1/namespaces/{}/statefulsets/{}",
        deployment.workload_namespace.name.as_str(),
        workload.metadata.name.as_deref().unwrap()
    );
    let pod_path = format!(
        "/api/v1/namespaces/{}/pods/{}-0",
        deployment.workload_namespace.name.as_str(),
        workload.metadata.name.as_deref().unwrap()
    );
    let bootstrap_collection = format!(
        "/api/v1/namespaces/{}/configmaps",
        deployment.workload_namespace.name.as_str()
    );
    let bootstrap_path = bootstrap.as_ref().map(|bootstrap| {
        format!(
            "{bootstrap_collection}/{}",
            bootstrap.metadata.name.as_deref().unwrap()
        )
    });
    let state = Arc::new(Mutex::new(ReconfigurationApi {
        workload: serde_json::to_value(workload).unwrap(),
        bootstrap: bootstrap.map(|bootstrap| serde_json::to_value(bootstrap).unwrap()),
        lost_reply,
        ..Default::default()
    }));
    let server_state = state.clone();
    let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
        let state = server_state.clone();
        let namespaces = namespaces.clone();
        let path = path.clone();
        let pod_path = pod_path.clone();
        let bootstrap_collection = bootstrap_collection.clone();
        let bootstrap_path = bootstrap_path.clone();
        async move {
            let (parts, body) = request.into_parts();
            let bytes = body.collect_bytes().await.unwrap();
            let mut state = state.lock().unwrap();
            let mut code = 200;
            let status = |code| json!({"apiVersion":"v1","kind":"Status","status":"Failure","reason":if code == 404 { "NotFound" } else { "ServiceUnavailable" },"code":code});
            let result = if let Some(namespace) = namespaces.iter().find(|namespace| {
                parts.uri.path() == format!("/api/v1/namespaces/{}", namespace.name.as_str())
            }) {
                assert_eq!(parts.method, http::Method::GET);
                json!({"apiVersion":"v1","kind":"Namespace","metadata":{"name":namespace.name,"uid":namespace.uid}})
            } else if Some(parts.uri.path()) == bootstrap_path.as_deref() {
                if parts.method == http::Method::DELETE {
                    assert_eq!(state.workload["spec"]["replicas"], 0);
                    assert_eq!(state.workload["status"]["replicas"], 0);
                    let old = state
                        .bootstrap
                        .take()
                        .expect("delete the existing bootstrap");
                    let deletion: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(deletion["preconditions"]["uid"], old["metadata"]["uid"]);
                    assert_eq!(
                        deletion["preconditions"]["resourceVersion"],
                        old["metadata"]["resourceVersion"]
                    );
                    state.bootstrap_deletions.push(deletion);
                    if state.lost_bootstrap_delete_reply {
                        state.lost_bootstrap_delete_reply = false;
                        code = 503;
                        status(code)
                    } else {
                        old
                    }
                } else {
                    assert_eq!(parts.method, http::Method::GET);
                    state.bootstrap.clone().unwrap_or_else(|| {
                        code = 404;
                        status(code)
                    })
                }
            } else if parts.uri.path() == bootstrap_collection {
                assert_eq!(parts.method, http::Method::POST);
                assert_eq!(state.workload["spec"]["replicas"], 0);
                assert_eq!(state.workload["status"]["replicas"], 0);
                assert!(state.bootstrap.is_none());
                let mut bootstrap: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(bootstrap["immutable"], true);
                assert_eq!(
                    Some(format!(
                        "{bootstrap_collection}/{}",
                        bootstrap["metadata"]["name"].as_str().unwrap()
                    )),
                    bootstrap_path
                );
                state.bootstrap_creations.push(bootstrap.clone());
                bootstrap["metadata"]["uid"] = json!("00000000-0000-0000-0000-000000000088");
                bootstrap["metadata"]["resourceVersion"] = json!("1");
                state.bootstrap = Some(bootstrap.clone());
                if state.lost_bootstrap_create_reply {
                    state.lost_bootstrap_create_reply = false;
                    code = 503;
                    status(code)
                } else {
                    bootstrap
                }
            } else if parts.uri.path() == pod_path {
                assert_eq!(parts.method, http::Method::GET);
                if state.workload["spec"]["replicas"] == 0 {
                    code = 404;
                    status(code)
                } else {
                    assert!(state.primary);
                    let mut pod = state.workload["spec"]["template"].clone();
                    pod["apiVersion"] = json!("v1");
                    pod["kind"] = json!("Pod");
                    pod["metadata"]["name"] = json!(format!(
                        "{}-0",
                        state.workload["metadata"]["name"].as_str().unwrap()
                    ));
                    pod["metadata"]["namespace"] = state.workload["metadata"]["namespace"].clone();
                    pod["metadata"]["uid"] = json!("00000000-0000-0000-0000-000000000099");
                    pod["metadata"]["resourceVersion"] = json!("1");
                    pod["metadata"]["ownerReferences"] = json!([{"apiVersion":"apps/v1","kind":"StatefulSet",
                        "name":state.workload["metadata"]["name"],"uid":state.workload["metadata"]["uid"],"controller":true}]);
                    pod["spec"]["nodeName"] = json!("node-check");
                    pod["status"] = json!({"containerStatuses":[{"name":"environment","image":"fixture",
                        "imageID":"fixture","ready":true,"restartCount":0,"containerID":"containerd://fixture",
                        "state":{"running":{}}}]});
                    pod
                }
            } else {
                assert_eq!(parts.uri.path(), path);
                if parts.method == http::Method::PATCH {
                    let patch: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(patch["metadata"]["uid"], state.workload["metadata"]["uid"]);
                    assert_eq!(
                        patch["metadata"]["resourceVersion"],
                        state.workload["metadata"]["resourceVersion"]
                    );
                    if patch["spec"].get("template").is_some() {
                        if state.workload["spec"]["replicas"] == 1 {
                            let mut completed = state.workload["spec"]["template"].clone();
                            completed["spec"]["initContainers"] = Value::Null;
                            assert_eq!(
                                patch["spec"]["template"], completed,
                                "running template change may only remove completed init"
                            );
                            assert_eq!(patch["spec"]["replicas"], 1);
                        } else {
                            assert_eq!(state.workload["spec"]["replicas"], 0);
                            assert_eq!(state.workload["status"]["replicas"], 0);
                            assert!(
                                state.bootstrap.is_none(),
                                "retire bootstrap before changing the template"
                            );
                        }
                        state.workload["spec"]["template"] = patch["spec"]["template"].clone();
                        let annotations = state.workload["metadata"]["annotations"]
                            .as_object_mut()
                            .unwrap();
                        for (key, value) in patch["metadata"]["annotations"].as_object().unwrap() {
                            if value.is_null() {
                                annotations.remove(key);
                            } else {
                                annotations.insert(key.clone(), value.clone());
                            }
                        }
                        if state.lost_reply {
                            code = 503;
                            state.lost_reply = false;
                        }
                    }
                    state.workload["spec"]["replicas"] = patch["spec"]["replicas"].clone();
                    let version = state.workload["metadata"]["resourceVersion"]
                        .as_str()
                        .unwrap()
                        .parse::<u64>()
                        .unwrap()
                        + 1;
                    state.workload["metadata"]["resourceVersion"] = json!(version.to_string());
                    state.workload["metadata"]["generation"] = json!(version);
                    state.workload["status"] = json!({"replicas":0,"observedGeneration":version});
                    state.patches.push(patch);
                } else {
                    assert_eq!(parts.method, http::Method::GET);
                }
                if code == 200 {
                    state.workload.clone()
                } else {
                    status(code)
                }
            };
            Ok::<_, Infallible>(
                http::Response::builder()
                    .status(code)
                    .body(kube::client::Body::from(
                        serde_json::to_vec(&result).unwrap(),
                    ))
                    .unwrap(),
            )
        }
    });
    let _entered = crate::client::executor().unwrap().enter();
    let client = KubernetesClient {
        api: kube::Client::new(service, "unused"),
        runtime_id: deployment.runtime_id.clone(),
    };
    (
        KubernetesRuntimeProvider::new(client, deployment).unwrap(),
        state,
    )
}

#[test]
fn configuration_update_rotates_bootstrap_while_stopped_and_recovers_lost_replies() {
    let (fixture, _) = provider(None);
    let (plan, mut request) = request(&fixture.deployment, "volume", "volume");
    let original = Id::new("configuration-original").unwrap();
    let updated = Id::new("configuration-updated").unwrap();
    let old_effect = RuntimeEffect::new(&original, "ensure-workspace", &plan).unwrap();
    let new_effect = RuntimeEffect::new(&updated, "ensure-workspace", &plan).unwrap();
    let mut original = build(&fixture, &old_effect, &request).unwrap();
    let prior = recorded(&fixture, &request, &original);
    let workload = handle(&prior, ResourceKind::StatefulSet, ResourceScope::Compute).unwrap();
    seeded_template(
        &mut original.workload,
        &layout(r#"["etc","home","opt","usr","var","workspace"]"#).unwrap(),
        false,
    )
    .unwrap();
    original.workload.metadata.uid = Some(workload.uid.as_str().into());
    original.workload.metadata.resource_version = Some("1".into());
    original.workload.metadata.generation = Some(1);
    original.workload.spec.as_mut().unwrap().replicas = Some(1);
    original.workload.status = Some(decode(json!({"replicas":1,"observedGeneration":1})).unwrap());
    original.bootstrap.metadata.uid = Some(
        handle(&prior, ResourceKind::ConfigMap, ResourceScope::Bootstrap)
            .unwrap()
            .uid
            .as_str()
            .into(),
    );
    original.bootstrap.metadata.resource_version = Some("1".into());
    request.prior = Some(prior);
    request.projections.environment = vec![environment_binding("changed setting")];
    for (image_change, lost_reply) in [
        (false, None),
        (false, Some("delete")),
        (false, Some("template")),
        (false, Some("create")),
        (true, None),
        (true, Some("template")),
    ] {
        if image_change {
            request.image = ContainerImage::new(format!(
                "registry.example.test/updated@sha256:{}",
                "a".repeat(64)
            ))
            .unwrap();
            request.image_root_layout = Some(
                spacesuit_core::backend::ImageRootLayout::new(
                    request.image.clone(),
                    ["etc", "home", "opt", "usr", "var", "workspace"]
                        .map(String::from)
                        .to_vec(),
                )
                .unwrap(),
            );
        }
        let (provider, state) = reconfiguration_provider(
            original.workload.clone(),
            Some(original.bootstrap.clone()),
            lost_reply == Some("template"),
        );
        {
            let mut state = state.lock().unwrap();
            state.lost_bootstrap_delete_reply = lost_reply == Some("delete");
            state.lost_bootstrap_create_reply = lost_reply == Some("create");
        }
        let mut desired = build(&provider, &new_effect, &request).unwrap();
        let result = provider
            .ensure_workload(&new_effect, &request, &mut desired)
            .and_then(|_| ensure(&provider, ResourceKind::ConfigMap, &desired.bootstrap));
        if lost_reply.is_some() {
            assert!(result.unwrap_err().may_have_mutated);
        } else {
            result.unwrap();
        }
        let mut replay = build(&provider, &new_effect, &request).unwrap();
        let updated = provider
            .ensure_workload(&new_effect, &request, &mut replay)
            .unwrap();
        let bootstrap = ensure(&provider, ResourceKind::ConfigMap, &replay.bootstrap).unwrap();
        assert_ne!(bootstrap.metadata.uid, original.bootstrap.metadata.uid);
        assert_eq!(
            receipt(
                &provider.deployment,
                ResourceKind::ConfigMap,
                &bootstrap.metadata
            )
            .unwrap()
            .owner,
            replay.owner
        );
        assert_eq!(
            receipt(
                &provider.deployment,
                ResourceKind::ConfigMap,
                &bootstrap.metadata
            )
            .unwrap()
            .intent_digest,
            replay.intent
        );
        assert_eq!(
            replay.owner.creation_idempotency_key.as_ref(),
            Some(&new_effect.idempotency_key)
        );
        assert_eq!(updated.metadata.uid, original.workload.metadata.uid);
        assert_eq!(
            updated
                .spec
                .as_ref()
                .unwrap()
                .template
                .spec
                .as_ref()
                .unwrap()
                .volumes,
            original
                .workload
                .spec
                .as_ref()
                .unwrap()
                .template
                .spec
                .as_ref()
                .unwrap()
                .volumes
        );
        let pod = updated
            .spec
            .as_ref()
            .unwrap()
            .template
            .spec
            .as_ref()
            .unwrap();
        assert_eq!(pod.init_containers.is_some(), image_change);
        assert_eq!(
            pod.containers[0].image.as_deref(),
            Some(request.image.as_str())
        );
        assert_eq!(
            updated
                .metadata
                .annotations
                .as_ref()
                .unwrap()
                .contains_key(LAYOUT),
            !image_change
        );
        let state = state.lock().unwrap();
        assert_eq!(state.patches.len(), 2);
        assert_eq!(state.bootstrap_deletions.len(), 1);
        assert_eq!(state.bootstrap_creations.len(), 1);
    }
}

#[test]
fn configuration_update_refuses_foreign_bootstrap_before_template_or_file_replacement() {
    let (fixture, _) = provider(None);
    let (plan, mut request) = request(&fixture.deployment, "volume", "volume");
    let operation = Id::new("owned-bootstrap").unwrap();
    let effect = RuntimeEffect::new(&operation, "ensure-workspace", &plan).unwrap();
    let mut original = build(&fixture, &effect, &request).unwrap();
    let prior = recorded(&fixture, &request, &original);
    let workload = handle(&prior, ResourceKind::StatefulSet, ResourceScope::Compute).unwrap();
    seeded_template(
        &mut original.workload,
        &layout(r#"["etc","home","opt","usr","var","workspace"]"#).unwrap(),
        false,
    )
    .unwrap();
    original.workload.metadata.uid = Some(workload.uid.as_str().into());
    original.workload.metadata.resource_version = Some("1".into());
    original.workload.metadata.generation = Some(1);
    original.workload.spec.as_mut().unwrap().replicas = Some(1);
    original.workload.status = Some(decode(json!({"replicas":1,"observedGeneration":1})).unwrap());
    original.bootstrap.metadata.uid = Some("00000000-0000-0000-0000-000000000089".into());
    original.bootstrap.metadata.resource_version = Some("1".into());
    request.prior = Some(prior);
    request.projections.environment = vec![environment_binding("changed setting")];
    let operation = Id::new("refuse-foreign-bootstrap").unwrap();
    let effect = RuntimeEffect::new(&operation, "ensure-workspace", &plan).unwrap();
    let (provider, state) =
        reconfiguration_provider(original.workload, Some(original.bootstrap.clone()), false);
    let mut desired = build(&provider, &effect, &request).unwrap();
    let error = provider
        .ensure_workload(&effect, &request, &mut desired)
        .unwrap_err();
    assert_eq!(error.reason, KubernetesReason::ResourceConflict);
    let state = state.lock().unwrap();
    assert!(state.bootstrap_deletions.is_empty());
    assert!(state.bootstrap_creations.is_empty());
    assert!(
        state
            .patches
            .iter()
            .all(|patch| patch["spec"].get("template").is_none())
    );
    assert_eq!(
        state.bootstrap,
        Some(serde_json::to_value(original.bootstrap).unwrap())
    );
}

#[test]
fn seed_handoff_preserves_mode_specific_pod_lifetime_and_replays_a_lost_reply() {
    for strong in [false, true] {
        let (fixture, _) = provider(None);
        let (plan, request) = request_configuration(
            &fixture.deployment,
            "container",
            "container",
            if strong {
                "default-deny"
            } else {
                "default-allow"
            },
        );
        let normal_layout = request.image_root_layout.as_ref().filter(|_| !strong);
        let operation = Id::new("seed-handoff").unwrap();
        let effect = RuntimeEffect::new(&operation, "ensure-workspace", &plan).unwrap();
        let objects = build(&fixture, &effect, &request).unwrap();
        let prior = recorded(&fixture, &request, &objects);
        let owned = handle(&prior, ResourceKind::StatefulSet, ResourceScope::Compute).unwrap();
        let mut workload = objects.workload.clone();
        workload.metadata.uid = Some(owned.uid.as_str().into());
        workload.metadata.resource_version = Some("1".into());
        workload.metadata.generation = Some(1);
        workload.spec.as_mut().unwrap().replicas = Some(1);
        workload.status = Some(decode(json!({"replicas":1,"observedGeneration":1})).unwrap());
        let message = if strong {
            r#"["home","opt","workspace"]"#
        } else {
            r#"["etc","home","opt","usr","var","workspace"]"#
        };
        let mut pod = Pod {
            metadata: workload
                .spec
                .as_ref()
                .unwrap()
                .template
                .metadata
                .clone()
                .unwrap(),
            spec: workload.spec.as_ref().unwrap().template.spec.clone(),
            status: Some(
                decode(
                    json!({"initContainerStatuses":[{"name":SEED,"image":"fixture",
            "imageID":"fixture","ready":true,"restartCount":0,
            "state":{"terminated":{"exitCode":0,"message":message}}}]}),
                )
                .unwrap(),
            ),
        };
        pod.metadata.namespace = workload.metadata.namespace.clone();
        pod.metadata.name = Some(format!("{}-0", owned.name.as_str()));
        pod.metadata.uid = Some("00000000-0000-0000-0000-000000000098".into());
        pod.metadata.resource_version = Some("1".into());
        if !strong {
            // Kubernetes omits the non-pointer readOnly flag when it is false.
            for mount in pod.spec.as_mut().unwrap().containers[0]
                .volume_mounts
                .as_mut()
                .unwrap()
            {
                if mount.read_only == Some(false) {
                    mount.read_only = None;
                }
            }
            let mut mismatched = pod.clone();
            mismatched
                .status
                .as_mut()
                .unwrap()
                .init_container_statuses
                .as_mut()
                .unwrap()[0]
                .state
                .as_mut()
                .unwrap()
                .terminated
                .as_mut()
                .unwrap()
                .message = Some(r#"["home","opt","workspace"]"#.into());
            let (provider, state) = reconfiguration_provider(workload.clone(), None, false);
            assert_eq!(
                provider
                    .complete_seed(
                        &objects.workload,
                        normal_layout,
                        workload.clone(),
                        mismatched
                    )
                    .unwrap_err()
                    .reason,
                KubernetesReason::StorageUnavailable
            );
            assert!(state.lock().unwrap().patches.is_empty());
            for read_only in [false, true] {
                let mut changed = pod.clone();
                let mount = changed.spec.as_mut().unwrap().containers[0]
                    .volume_mounts
                    .as_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|mount| mount.mount_path == "/opt")
                    .unwrap();
                if read_only {
                    mount.read_only = Some(true);
                } else {
                    mount.sub_path = Some("data/home".into());
                }
                let (provider, state) = reconfiguration_provider(workload.clone(), None, false);
                assert_eq!(
                    provider
                        .complete_seed(&objects.workload, normal_layout, workload.clone(), changed)
                        .unwrap_err()
                        .reason,
                    KubernetesReason::ResourceConflict
                );
                assert!(state.lock().unwrap().patches.is_empty());
            }
        }
        for lost_reply in [false, true] {
            let (provider, state) = reconfiguration_provider(workload.clone(), None, lost_reply);
            state.lock().unwrap().primary = true;
            let result = provider.complete_seed(
                &objects.workload,
                normal_layout,
                workload.clone(),
                pod.clone(),
            );
            let (updated, primary) = if lost_reply {
                assert!(result.unwrap_err().may_have_mutated);
                assert_eq!(state.lock().unwrap().workload["spec"]["replicas"], 1);
                let mut desired = build(&fixture, &effect, &request).unwrap();
                let updated = provider
                    .ensure_workload(&effect, &request, &mut desired)
                    .unwrap();
                let primary = if strong {
                    provider
                        .client
                        .set_compute_running(&provider.deployment, owned, true)
                        .unwrap();
                    provider.wait_environment_pod(owned).unwrap()
                } else {
                    pod.clone()
                };
                provider
                    .complete_seed(&desired.workload, normal_layout, updated, primary)
                    .unwrap()
            } else {
                result.unwrap()
            };
            assert_eq!(updated.metadata.uid, workload.metadata.uid);
            assert_eq!(primary.metadata.uid == pod.metadata.uid, !strong);
            assert_eq!(
                primary.spec.as_ref().unwrap().init_containers.is_some(),
                !strong
            );
            assert!(
                updated
                    .spec
                    .as_ref()
                    .unwrap()
                    .template
                    .spec
                    .as_ref()
                    .unwrap()
                    .init_containers
                    .is_none()
            );
            assert_eq!(
                primary.spec.as_ref().unwrap().volumes,
                pod.spec.as_ref().unwrap().volumes
            );
            assert_eq!(
                state.lock().unwrap().patches.len(),
                if strong { 2 } else { 1 }
            );
        }
    }
}

#[test]
fn normal_realization_requires_layout_for_its_selected_image_before_effects() {
    let (provider, writes) = provider(None);
    let (plan, mut request) = request(&provider.deployment, "container", "container");
    let operation = Id::new("layout-binding").unwrap();
    let effect = RuntimeEffect::new(&operation, "ensure-workspace", &plan).unwrap();
    let saved = request.image_root_layout.take().unwrap();
    assert_eq!(
        build(&provider, &effect, &request).err().unwrap().reason,
        KubernetesReason::StateIncompatible
    );
    request.image_root_layout = Some(saved);
    request.image = ContainerImage::new(format!(
        "registry.example.test/different@{}",
        Digest::of_text("different")
    ))
    .unwrap();
    assert_eq!(
        build(&provider, &effect, &request).err().unwrap().reason,
        KubernetesReason::ResourceConflict
    );
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[test]
fn startup_diagnosis_checks_each_selected_storage_claim() {
    let (fixture, _) = provider(None);
    let (plan, request) = request(&fixture.deployment, "volume", "volume");
    let operation = Id::new("storage-startup").unwrap();
    let effect = RuntimeEffect::new(&operation, "ensure-workspace", &plan).unwrap();
    let objects = build(&fixture, &effect, &request).unwrap();
    let recorded = recorded(&fixture, &request, &objects);
    let workload = handle(&recorded, ResourceKind::StatefulSet, ResourceScope::Compute).unwrap();
    for pending in [
        None,
        Some(ResourceScope::Environment),
        Some(ResourceScope::Workspace),
        Some(ResourceScope::CodexHome),
    ] {
        let mut current = objects.workload.clone();
        current.metadata.uid = Some(workload.uid.as_str().into());
        current.metadata.resource_version = Some("2".into());
        let mut responses = vec![serde_json::to_value(current).unwrap()];
        for mut claim in objects.claims.clone() {
            let saved = recorded
                .handles()
                .iter()
                .find(|handle| {
                    handle.kind == ResourceKind::PersistentVolumeClaim
                        && Some(handle.name.as_str()) == claim.metadata.name.as_deref()
                })
                .unwrap();
            claim.metadata.uid = Some(saved.uid.as_str().into());
            claim.metadata.resource_version = Some("2".into());
            claim.status = Some(
                decode(
                    json!({"phase":if pending == Some(saved.scope) { "Pending" } else { "Bound" }}),
                )
                .unwrap(),
            );
            responses.push(serde_json::to_value(claim).unwrap());
        }
        let (provider, writes) = provider_objects(responses);
        assert_eq!(
            provider
                .check_claim_provisioning(workload)
                .err()
                .map(|error| error.reason),
            pending.map(|_| KubernetesReason::StorageUnavailable)
        );
        assert_eq!(writes.load(Ordering::Relaxed), 0);
    }
}

// TC-CON-BACKEND-KUBERNETES-001: both runtime modes preserve native placement.
#[test]
fn environment_templates_select_the_frozen_native_architecture() {
    use spacesuit_core::operations::TargetArchitecture;
    for architecture in [TargetArchitecture::Arm64, TargetArchitecture::Amd64] {
        for network in ["default-allow", "default-deny"] {
            let (mut provider, _) = provider(None);
            provider.deployment.architecture = Some(architecture);
            let (plan, request) =
                request_configuration(&provider.deployment, "container", "container", network);
            let operation = Id::new("native-placement").unwrap();
            let effect = RuntimeEffect::new(&operation, "launch", &plan).unwrap();
            let objects = build(&provider, &effect, &request).unwrap();
            assert_eq!(
                objects
                    .workload
                    .spec
                    .unwrap()
                    .template
                    .spec
                    .unwrap()
                    .node_selector,
                Some(provider.deployment.node_selector())
            );
        }
    }
}
