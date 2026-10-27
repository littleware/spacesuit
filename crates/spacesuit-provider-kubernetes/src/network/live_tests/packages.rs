//! K23 physical update path: a real official package, durable staging and a
//! new app-server process in the same admitted Pod. No model/thread claim.
use super::*;
use crate::{KubernetesRuntimeProvider, ResourceKind, ResourceScope};
use spacesuit_core::{
    backend::{
        AppServerRequest, CodexUpdateRequest, ContainerImage, DevContainerAttachIdentity,
        ProviderStatus, RuntimeEffect, RuntimePackageActivation, RuntimeProvider, RuntimeResources,
        RuntimeWorkspaceRequest, removal_preview,
    },
    codex::{OfficialCodexRelease, PreparedPackage},
    configuration::ConfigurationDocument,
    operations::{DestructiveOperation, DurabilityScope, TargetArchitecture},
    projections::PreparedProjectionSet,
};
use std::fs;
use zeroize::Zeroizing;

#[test]
#[ignore = "requires explicit local k3d image pins and a verified newer official Codex package"]
fn default_codex_update_stages_while_running_and_activates_in_the_same_pod() {
    let setting = |name| std::env::var(name).expect("explicit package qualification input");
    let connection = crate::RuntimeConnection::new(
        Id::new("package-architecture-check").unwrap(),
        Path::new(&setting("SPACESUIT_K8S_TEST_KUBECONFIG")),
        setting("SPACESUIT_K8S_TEST_CONTEXT"),
    )
    .unwrap();
    let architecture = KubernetesClient::connect(&connection)
        .unwrap()
        .discover_cluster()
        .unwrap()
        .architecture;
    let target = match architecture {
        TargetArchitecture::Amd64 => "x86_64-unknown-linux-musl",
        TargetArchitecture::Arm64 => "aarch64-unknown-linux-musl",
    };
    let release = setting("SPACESUIT_K8S_CODEX_RELEASE");
    let release = OfficialCodexRelease {
        package_url: format!(
            "https://github.com/openai/codex/releases/download/rust-v{release}/codex-package-{target}.tar.gz"
        ),
        release,
        architecture,
        package_digest: Digest::try_from(setting("SPACESUIT_K8S_CODEX_PACKAGE_DIGEST")).unwrap(),
    };
    assert!(release.valid());
    let archive_path = setting("SPACESUIT_K8S_CODEX_PACKAGE_PATH");
    assert_eq!(
        Digest::of_bytes(&fs::read(&archive_path).unwrap()),
        release.package_digest
    );
    let (client, facts, mut deployment, mut cleanup) = installed_engine_fixture("package-check");
    assert_eq!(facts.architecture, architecture);
    let image = ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap();
    let operation = Id::new("package-environment").unwrap();
    let mut owned = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || -> Result<(), crate::KubernetesError> {
            client.prepare_storage(&deployment)?;
            deployment.default_runtime.qualification_digest = client.qualify_installation(
                &deployment,
                &facts,
                &image,
                &Id::new("qualify-package-installation").unwrap(),
            )?;
            let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version":"1", "project":{"name":"provider-package-check"}, "runtime":"qualification",
            "workspace":{"mode":"local-only"},
            "container":{"engine":{"host":"deny","private":{"enabled":false}}}, "network":{"mode":"default-allow"}
        })).unwrap()).unwrap().with_kubernetes_backend(&deployment.backend_configuration()?).unwrap();
            let sources = client.prepare_source_bindings(&deployment, &[])?;
            let discovery = client.discover_runtime(&deployment)?;
            let binding = discovery.plan_binding(&deployment, &sources)?;
            let plan = compile_environment_plan(&configuration, &discovery, &binding);
            let request = RuntimeWorkspaceRequest {
                image_root_layout: (!configuration.network_control_enabled())
                    .then(|| fixture_image_layout(image.as_str())),
                codex_egress: None,
                workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan)
                    .unwrap(),
                configuration,
                environment_instance: Default::default(),
                image: ContainerImage::new(image.as_str()).unwrap(),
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
                    managed_codex_requirements: None,
                },
                prior: None,
                rebuild: false,
                cleanup: None,
            };
            let effect = RuntimeEffect::new(&operation, "realize", &plan).unwrap();
            let failure =
                |error: spacesuit_core::backend::ProviderFailure| crate::KubernetesError {
                    reason: crate::KubernetesReason::StateIncompatible,
                    detail: error
                        .diagnostic
                        .map_or("package environment failed", |diagnostic| diagnostic.detail),
                    may_have_mutated: error.may_have_mutated,
                };
            let provider = KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?;
            let resources = provider
                .realize_environment(&effect, &request)
                .map_err(failure)?
                .payload
                .unwrap();
            owned = Some((provider, plan.clone(), resources.clone()));
            let (provider, _, owned_resources) = owned.as_mut().unwrap();
            let pod_uid = resources
                .handles()
                .iter()
                .find(|handle| {
                    handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute
                })
                .unwrap()
                .uid
                .clone();
            let instance = Id::new("package-check-app-server").unwrap();
            let (current, process) = provider.inspect_codex_process(&resources, &instance)?;
            assert!(
                process.is_none(),
                "workspace realization must leave Codex stopped"
            );
            let started = provider
                .start_app_server(
                    &effect,
                    AppServerRequest::new(
                        resources.clone(),
                        instance.clone(),
                        1,
                        current.runtime_digest.clone(),
                    )
                    .unwrap(),
                )
                .map_err(failure)?;
            started
                .envelope
                .validate_integrity(&started.extension)
                .unwrap();
            let resources = resources.with_observation(&started.extension).unwrap();
            *owned_resources = resources.clone();
            let process = started.payload.expect("explicit initial app-server start");
            assert!(resources.application_ready() && process.running);
            assert_eq!(process.process_generation, 1);
            assert_eq!(
                spacesuit_core::codex::is_newer(&release.release, &current.release),
                Some(true)
            );
            let candidate = PreparedPackage {
                current: current.clone(),
                release: release.clone(),
            };
            let execute = |script| {
                workspace::execute(
                    &client,
                    &deployment,
                    &resources,
                    &["/bin/sh", "-c", script],
                    Zeroizing::default(),
                )
            };
            execute(
                "set -eu; sudo install -m 0755 /usr/bin/jq /usr/local/bin/spacesuit-update-canary; /usr/local/bin/spacesuit-update-canary --version >/dev/null; printf 'workspace-kept\n' > /workspace/update-canary; printf 'home-kept\n' > /home/developer/.codex/update-canary; sync",
            )?;
            assert!(!provider.codex_runtime_is_quiescent(&resources)?);
            let refused = provider
                .activate_runtime_package(
                    &effect,
                    CodexUpdateRequest::new(
                        resources.clone(),
                        current.clone(),
                        release.release.clone(),
                        release.architecture,
                        release.package_digest.clone(),
                        fs::read(&archive_path).unwrap(),
                    )
                    .unwrap(),
                )
                .map_err(failure)?;
            assert_eq!(refused.envelope.status, ProviderStatus::Failed);
            assert!(refused.envelope.receipts.is_empty());
            assert!(matches!(
                refused.payload,
                Some(RuntimePackageActivation::Refused { .. })
            ));
            assert!(
                provider
                    .prepare_codex_package(&resources, &candidate, b"invalid archive".to_vec())
                    .is_err()
            );
            provider.prepare_codex_package(
                &resources,
                &candidate,
                fs::read(&archive_path).unwrap(),
            )?;
            assert_eq!(
                provider.inspect_codex_process(&resources, &instance)?.0,
                current
            );
            assert!(
                provider
                    .publish_codex_package(&resources, &candidate)
                    .is_err()
            );
            assert_eq!(
                provider.inspect_codex_process(&resources, &instance)?.1,
                Some(process.clone())
            );
            eprintln!(
                "package check: running process refused activation; invalid bytes refused; verified newer package staged without changing the runtime"
            );
            let drain =
                KubernetesRuntimeProvider::capture_codex_drain(provider, &resources, &process)?;
            let deadline = Instant::now() + Duration::from_secs(8);
            while !KubernetesRuntimeProvider::drain_codex(provider, &resources, &drain)? {
                assert!(
                    Instant::now() < deadline,
                    "Codex process drain did not finish"
                );
                thread::sleep(Duration::from_millis(25));
            }
            provider
                .stop_app_server(
                    &effect,
                    AppServerRequest::new(
                        resources.clone(),
                        instance.clone(),
                        process.process_generation,
                        current.runtime_digest.clone(),
                    )
                    .unwrap(),
                )
                .map_err(failure)?;
            assert!(provider.codex_runtime_is_quiescent(&resources)?);
            let updated = provider.publish_codex_package(&resources, &candidate)?;
            assert_eq!(updated, candidate.requested());
            let started = provider
                .start_app_server(
                    &effect,
                    AppServerRequest::new(
                        resources.clone(),
                        instance.clone(),
                        process.process_generation + 1,
                        updated.runtime_digest.clone(),
                    )
                    .unwrap(),
                )
                .map_err(failure)?;
            let next = started.payload.unwrap();
            assert!(next.running);
            assert_eq!(next.process_generation, process.process_generation + 1);
            assert!(
                provider
                    .codex_process_lifetime(&resources, &process)
                    .is_err()
            );
            let next_lifetime = provider.codex_process_lifetime(&resources, &next)?;
            let observed = provider.observe_environment(&resources)?;
            assert_eq!(
                observed.compute_instance_id(),
                resources.compute_instance_id()
            );
            assert_eq!(
                observed
                    .handles()
                    .iter()
                    .find(|handle| handle.kind == ResourceKind::Pod
                        && handle.scope == ResourceScope::Compute)
                    .unwrap()
                    .uid,
                pod_uid
            );
            assert_eq!(
                provider.inspect_codex_process(&observed, &instance)?.0,
                updated
            );
            execute(
                "set -eu; /usr/local/bin/spacesuit-update-canary --version >/dev/null; test \"$(cat /workspace/update-canary)\" = workspace-kept; test \"$(cat /home/developer/.codex/update-canary)\" = home-kept",
            )?;
            assert_eq!(
                provider.publish_codex_package(&resources, &candidate)?,
                updated
            );
            assert_eq!(
                provider.codex_process_lifetime(&resources, &next)?,
                next_lifetime
            );
            eprintln!(
                "package check: newer official Codex runs in the same Pod; installed tool, workspace and home survived; completed publication replay kept the new process"
            );
            Ok(())
        },
    ));
    // Failed owned removal must retain its installation identity for recovery.
    cleanup.namespaces.clear();
    let removed = (|| -> Result<(), crate::KubernetesError> {
        if let Some((provider, plan, resources)) = owned.as_mut() {
            let effect = RuntimeEffect::new(&operation, "realize", plan).unwrap();
            let stopped = provider.stop_environment(&effect, resources)?;
            let preview = removal_preview(
                DestructiveOperation::Remove,
                &stopped,
                plan.fingerprint(),
                vec![
                    DurabilityScope::Compute,
                    DurabilityScope::Workspace,
                    DurabilityScope::CodexSession,
                    DurabilityScope::Engine,
                ],
            )
            .map_err(|_| crate::KubernetesError {
                reason: crate::KubernetesReason::StateIncompatible,
                detail: "package fixture removal preview failed",
                may_have_mutated: true,
            })?;
            let removal = Id::new("remove-package-check").unwrap();
            provider.remove_environment_resources(
                &RuntimeEffect::new(&removal, "remove", plan).unwrap(),
                &stopped,
                &preview,
                removal.clone(),
            )?;
            if !KubernetesRuntimeProvider::remaining_resources(provider, &stopped)?.is_empty() {
                return Err(crate::KubernetesError {
                    reason: crate::KubernetesReason::FencingRequired,
                    detail: "package fixture environment removal is incomplete",
                    may_have_mutated: true,
                });
            }
        }
        let targets = client.installation_removal_targets(&deployment)?;
        let nodes = client.node_removal_targets(&deployment)?;
        client.set_installation_removing(&deployment, true)?;
        client.remove_installation_claims(&deployment, &targets)?;
        client.remove_node_files(&deployment, &nodes)?;
        client.stop_node_engine(&deployment, &nodes.engine_uid)?;
        client.remove_installation_namespaces(&deployment, &targets)?;
        client.retire_storage_configuration(&deployment)?;
        Ok(())
    })();
    if let Err(error) = &removed {
        eprintln!("package fixture installation cleanup incomplete: {error}");
    }
    match result {
        Ok(result) => result.expect("real Codex package update did not pass"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
    removed.expect("package fixture installation cleanup incomplete");
}
