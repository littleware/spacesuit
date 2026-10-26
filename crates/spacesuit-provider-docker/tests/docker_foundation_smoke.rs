use spacesuit_provider_docker::{
    DockerProviderRequest as ProviderRequest, DockerProviderResponse as ProviderResponse,
};
use spacesuit_runtime::RemoteTunnel;
use std::{
    collections::BTreeSet,
    fs,
    io::Write as _,
    net::TcpStream,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;
use spacesuit_agent_session::{
    AgentSessionIdentity, Identifier as SessionIdentifier, SessionClient,
};
use spacesuit_core::{
    backend::{ProviderStatus, invoke},
    configuration::{Digest, StorageConfiguration, StorageMode},
    environment::ResourceLimits,
    host_control::{AdmissionObservation, AdmissionSupervisor, Id, Journal, WorkloadGate},
    network_control::{
        AdmissionGatePlan, CodexEgressRequirement, CompiledNetworkControlPlans,
        ContainmentEligibility, DataPlaneFailureMode, DefaultEgress, DnsMode,
        EffectiveNetworkInput, EnforcementAction, EnforcementPlacement, EnforcementRule,
        GatewayPlan, GovernedOrigin, HostPolicyServices, LocalSingleContainerTopology,
        ManagedCodexRoute, ManagedRoutePurpose, NetworkId, NetworkPolicyPlan, NetworkProvider,
        OriginClass, OriginIdentityBinding, PrivateControlIngress, PublicationPlan,
        RemoteAppServerTransport, Timestamp, TlsHandling, UnmatchedTrafficDisposition,
    },
    process::{
        CancellationToken, OutputCapacityReason, SupervisedTermination, SupervisionLimits,
        supervise_child,
    },
    projections::{
        AuthenticationSnapshot, ProjectionMount, RefreshDecision, SecretBytes, SourceVersion,
    },
    workspace::{
        GitRemote, GitRemoteKind, PreparedWorkspace, RemoteWorkspaceIntent, WorkspacePlan,
        WorkspaceRef, WorkspaceRefKind,
    },
};
use spacesuit_provider_docker::{
    AppServerProcess, AppServerRequest, CapturedExecRequest, ContainerImage, DockerCleanupReceipt,
    DockerCleanupScope, DockerEngineAuthorityRequest, DockerEngineDurability,
    DockerFoundationProvider, DockerFoundationRequest, DockerFoundationResponse,
    DockerHostEngineEndpointIdentity, DockerHostEngineRequest, DockerHostNamespace,
    DockerNetworkAdmissionRecord, DockerPrivateEnginePlan, DockerPrivateEngineRequest,
    DockerProduct, DockerRadioSystem, DockerResourceSet, DockerRuntimeSecurityIntent,
    DockerSeccompIntent, DockerTarget, DockerUserNamespaceIntent, EnsureNetworkedWorkspaceRequest,
    EnsureWorkspaceRequest, NetworkAdmissionEvidence, RemoveWorkspaceRequest, RuntimeServiceStatus,
    RuntimeSshReady, local_interface_inventory_digest,
};
use tungstenite::{
    Message,
    client::{IntoClientRequest, client},
    http::HeaderValue,
};
use zeroize::Zeroizing;

const TIMESTAMP: &str = "2026-08-22T12:00:00Z";

fn selected_native_target(context: String) -> DockerTarget {
    let product = match std::env::var("SPACESUIT_WP005_DOCKER_PRODUCT").as_deref() {
        Ok("orbstack") => DockerProduct::OrbStack,
        Ok("docker-desktop") | Err(std::env::VarError::NotPresent) => DockerProduct::DockerDesktop,
        _ => panic!("select docker-desktop or orbstack explicitly"),
    };
    DockerTarget::new(product, context).unwrap()
}

#[test]
#[ignore = "requires SPACESUIT_WP005_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_storage_scopes_preserve_reconfiguration_and_control_deletion() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT").unwrap();
    let image =
        ContainerImage::new(std::env::var("SPACESUIT_WP005_DOCKER_IMAGE").unwrap()).unwrap();
    for (index, storage) in [
        StorageConfiguration {
            workspace: StorageMode::Container,
            codex_home: StorageMode::Container,
        },
        StorageConfiguration {
            workspace: StorageMode::Container,
            codex_home: StorageMode::Volume,
        },
        StorageConfiguration {
            workspace: StorageMode::Volume,
            codex_home: StorageMode::Container,
        },
        StorageConfiguration {
            workspace: StorageMode::Volume,
            codex_home: StorageMode::Volume,
        },
    ]
    .into_iter()
    .enumerate()
    {
        let serial = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let owner = Id::new(format!("wp016-storage-{serial}-{index}")).unwrap();
        let nonce = Id::new("storage-1").unwrap();
        let mut cleanup = OwnedCleanup::new(context.clone(), owner.clone(), nonce.clone());
        let temporary = temporary_directory(serial).with_extension(format!("storage-{index}"));
        fs::create_dir(&temporary).unwrap();
        let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
        let mut provider = DockerFoundationProvider::new(
            DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap(),
        );
        let opposite = |mode| {
            if mode == StorageMode::Container {
                StorageMode::Volume
            } else {
                StorageMode::Container
            }
        };
        // Keep the missing-source retry cell independent; the other storage
        // combinations exercise live file and directory mounts during copy.
        let live_mounts = index != 0;
        let auth_source = temporary.join("synthetic-auth.json");
        let directory_source = temporary.join("synthetic-directory");
        fs::write(&auth_source, "synthetic-auth").unwrap();
        fs::create_dir(&directory_source).unwrap();
        fs::write(directory_source.join("sentinel"), "synthetic-directory").unwrap();
        let mounts = if live_mounts {
            [
                (&auth_source, "/home/developer/.codex/auth.json", true),
                (&directory_source, "/workspace/mounted", false),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, (source, target, writable))| {
                let mut source = source.to_str().unwrap().to_owned();
                if cfg!(windows) {
                    source.replace_range(..1, &source[..1].to_ascii_lowercase());
                }
                serde_json::from_value::<ProjectionMount>(json!({
                    "projectionId": format!("synthetic-bind-{index}"),
                    "targetClaimIdDigest": Digest::of_text(target),
                    "sourcePath": source,
                    "sourcePathDigest": Digest::of_text(&source),
                    "targetPath": target,
                    "writable": writable
                }))
                .unwrap()
            })
            .collect()
        } else {
            Vec::new()
        };
        let base = EnsureWorkspaceRequest::new(
            owner,
            Id::new("environment-1").unwrap(),
            nonce,
            image.clone(),
            "developer",
            PreparedWorkspace::Local(local_plan()),
        )
        .unwrap()
        .with_unrestricted_network()
        .with_projections(mounts, Vec::new())
        .unwrap();
        let initial = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "initial",
            "initial",
            DockerFoundationRequest::EnsureWorkspace(base.clone().with_storage(
                StorageConfiguration {
                    workspace: opposite(storage.workspace),
                    codex_home: opposite(storage.codex_home),
                },
            )),
        ));
        cleanup.track(&initial);
        let mut current = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "start-initial",
            "start-initial",
            DockerFoundationRequest::Start(initial),
        ));
        let contents = exec(
            &mut provider,
            &mut journal,
            "seed",
            current.clone(),
            [
                "sh",
                "-c",
                "set -eu; printf 'tracked\\n' > tracked; printf 'ignored\\nworktrees/\\n' > .gitignore; git add tracked .gitignore; git -c user.name=Test -c user.email=test@example.invalid commit -m test >/dev/null; git worktree add -b worktree-test /workspace/worktrees/secondary >/dev/null; printf 'pending\\n' > worktrees/secondary/worktree-untracked; printf 'dirty\\n' >> tracked; printf 'untracked\\n' > untracked; printf 'ignored\\n' > ignored; mkdir -p /home/developer/.codex/sessions; printf 'history\\n' > /home/developer/.codex/sessions/storage-test",
            ],
        );
        assert_eq!(contents.exit_code, Some(0));
        let original = trim_exec(exec(
            &mut provider,
            &mut journal,
            "original-head",
            current.clone(),
            ["git", "rev-parse", "HEAD"],
        ));
        let name = current.container_name.clone();
        for iteration in 0..2 {
            let inject_copy_failure = index == 0 && iteration == 1;
            if inject_copy_failure {
                assert_eq!(
                    exec(
                        &mut provider,
                        &mut journal,
                        "hide-copy-source",
                        current.clone(),
                        [
                            "mv",
                            "/home/developer/.codex",
                            "/home/developer/.codex-test-recovery"
                        ]
                    )
                    .exit_code,
                    Some(0)
                );
            }
            current = workspace_response(invoke_operation(
                &mut provider,
                &mut journal,
                &format!("stop-{iteration}"),
                "stop",
                DockerFoundationRequest::Stop(current),
            ));
            let prior_id = current.compute_instance_id.clone();
            let mut request = base
                .clone()
                .with_storage(storage)
                .with_prior_resources(current.clone());
            if iteration == 1 {
                request = request
                    .with_prior_replaceable_compute_ownership(current.container_ownership.clone());
            }
            if inject_copy_failure {
                let failed = invoke(
                    &mut provider,
                    &mut journal,
                    TIMESTAMP,
                    TIMESTAMP,
                    bind_request(
                        &DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap(),
                        Id::new("interrupted-transfer").unwrap(),
                        Id::new("interrupted-transfer-key").unwrap(),
                        DockerFoundationRequest::EnsureWorkspace(request.clone()),
                    ),
                )
                .err()
                .expect("an incomplete copy must not be ready");
                assert_eq!(
                    failed.code,
                    spacesuit_core::host_control::HostControlErrorCode::PartialState
                );
                let source = prior_id.as_ref().unwrap().as_str();
                let labels = inspect_labels(&context, ResourceKind::Container, source).unwrap();
                assert_eq!(
                    labels.get("dev.spacesuit.owner"),
                    Some(&current.owner_id.to_string())
                );
                assert_eq!(
                    labels.get("dev.spacesuit.creation-nonce"),
                    Some(&current.creation_nonce.to_string())
                );
                // Repair only the injected missing directory in the exact
                // retained test source, then retry through the normal provider.
                for arguments in [
                    vec!["container", "start", source],
                    vec![
                        "exec",
                        "--user",
                        "developer",
                        source,
                        "sh",
                        "-c",
                        "test -f /workspace/untracked && test -f /home/developer/.codex-test-recovery/sessions/storage-test && mv /home/developer/.codex-test-recovery /home/developer/.codex",
                    ],
                    vec!["container", "stop", "--time", "10", source],
                ] {
                    assert!(
                        Command::new("docker")
                            .args(["--context", &context])
                            .args(arguments)
                            .output()
                            .unwrap()
                            .status
                            .success()
                    );
                }
            }
            let replacement = workspace_response(invoke_operation(
                &mut provider,
                &mut journal,
                &format!("replace-{iteration}"),
                &format!("configuration-{iteration}"),
                DockerFoundationRequest::EnsureWorkspace(request),
            ));
            assert_eq!(replacement.container_name, name);
            assert_ne!(replacement.compute_instance_id, prior_id);
            assert_eq!(
                replacement.volume_name.is_some(),
                storage.workspace == StorageMode::Volume
            );
            assert_eq!(
                replacement.codex_session_volume_name.is_some(),
                storage.codex_home == StorageMode::Volume
            );
            // The predecessor is retained until the replacement record is durable.
            assert!(
                inspect_labels(
                    &context,
                    ResourceKind::Container,
                    prior_id.as_ref().unwrap().as_str()
                )
                .is_some()
            );
            let checkpoint = temporary.join("resources.json");
            let mut file = fs::File::create(&checkpoint).unwrap();
            file.write_all(&serde_json::to_vec(&replacement).unwrap())
                .unwrap();
            file.sync_all().unwrap();
            current = provider.complete_storage_transfer(&replacement).unwrap();
            // A crash after retirement but before saving its acknowledgement
            // retries safely from the same durable pending-transfer record.
            assert_eq!(
                provider.complete_storage_transfer(&replacement).unwrap(),
                current
            );
            current = workspace_response(invoke_operation(
                &mut provider,
                &mut journal,
                &format!("start-{iteration}"),
                "start",
                DockerFoundationRequest::Start(current),
            ));
            assert_eq!(
                trim_exec(exec(
                    &mut provider,
                    &mut journal,
                    &format!("head-{iteration}"),
                    current.clone(),
                    ["git", "rev-parse", "HEAD"]
                )),
                original
            );
            let verified = exec(
                &mut provider,
                &mut journal,
                &format!("data-{iteration}"),
                current.clone(),
                [
                    "sh",
                    "-c",
                    "test \"$(cat tracked)\" = \"$(printf 'tracked\\ndirty')\" && test -f untracked && test -f ignored && test \"$(cat /home/developer/.codex/sessions/storage-test)\" = history && test \"$(git -C worktrees/secondary rev-parse HEAD)\" = \"$(git rev-parse HEAD)\" && test \"$(cat worktrees/secondary/worktree-untracked)\" = pending",
                ],
            );
            assert_eq!(verified.exit_code, Some(0), "storage mode {storage:?}");
            if live_mounts {
                assert_eq!(fs::read_to_string(&auth_source).unwrap(), "synthetic-auth");
                assert_eq!(
                    fs::read_to_string(directory_source.join("sentinel")).unwrap(),
                    "synthetic-directory"
                );
                assert_eq!(exec(&mut provider, &mut journal, &format!("live-bind-{iteration}"), current.clone(),
                    ["sh", "-c", "test \"$(cat /home/developer/.codex/auth.json)\" = synthetic-auth && test \"$(cat /workspace/mounted/sentinel)\" = synthetic-directory && ! touch /workspace/mounted/denied"])
                    .exit_code, Some(0));
            }
        }
        current = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "stop-reuse",
            "stop",
            DockerFoundationRequest::Stop(current),
        ));
        let reused = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "reuse",
            "settings-only",
            DockerFoundationRequest::EnsureWorkspace(
                base.clone()
                    .with_storage(storage)
                    .with_prior_resources(current.clone()),
            ),
        ));
        assert_eq!(reused.compute_instance_id, current.compute_instance_id);
        // An external delete removes only this exact disposable compute object.
        assert_eq!(
            inspect_labels(&context, ResourceKind::Container, &current.container_name)
                .unwrap()
                .get("dev.spacesuit.owner"),
            Some(&current.owner_id.to_string())
        );
        assert!(
            Command::new("docker")
                .args([
                    "--context",
                    &context,
                    "container",
                    "rm",
                    current.compute_instance_id.as_ref().unwrap().as_str()
                ])
                .output()
                .unwrap()
                .status
                .success()
        );
        let recreated = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "after-delete",
            "current-configuration",
            DockerFoundationRequest::EnsureWorkspace(
                base.clone()
                    .with_storage(storage)
                    .with_prior_resources(current.clone()),
            ),
        ));
        assert_eq!(recreated.container_name, name);
        assert_ne!(recreated.compute_instance_id, current.compute_instance_id);
        let recreated = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "start-deleted",
            "start",
            DockerFoundationRequest::Start(recreated),
        ));
        for (scope, mode, path) in [
            ("workspace", storage.workspace, "/workspace/untracked"),
            (
                "codex",
                storage.codex_home,
                "/home/developer/.codex/sessions/storage-test",
            ),
        ] {
            let result = exec(
                &mut provider,
                &mut journal,
                &format!("deleted-{scope}"),
                recreated.clone(),
                ["test", "-f", path],
            );
            assert_eq!(
                result.exit_code,
                Some(if mode == StorageMode::Volume { 0 } else { 1 }),
                "{storage:?} {scope}"
            );
        }
        if index == 3 {
            let stopped = workspace_response(invoke_operation(
                &mut provider,
                &mut journal,
                "stop-before-scope-reset",
                "stop",
                DockerFoundationRequest::Stop(recreated),
            ));
            let old_id = stopped.compute_instance_id.as_ref().unwrap().as_str();
            assert_eq!(
                inspect_labels(&context, ResourceKind::Container, old_id)
                    .unwrap()
                    .get("dev.spacesuit.owner"),
                Some(&stopped.owner_id.to_string())
            );
            assert!(
                Command::new("docker")
                    .args(["--context", &context, "container", "rm", old_id])
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
            let fresh = workspace_response(invoke_operation(
                &mut provider,
                &mut journal,
                "fresh-container-scopes",
                "container-storage-after-delete",
                DockerFoundationRequest::EnsureWorkspace(
                    base.with_storage(StorageConfiguration {
                        workspace: StorageMode::Container,
                        codex_home: StorageMode::Container,
                    })
                    .with_prior_resources(stopped.clone()),
                ),
            ));
            assert!(fresh.pending_storage_predecessor.is_some());
            let mut checkpoint = fs::File::create(temporary.join("resources.json")).unwrap();
            checkpoint
                .write_all(&serde_json::to_vec(&fresh).unwrap())
                .unwrap();
            checkpoint.sync_all().unwrap();
            let fresh = provider.complete_storage_transfer(&fresh).unwrap();
            for name in [
                stopped.volume_name.as_ref().unwrap(),
                stopped.codex_session_volume_name.as_ref().unwrap(),
            ] {
                assert!(inspect_labels(&context, ResourceKind::Volume, name).is_none());
            }
            let fresh = workspace_response(invoke_operation(
                &mut provider,
                &mut journal,
                "start-fresh-container-scopes",
                "start",
                DockerFoundationRequest::Start(fresh),
            ));
            assert_eq!(exec(&mut provider, &mut journal, "fresh-scope-data", fresh,
                ["sh", "-c", "test ! -e /workspace/untracked && test ! -e /home/developer/.codex/sessions/storage-test"])
                .exit_code, Some(0));
        }
        drop(provider);
        drop(journal);
        cleanup.finish();
        fs::remove_dir_all(temporary).unwrap();
    }
}

/// TC-ACC-NETWORK-CONTROL-001: time the real closed-start/read-back path and
/// prove admitted execution across retained starts, using only owned resources.
#[test]
#[ignore = "requires the network-capable project image and an explicitly selected Docker Desktop context"]
fn native_network_launch_readback_timing() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT").unwrap();
    let image =
        ContainerImage::new(std::env::var("SPACESUIT_WP005_DOCKER_IMAGE").unwrap()).unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp026-readback-{serial}")).unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let temporary = temporary_directory(serial).with_extension("readback-timing");
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target);
    let plans = wp010_network_plans(image.digest(), false, false);
    let services = HostPolicyServices::start(&plans.policy).unwrap();
    let base = EnsureWorkspaceRequest::new(
        owner,
        Id::new("environment-1").unwrap(),
        nonce,
        image.clone(),
        "developer",
        PreparedWorkspace::Local(local_plan()),
    )
    .unwrap()
    .with_storage(StorageConfiguration {
        workspace: StorageMode::Container,
        codex_home: StorageMode::Container,
    });
    let mut retained = None;
    for sample in 0..6 {
        let mut request = EnsureNetworkedWorkspaceRequest::new(
            base.clone(),
            plans.clone(),
            services.binding().clone(),
            NetworkAdmissionEvidence {
                admission_nonce_digest: Digest::of_text(&format!("readback-{sample}")),
                supervisor_identity_digest: image.admission_supervisor_identity(),
                tls_evidence_id: Id::new(format!("tls-{sample}")).unwrap(),
                observed_at: Timestamp::new(jiff::Timestamp::now().to_string()).unwrap(),
            },
        )
        .unwrap();
        request.retained_resources = retained;
        let started = Instant::now();
        let operation = format!("start-{sample}");
        let networked = networked_workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            &operation,
            &operation,
            DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(request)),
        ));
        let installed = started.elapsed();
        cleanup.track(&networked.resources);
        let mut admission = AdmissionSupervisor::from_journal(journal.records());
        provider
            .open_operational_network_admission(
                Id::new(format!("admit-{sample}")).unwrap(),
                &networked,
                services.health_handle(),
                &mut admission,
                &mut journal,
            )
            .unwrap();
        let admitted = started.elapsed();
        assert_eq!(
            exec(
                &mut provider,
                &mut journal,
                &format!("work-{sample}"),
                networked.resources.clone(),
                [
                    "sh",
                    "-c",
                    "printf ready > /workspace/readback-ready && test -s /workspace/readback-ready"
                ],
            )
            .exit_code,
            Some(0),
        );
        println!(
            "network-start sample={sample} retained={} install_ms={} admission_ms={} exec_ready_ms={}",
            sample != 0,
            installed.as_millis(),
            (admitted - installed).as_millis(),
            started.elapsed().as_millis(),
        );
        let operation = format!("stop-{sample}");
        retained = Some(workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            &operation,
            &operation,
            DockerFoundationRequest::Stop(networked.resources),
        )));
    }
    drop(provider);
    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

#[test]
#[ignore = "requires the network-capable project image and an explicitly selected Docker Desktop context"]
fn native_storage_replacement_requires_fresh_network_admission() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT").unwrap();
    let image =
        ContainerImage::new(std::env::var("SPACESUIT_WP005_DOCKER_IMAGE").unwrap()).unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp016-admission-{serial}")).unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let temporary = temporary_directory(serial).with_extension("storage-admission");
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target);
    let plans = wp010_network_plans(image.digest(), false, false);
    let services = HostPolicyServices::start(&plans.policy).unwrap();
    let base = EnsureWorkspaceRequest::new(
        owner,
        Id::new("environment-1").unwrap(),
        nonce,
        image.clone(),
        "developer",
        PreparedWorkspace::Local(local_plan()),
    )
    .unwrap()
    .with_storage(StorageConfiguration {
        workspace: StorageMode::Container,
        codex_home: StorageMode::Container,
    });
    let request = |workspace, sequence| {
        EnsureNetworkedWorkspaceRequest::new(
            workspace,
            plans.clone(),
            services.binding().clone(),
            NetworkAdmissionEvidence {
                admission_nonce_digest: Digest::of_text(&format!("storage-admission-{sequence}")),
                supervisor_identity_digest: image.admission_supervisor_identity(),
                tls_evidence_id: Id::new(format!("storage-tls-{sequence}")).unwrap(),
                observed_at: Timestamp::new(jiff::Timestamp::now().to_string()).unwrap(),
            },
        )
        .unwrap()
    };
    let first = networked_workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "first",
        "first",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(request(base.clone(), 1))),
    ));
    cleanup.track(&first.resources);
    let mut admission = AdmissionSupervisor::from_journal(journal.records());
    provider
        .open_operational_network_admission(
            Id::new("open-first").unwrap(),
            &first,
            services.health_handle(),
            &mut admission,
            &mut journal,
        )
        .unwrap();
    let sentinels = exec(
        &mut provider,
        &mut journal,
        "sentinels",
        first.resources.clone(),
        [
            "sh",
            "-c",
            "touch /workspace/retained; mkdir -p /home/developer/.codex/sessions; touch /home/developer/.codex/sessions/retained",
        ],
    );
    assert_eq!(
        sentinels.exit_code,
        Some(0),
        "{}",
        String::from_utf8_lossy(&sentinels.stderr)
    );
    let stopped = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-first",
        "stop",
        DockerFoundationRequest::Stop(first.resources.clone()),
    ));
    let changed = base
        .with_prior_resources(stopped.clone())
        .with_runtime_resources(ResourceLimits {
            cpu_milli: 1_250,
            memory_bytes: 805_306_368,
            process_limit: 321,
            storage_bytes: 2_147_483_648,
        })
        .unwrap();
    let mut next_request = request(changed.clone(), 2);
    next_request.retained_resources = Some(stopped.clone());
    let interrupted = networked_workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "replacement",
        "changed-container-resources",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(next_request)),
    ));
    // Lose the controller after transfer and namespace creation, before the
    // successful replacement is acknowledged or admitted. The old source
    // record must recover this partial graph and require another fresh epoch.
    drop(provider);
    let mut provider = DockerFoundationProvider::new(
        DockerTarget::new(DockerProduct::DockerDesktop, cleanup.context.clone()).unwrap(),
    );
    let mut retry_request = request(changed, 3);
    retry_request.retained_resources = Some(stopped);
    let replacement = networked_workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "replacement-retry",
        "replacement-after-controller-loss",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(retry_request)),
    ));
    assert_ne!(
        replacement.resources.compute_instance_id,
        interrupted.resources.compute_instance_id
    );
    assert_ne!(
        replacement.receipt.admission_binding,
        interrupted.receipt.admission_binding
    );
    assert_eq!(
        replacement.resources.container_name,
        first.resources.container_name
    );
    assert_ne!(
        replacement.resources.compute_instance_id,
        first.resources.compute_instance_id
    );
    assert_ne!(
        replacement.receipt.admission_binding,
        first.receipt.admission_binding
    );
    let denied = invoke(
        &mut provider,
        &mut journal,
        TIMESTAMP,
        TIMESTAMP,
        bind_request(
            &DockerTarget::new(DockerProduct::DockerDesktop, cleanup.context.clone()).unwrap(),
            Id::new("before-admission").unwrap(),
            Id::new("before-admission-key").unwrap(),
            DockerFoundationRequest::Exec(
                CapturedExecRequest::new(replacement.resources.clone(), vec!["true".to_owned()])
                    .unwrap(),
            ),
        ),
    )
    .unwrap();
    assert_eq!(denied.envelope.status, ProviderStatus::Failed);
    let mut admission = AdmissionSupervisor::from_journal(journal.records());
    assert!(
        provider
            .open_operational_network_admission(
                Id::new("reject-interrupted-admission").unwrap(),
                &interrupted,
                services.health_handle(),
                &mut admission,
                &mut journal,
            )
            .is_err()
    );
    provider
        .open_operational_network_admission(
            Id::new("open-replacement").unwrap(),
            &replacement,
            services.health_handle(),
            &mut admission,
            &mut journal,
        )
        .unwrap();
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "retained",
            replacement.resources.clone(),
            [
                "sh",
                "-c",
                "test -f /workspace/retained && test -f /home/developer/.codex/sessions/retained"
            ]
        )
        .exit_code,
        Some(0)
    );
    let checkpoint = temporary.join("resources.json");
    let mut file = fs::File::create(checkpoint).unwrap();
    file.write_all(&serde_json::to_vec(&replacement.resources).unwrap())
        .unwrap();
    file.sync_all().unwrap();
    let resources = provider
        .complete_storage_transfer(&replacement.resources)
        .unwrap();
    invoke_operation(
        &mut provider,
        &mut journal,
        "stop-final",
        "stop-final",
        DockerFoundationRequest::Stop(resources),
    );
    drop(provider);
    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

#[test]
#[ignore = "requires SPACESUIT_WP005_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_docker_foundation_preserves_the_local_workspace() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP005_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP005_DOCKER_IMAGE")
            .expect("SPACESUIT_WP005_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp005-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = selected_native_target(context.clone());
    let mut cleanup = FoundationCleanup::new(context, owner.clone(), nonce.clone());
    let journal_directory = temporary_directory(serial);
    fs::create_dir(&journal_directory).unwrap();
    let mut journal = Journal::open(journal_directory.join("operations.jsonl")).unwrap();
    let plan = local_plan();

    let mut provider = DockerFoundationProvider::new(target.clone());
    let discovery = invoke_operation(
        &mut provider,
        &mut journal,
        "discover-1",
        "discover-target",
        DockerFoundationRequest::Discover,
    );
    let machine = match discovery.payload {
        DockerFoundationResponse::Discovery(value) => {
            assert_eq!(value.target.fingerprint(), target.fingerprint());
            assert_eq!(value.runtime.target_fingerprint, *target.fingerprint());
            assert!(!value.runtime.version.is_empty());
            assert!(!value.runtime.engine_api.is_empty());
            assert!(!value.runtime.storage_driver.is_empty());
            match value.runtime.host_architecture {
                spacesuit_core::operations::TargetArchitecture::Arm64 => "aarch64",
                spacesuit_core::operations::TargetArchitecture::Amd64 => "x86_64",
            }
        }
        _ => panic!("provider did not return Docker discovery"),
    };
    let first = invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-1",
        "ensure-workspace",
        DockerFoundationRequest::EnsureWorkspace(
            EnsureWorkspaceRequest::new(
                owner.clone(),
                environment.clone(),
                nonce.clone(),
                image.clone(),
                "developer",
                PreparedWorkspace::Local(plan.clone()),
            )
            .unwrap()
            .with_unrestricted_network(),
        ),
    );
    let resources = workspace_response(first);
    cleanup.capture(&resources).unwrap();
    assert!(!resources.running);

    let started = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-1",
        "start-workspace",
        DockerFoundationRequest::Start(resources),
    ));
    assert!(started.running);

    let branch = exec(
        &mut provider,
        &mut journal,
        "exec-branch",
        started.clone(),
        ["git", "symbolic-ref", "--short", "HEAD"],
    );
    assert_eq!(branch.exit_code, Some(0));
    assert_eq!(branch.stdout, b"main\n");

    let remotes = exec(
        &mut provider,
        &mut journal,
        "exec-remotes",
        started.clone(),
        ["git", "remote"],
    );
    assert_eq!(remotes.exit_code, Some(0));
    assert!(remotes.stdout.is_empty());

    let touched = exec(
        &mut provider,
        &mut journal,
        "exec-touch",
        started.clone(),
        [
            "sh",
            "-ec",
            &format!(
                "test \"$(uname -m)\" = {machine}; codex --version; printf 'echo $((20 + 22))\\n' > /workspace/wp005-persistence-sentinel; test \"$(sh /workspace/wp005-persistence-sentinel)\" = 42"
            ),
        ],
    );
    assert_eq!(touched.exit_code, Some(0));

    let stopped = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-1",
        "stop-workspace",
        DockerFoundationRequest::Stop(started),
    ));
    assert!(!stopped.running);
    drop(provider);

    let mut restarted_provider = DockerFoundationProvider::new(target);
    let inspected = workspace_response(invoke_operation(
        &mut restarted_provider,
        &mut journal,
        "inspect-1",
        "inspect-workspace",
        DockerFoundationRequest::Inspect(stopped.clone()),
    ));
    assert!(!inspected.running);
    let restarted = workspace_response(invoke_operation(
        &mut restarted_provider,
        &mut journal,
        "start-2",
        "start-workspace",
        DockerFoundationRequest::Start(inspected),
    ));
    let persisted = exec(
        &mut restarted_provider,
        &mut journal,
        "exec-persisted",
        restarted.clone(),
        [
            "sh",
            "-ec",
            "test \"$(sh /workspace/wp005-persistence-sentinel)\" = 42",
        ],
    );
    assert_eq!(persisted.exit_code, Some(0));

    let literal = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(
                &restarted,
                &[
                    "printf".to_owned(),
                    "%s".to_owned(),
                    "literal && never-a-shell".to_owned(),
                ],
            )
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_secs(5)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(literal.termination, SupervisedTermination::Natural);
    assert_eq!(literal.stdout, b"literal && never-a-shell");

    let no_tty = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(&restarted, &["tty".to_owned()])
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_secs(5)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(no_tty.termination, SupervisedTermination::Natural);
    assert!(String::from_utf8_lossy(&no_tty.stdout).contains("not a tty"));

    let bounded = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(
                &restarted,
                &[
                    "head".to_owned(),
                    "-c".to_owned(),
                    "65536".to_owned(),
                    "/dev/zero".to_owned(),
                ],
            )
            .unwrap(),
        None,
        SupervisionLimits::new(1024, 2048, Duration::from_secs(5)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(
        bounded.termination,
        SupervisedTermination::Backpressure(OutputCapacityReason::BufferCapacityExhausted)
    );
    assert_eq!(bounded.retained_bytes, 1024);

    let timed_out = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(&restarted, &["sleep".to_owned(), "10".to_owned()])
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_millis(30)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(timed_out.termination, SupervisedTermination::TimedOut);

    let cancellation = CancellationToken::default();
    let trigger = cancellation.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        trigger.cancel();
    });
    let cancelled = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(&restarted, &["sleep".to_owned(), "10".to_owned()])
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_secs(5)),
        cancellation,
    )
    .unwrap();
    canceller.join().unwrap();
    assert_eq!(cancelled.termination, SupervisedTermination::Cancelled);

    let remaining_processes = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(
                &restarted,
                &["ps".to_owned(), "-eo".to_owned(), "args=".to_owned()],
            )
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_secs(5)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(
        remaining_processes.termination,
        SupervisedTermination::Natural
    );
    assert!(
        !String::from_utf8_lossy(&remaining_processes.stdout)
            .lines()
            .any(|line| line.trim() == "sleep 10"),
        "timed-out or cancelled container process was left running"
    );

    let reused = workspace_response(invoke_operation(
        &mut restarted_provider,
        &mut journal,
        "ensure-2",
        "ensure-workspace",
        DockerFoundationRequest::EnsureWorkspace(
            EnsureWorkspaceRequest::new(
                owner,
                environment,
                nonce,
                image,
                "developer",
                PreparedWorkspace::Local(plan),
            )
            .unwrap()
            .with_unrestricted_network(),
        ),
    ));
    assert_eq!(reused.volume_ownership, restarted.volume_ownership);
    assert_eq!(reused.container_ownership, restarted.container_ownership);

    let stopped = workspace_response(invoke_operation(
        &mut restarted_provider,
        &mut journal,
        "stop-2",
        "stop-workspace",
        DockerFoundationRequest::Stop(reused),
    ));
    let receipt = cleanup_response(invoke_operation(
        &mut restarted_provider,
        &mut journal,
        "remove-1",
        "remove-workspace",
        DockerFoundationRequest::Remove(
            RemoveWorkspaceRequest::new(
                stopped.clone(),
                Id::new("remove-authorization-1").unwrap(),
                [DockerCleanupScope::Compute, DockerCleanupScope::Workspace],
            )
            .unwrap(),
        ),
    ));
    assert_eq!(
        receipt.removed_resources,
        vec![
            stopped.container_ownership,
            stopped
                .network_ownership
                .expect("the owned environment network is removed"),
            stopped.volume_ownership.unwrap(),
        ]
    );

    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(journal_directory).unwrap();
}

#[test]
#[ignore = "requires the WP-005 image, public Git source, exact commit, and selected Docker context"]
fn native_docker_acquires_and_preserves_a_public_remote_workspace() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP005_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP005_DOCKER_IMAGE")
            .expect("SPACESUIT_WP005_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let remote = std::env::var("SPACESUIT_WP005_PUBLIC_REMOTE")
        .expect("SPACESUIT_WP005_PUBLIC_REMOTE is required");
    let branch = std::env::var("SPACESUIT_WP005_PUBLIC_BRANCH")
        .expect("SPACESUIT_WP005_PUBLIC_BRANCH is required");
    let commit = std::env::var("SPACESUIT_WP005_PUBLIC_COMMIT")
        .expect("SPACESUIT_WP005_PUBLIC_COMMIT is required");
    let requested_ref = match std::env::var("SPACESUIT_WP005_PUBLIC_REF_MODE").as_deref() {
        Ok("default") => None,
        Ok("explicit") | Err(_) => {
            Some(WorkspaceRef::new(WorkspaceRefKind::Branch, &branch).unwrap())
        }
        Ok(value) => panic!("unsupported SPACESUIT_WP005_PUBLIC_REF_MODE {value}"),
    };
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp005-remote-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let mut cleanup = OwnedCleanup::new(context.clone(), owner.clone(), nonce.clone());
    let temporary = temporary_directory(serial);
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let intent = RemoteWorkspaceIntent::new(
        "workspace-remote",
        GitRemote::parse(GitRemoteKind::Https, &remote).unwrap(),
        None,
        requested_ref,
        false,
        false,
    )
    .unwrap();
    let request = EnsureWorkspaceRequest::new(
        owner,
        environment,
        nonce,
        image.clone(),
        "developer",
        PreparedWorkspace::Remote(intent),
    )
    .unwrap()
    .with_unrestricted_network();
    let mut provider = DockerFoundationProvider::new(target.clone());
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-remote-1",
        "ensure-public-remote",
        DockerFoundationRequest::EnsureWorkspace(request.clone()),
    ));
    cleanup.track(&resources);
    let started = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-remote-1",
        "start-public-remote",
        DockerFoundationRequest::Start(resources),
    ));
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "remote-origin",
            started.clone(),
            ["git", "remote", "get-url", "origin"],
        )),
        remote.as_bytes()
    );
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "remote-head",
            started.clone(),
            ["git", "rev-parse", "HEAD"],
        )),
        commit.as_bytes()
    );
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "remote-branch",
            started.clone(),
            ["git", "symbolic-ref", "--short", "HEAD"],
        )),
        branch.as_bytes()
    );
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "remote-dirty",
            started.clone(),
            ["touch", "/workspace/wp005-remote-dirty"],
        )
        .exit_code,
        Some(0)
    );
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "remote-commit",
            started.clone(),
            [
                "git",
                "-C",
                "/workspace",
                "-c",
                "user.name=Spacesuit Test",
                "-c",
                "user.email=spacesuit-test@example.invalid",
                "commit",
                "--allow-empty",
                "-m",
                "preserved workspace commit",
            ],
        )
        .exit_code,
        Some(0)
    );
    let advanced_commit = trim_exec(exec(
        &mut provider,
        &mut journal,
        "advanced-remote-head",
        started.clone(),
        ["git", "rev-parse", "HEAD"],
    ));
    assert_ne!(advanced_commit, commit.as_bytes());
    let stopped = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-remote-1",
        "stop-public-remote",
        DockerFoundationRequest::Stop(started),
    ));
    let preserved_workspace = stopped.volume_ownership.clone().unwrap();
    let preserved_session = stopped.codex_session_volume_ownership.clone().unwrap();
    let receipt = cleanup_response(invoke_operation(
        &mut provider,
        &mut journal,
        "remove-remote-compute-1",
        "remove-public-remote-compute",
        DockerFoundationRequest::Remove(
            RemoveWorkspaceRequest::new(
                stopped,
                Id::new("remove-remote-compute-authorization-1").unwrap(),
                [DockerCleanupScope::Compute],
            )
            .unwrap(),
        ),
    ));
    assert!(
        receipt
            .removed_resources
            .iter()
            .all(|ownership| ownership != &preserved_workspace && ownership != &preserved_session)
    );
    drop(provider);

    let mut provider = DockerFoundationProvider::new(target);
    let reused = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-remote-2",
        "ensure-public-remote",
        DockerFoundationRequest::EnsureWorkspace(request.clone()),
    ));
    assert_eq!(
        reused.volume_ownership.as_ref().unwrap(),
        &preserved_workspace
    );
    assert_eq!(
        reused.codex_session_volume_ownership.as_ref().unwrap(),
        &preserved_session
    );
    let restarted = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-remote-2",
        "restart-public-remote",
        DockerFoundationRequest::Start(reused),
    ));
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "remote-dirty-preserved",
            restarted.clone(),
            ["test", "-f", "/workspace/wp005-remote-dirty"],
        )
        .exit_code,
        Some(0)
    );
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "advanced-remote-head-preserved",
            restarted.clone(),
            ["git", "rev-parse", "HEAD"],
        )),
        advanced_commit
    );
    let stopped = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-remote-2",
        "stop-reused-public-remote",
        DockerFoundationRequest::Stop(restarted),
    ));
    let receipt = cleanup_response(invoke_operation(
        &mut provider,
        &mut journal,
        "remove-remote-workspace-1",
        "remove-public-remote-workspace",
        DockerFoundationRequest::Remove(
            RemoveWorkspaceRequest::new(
                stopped,
                Id::new("remove-remote-workspace-authorization-1").unwrap(),
                [DockerCleanupScope::Compute, DockerCleanupScope::Workspace],
            )
            .unwrap(),
        ),
    ));
    assert!(
        receipt
            .removed_resources
            .iter()
            .all(|ownership| ownership != &preserved_session)
    );

    let recreated = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-remote-3",
        "recreate-public-remote-workspace",
        DockerFoundationRequest::EnsureWorkspace(request),
    ));
    assert_eq!(
        recreated.codex_session_volume_ownership.as_ref().unwrap(),
        &preserved_session
    );
    let recreated = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-remote-3",
        "start-recreated-public-remote-workspace",
        DockerFoundationRequest::Start(recreated),
    ));
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "recreated-remote-head",
            recreated.clone(),
            ["git", "rev-parse", "HEAD"],
        )),
        commit.as_bytes()
    );
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "recreated-remote-is-clean",
            recreated.clone(),
            ["test", "!", "-e", "/workspace/wp005-remote-dirty"],
        )
        .exit_code,
        Some(0)
    );
    cleanup.track(&recreated);
    drop(provider);
    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();

    let failed_owner = Id::new(format!("wp005-failed-{serial}")).unwrap();
    let failed_nonce = Id::new("creation-1").unwrap();
    let mut failed_cleanup = OwnedCleanup::new(context, failed_owner.clone(), failed_nonce.clone());
    let failed_temporary = temporary_directory(serial + 1);
    fs::create_dir(&failed_temporary).unwrap();
    let mut failed_journal = Journal::open(failed_temporary.join("operations.jsonl")).unwrap();
    let failed_request = EnsureWorkspaceRequest::new(
        failed_owner.clone(),
        Id::new("environment-1").unwrap(),
        failed_nonce.clone(),
        image,
        "developer",
        PreparedWorkspace::Remote(
            RemoteWorkspaceIntent::new(
                "workspace-failed",
                GitRemote::parse(GitRemoteKind::Https, "https://127.0.0.1:1/missing.git").unwrap(),
                None,
                Some(WorkspaceRef::new(WorkspaceRefKind::Commit, &commit).unwrap()),
                false,
                false,
            )
            .unwrap(),
        ),
    )
    .unwrap()
    .with_unrestricted_network();
    assert!(
        invoke(
            &mut DockerFoundationProvider::new(
                DockerTarget::new(DockerProduct::DockerDesktop, failed_cleanup.context.clone(),)
                    .unwrap()
            ),
            &mut failed_journal,
            TIMESTAMP,
            TIMESTAMP,
            bind_request(
                &DockerTarget::new(DockerProduct::DockerDesktop, failed_cleanup.context.clone())
                    .unwrap(),
                Id::new("ensure-failed-remote").unwrap(),
                Id::new("ensure-failed-remote-key").unwrap(),
                DockerFoundationRequest::EnsureWorkspace(failed_request)
            ),
        )
        .is_err()
    );
    assert_eq!(
        list_owned(
            &failed_cleanup.context,
            ResourceKind::Volume,
            &failed_owner,
            &failed_nonce,
        )
        .len(),
        1
    );
    assert!(
        list_owned(
            &failed_cleanup.context,
            ResourceKind::Container,
            &failed_owner,
            &failed_nonce,
        )
        .is_empty()
    );
    drop(failed_journal);
    failed_cleanup.finish();
    fs::remove_dir_all(failed_temporary).unwrap();
}

#[test]
// TC-ACC-WORKSPACE-001: shallow non-default branches retain ordinary Git tracking.
#[ignore = "requires a non-default SSH Git branch, the WP-008 image, and a selected Docker context"]
fn native_docker_acquires_an_ssh_workspace_with_a_pinned_host_key() {
    let context = std::env::var("SPACESUIT_WP008_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP008_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP008_DOCKER_IMAGE")
            .expect("SPACESUIT_WP008_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let remote = std::env::var("SPACESUIT_WP008_SSH_REMOTE")
        .expect("SPACESUIT_WP008_SSH_REMOTE is required");
    let host =
        std::env::var("SPACESUIT_WP008_SSH_HOST").expect("SPACESUIT_WP008_SSH_HOST is required");
    let branch = std::env::var("SPACESUIT_WP008_SSH_BRANCH")
        .expect("SPACESUIT_WP008_SSH_BRANCH is required");
    let commit = std::env::var("SPACESUIT_WP008_SSH_COMMIT")
        .expect("SPACESUIT_WP008_SSH_COMMIT is required");
    let submodules =
        std::env::var("SPACESUIT_WP008_SSH_SUBMODULES").map_or(true, |value| value == "true");
    let lfs = std::env::var("SPACESUIT_WP008_SSH_LFS").is_ok_and(|value| value == "true");
    let private_key = fs::read(
        std::env::var("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE")
            .expect("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE is required"),
    )
    .unwrap();
    let known_hosts = fs::read(
        std::env::var("SPACESUIT_WP008_SSH_KNOWN_HOSTS_FILE")
            .expect("SPACESUIT_WP008_SSH_KNOWN_HOSTS_FILE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp008-ssh-{serial}")).unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let temporary = temporary_directory(serial);
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let intent = RemoteWorkspaceIntent::new(
        "workspace-ssh",
        GitRemote::parse(GitRemoteKind::Ssh, &remote).unwrap(),
        Some("wp008-ssh".to_owned()),
        Some(WorkspaceRef::new(WorkspaceRefKind::Branch, &branch).unwrap()),
        submodules,
        lfs,
    )
    .unwrap()
    .with_clone_depth(true, 1)
    .unwrap();
    let request = EnsureWorkspaceRequest::new(
        owner,
        Id::new("environment-1").unwrap(),
        nonce,
        image,
        "developer",
        PreparedWorkspace::Remote(intent),
    )
    .unwrap()
    .with_unrestricted_network();
    let mut provider = DockerFoundationProvider::new(target);
    provider
        .configure_workspace_ssh_credential(
            Id::new("wp008-ssh").unwrap(),
            host,
            SecretBytes::new(private_key).unwrap(),
            SecretBytes::new(known_hosts).unwrap(),
        )
        .unwrap();
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-wp008-ssh",
        "ensure-wp008-ssh-workspace",
        DockerFoundationRequest::EnsureWorkspace(request),
    ));
    cleanup.track(&resources);
    let started = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-wp008-ssh",
        "start-wp008-ssh-workspace",
        DockerFoundationRequest::Start(resources),
    ));
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "wp008-ssh-origin",
            started.clone(),
            ["git", "remote", "get-url", "origin"],
        )),
        remote.as_bytes()
    );
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "wp008-ssh-head",
            started.clone(),
            ["git", "rev-parse", "HEAD"],
        )),
        commit.as_bytes()
    );
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "wp008-ssh-branch",
            started.clone(),
            ["git", "symbolic-ref", "--short", "HEAD"],
        )),
        branch.as_bytes()
    );
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "wp008-ssh-upstream",
            started.clone(),
            ["git", "rev-parse", "--abbrev-ref", "@{upstream}"],
        )),
        format!("origin/{branch}").as_bytes()
    );
    assert_eq!(
        trim_exec(exec(
            &mut provider,
            &mut journal,
            "wp008-ssh-shallow",
            started.clone(),
            ["git", "rev-parse", "--is-shallow-repository"],
        )),
        b"true"
    );
    if submodules {
        assert_eq!(
            exec(
                &mut provider,
                &mut journal,
                "wp008-ssh-submodule",
                started.clone(),
                ["test", "-f", "/workspace/deps/submodule/submodule.txt"],
            )
            .exit_code,
            Some(0)
        );
    }
    if lfs {
        let expected = fs::read(
            std::env::var("SPACESUIT_WP008_LFS_EXPECTED_FILE")
                .expect("SPACESUIT_WP008_LFS_EXPECTED_FILE is required"),
        )
        .unwrap();
        assert_eq!(
            exec(
                &mut provider,
                &mut journal,
                "wp008-ssh-lfs-fsck",
                started.clone(),
                ["git", "lfs", "fsck"],
            )
            .exit_code,
            Some(0)
        );
        assert_eq!(
            exec(
                &mut provider,
                &mut journal,
                "wp008-ssh-lfs-content",
                started,
                ["cat", "/workspace/lfs.bin"],
            )
            .stdout,
            expected
        );
    }
    drop(provider);
    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

// TC-ACC-BACKEND-DOCKER-001: qualify the real Compose creation path and old-container reuse.
#[test]
#[ignore = "requires a current Codex image and an explicitly selected local Docker context"]
fn native_development_policy_supports_workspace_and_retained_docker_default() {
    use spacesuit_core::host_control::{
        InitInput, InitSource, apply_initialization, preview_initialization,
    };
    use spacesuit_provider_docker::DevContainerAttachIdentity;

    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT").unwrap();
    let image =
        ContainerImage::new(std::env::var("SPACESUIT_WP005_DOCKER_IMAGE").unwrap()).unwrap();
    for security in [
        DockerRuntimeSecurityIntent::development(),
        DockerRuntimeSecurityIntent::restrictive(),
    ] {
        let serial = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let owner = Id::new(format!("wp011-workspace-{serial}")).unwrap();
        let nonce = Id::new("creation-1").unwrap();
        let mut cleanup = OwnedCleanup::new(context.clone(), owner.clone(), nonce.clone());
        let temporary = temporary_directory(serial);
        fs::create_dir(&temporary).unwrap();
        let input = InitInput {
            project_root: temporary.clone(),
            source: InitSource::LocalOnly,
        };
        apply_initialization(&input, preview_initialization(&input).unwrap()).unwrap();
        let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
        let mut provider = DockerFoundationProvider::new(selected_native_target(context.clone()));
        let request = EnsureWorkspaceRequest::new(
            owner,
            Id::new("environment-1").unwrap(),
            nonce,
            image.clone(),
            "developer",
            PreparedWorkspace::Local(local_plan()),
        )
        .unwrap()
        .with_unrestricted_network()
        .with_dev_container_attach(
            DevContainerAttachIdentity::for_project_root(&temporary).unwrap(),
        )
        .with_runtime_security(security.clone())
        .unwrap();
        let resources = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "ensure",
            "ensure",
            DockerFoundationRequest::EnsureWorkspace(request.clone()),
        ));
        cleanup.track(&resources);
        let started = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "start",
            "start",
            DockerFoundationRequest::Start(resources),
        ));
        assert_eq!(started.runtime_security, security);
        if matches!(security.seccomp, DockerSeccompIntent::Custom { .. }) {
            assert_workspace_sandbox(
                &mut provider,
                &mut journal,
                &started,
                "workspace-before-restart",
            );
        }
        let reused = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "reuse",
            "reuse",
            DockerFoundationRequest::EnsureWorkspace(request.with_prior_resources(started.clone())),
        ));
        assert_eq!(reused.compute_instance_id, started.compute_instance_id);
        let stopped = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "stop",
            "stop",
            DockerFoundationRequest::Stop(reused),
        ));
        let restarted = workspace_response(invoke_operation(
            &mut provider,
            &mut journal,
            "restart",
            "restart",
            DockerFoundationRequest::Start(stopped),
        ));
        assert_eq!(restarted.compute_instance_id, started.compute_instance_id);
        if matches!(security.seccomp, DockerSeccompIntent::Custom { .. }) {
            assert_workspace_sandbox(
                &mut provider,
                &mut journal,
                &restarted,
                "workspace-after-restart",
            );
        }
        drop(provider);
        drop(journal);
        cleanup.finish();
        fs::remove_dir_all(temporary).unwrap();
    }
}

fn assert_workspace_sandbox(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    resources: &DockerResourceSet,
    operation: &str,
) {
    let result = exec(
        provider,
        journal,
        operation,
        resources.clone(),
        [
            "sh",
            "-c",
            "set -eu; printf protected > /home/developer/workspace-policy-probe; codex sandbox -C /workspace -P :workspace -- /bin/sh -c 'printf allowed > /workspace/workspace-policy-probe && test -s /workspace/workspace-policy-probe && if printf forbidden > /home/developer/workspace-policy-probe; then exit 9; fi'; test \"$(cat /home/developer/workspace-policy-probe)\" = protected",
        ],
    );
    assert_eq!(
        result.exit_code,
        Some(0),
        "Workspace sandbox failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
#[ignore = "requires SPACESUIT_WP005_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_docker_realizes_and_inspects_exact_runtime_security() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP005_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP005_DOCKER_IMAGE")
            .expect("SPACESUIT_WP005_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp011-runtime-security-{serial}")).unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = selected_native_target(context.clone());
    let runtime_security = DockerRuntimeSecurityIntent {
        privileged: true,
        no_new_privileges: false,
        capability_add: BTreeSet::from(["NET_BIND_SERVICE".to_owned()]),
        capability_drop: BTreeSet::from(["ALL".to_owned()]),
        seccomp: DockerSeccompIntent::Unconfined { acknowledged: true },
        user_namespace: DockerUserNamespaceIntent::Host,
        host_namespaces: BTreeSet::from([
            DockerHostNamespace::Pid,
            DockerHostNamespace::Ipc,
            DockerHostNamespace::Cgroup,
        ]),
        sys_ptrace: true,
    };
    let request = EnsureWorkspaceRequest::new(
        owner.clone(),
        Id::new("environment-1").unwrap(),
        nonce.clone(),
        image,
        "developer",
        PreparedWorkspace::Local(local_plan()),
    )
    .unwrap()
    .with_unrestricted_network()
    .with_runtime_security(runtime_security.clone())
    .unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner, nonce);
    let temporary = temporary_directory(serial);
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target);
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-runtime-security-1",
        "ensure-runtime-security",
        DockerFoundationRequest::EnsureWorkspace(request),
    ));
    cleanup.track(&resources);
    assert_eq!(resources.runtime_security, runtime_security);
    assert!(resources.gpus.is_empty());

    drop(provider);
    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

#[test]
#[ignore = "requires SPACESUIT_WP005_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_docker_exposes_only_explicit_selected_backend_raw_engine() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP005_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP005_DOCKER_IMAGE")
            .expect("SPACESUIT_WP005_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp011-raw-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = selected_native_target(context.clone());
    let authority = DockerEngineAuthorityRequest::new(
        DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(&target)),
        DockerPrivateEngineRequest::deny(),
        &target,
    )
    .unwrap();
    let request = EnsureWorkspaceRequest::new(
        owner.clone(),
        environment,
        nonce.clone(),
        image,
        "developer",
        PreparedWorkspace::Local(local_plan()),
    )
    .unwrap()
    .with_unrestricted_network()
    .with_engine_authority(&target, authority)
    .unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner, nonce);
    let temporary = temporary_directory(serial);
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target);
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-raw-1",
        "ensure-raw-workspace",
        DockerFoundationRequest::EnsureWorkspace(request),
    ));
    cleanup.track(&resources);
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-raw-1",
        "start-raw-workspace",
        DockerFoundationRequest::Start(resources),
    ));
    let ping = exec(
        &mut provider,
        &mut journal,
        "exec-raw-ping",
        resources,
        [
            "curl",
            "--fail",
            "--silent",
            "--show-error",
            "--unix-socket",
            "/run/spacesuit/host-engine/docker.sock",
            "http://localhost/_ping",
        ],
    );
    assert_eq!(ping.exit_code, Some(0));
    assert_eq!(ping.stdout, b"OK");
    drop(provider);
    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

#[test]
#[ignore = "requires the two WP-011 image digests and an explicitly selected Docker Desktop context"]
fn native_docker_runs_one_exact_environment_private_engine() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP005_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP005_DOCKER_IMAGE")
            .expect("SPACESUIT_WP005_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let private_image = ContainerImage::new(
        std::env::var("SPACESUIT_WP011_PRIVATE_ENGINE_IMAGE")
            .expect("SPACESUIT_WP011_PRIVATE_ENGINE_IMAGE is required"),
    )
    .unwrap();
    let storage_driver = std::env::var("SPACESUIT_WP011_PRIVATE_ENGINE_STORAGE_DRIVER")
        .expect("SPACESUIT_WP011_PRIVATE_ENGINE_STORAGE_DRIVER is required");
    let snapshotter = std::env::var("SPACESUIT_WP011_PRIVATE_ENGINE_SNAPSHOTTER")
        .ok()
        .filter(|value| !value.is_empty());
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let raw_host = match std::env::var("SPACESUIT_WP011_PRIVATE_ENGINE_HOST_ACCESS").as_deref() {
        Err(_) | Ok("deny") => false,
        Ok("raw") => true,
        Ok(value) => panic!("unsupported private-engine host-access test value: {value}"),
    };
    let host_mode = if raw_host { "raw" } else { "deny" };
    let owner = Id::new(format!("wp011-private-{host_mode}-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let plan = DockerPrivateEnginePlan::docker_desktop_rootless_dind(
        private_image,
        storage_driver,
        snapshotter,
    )
    .unwrap()
    .with_runtime_resources(ResourceLimits {
        cpu_milli: 750,
        memory_bytes: 536_870_912,
        process_limit: 222,
        storage_bytes: 1_073_741_824,
    })
    .unwrap();
    let host_engine = if raw_host {
        DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(&target))
    } else {
        DockerHostEngineRequest::deny()
    };
    let request = EnsureWorkspaceRequest::new(
        owner.clone(),
        environment,
        nonce.clone(),
        image,
        "developer",
        PreparedWorkspace::Local(local_plan()),
    )
    .unwrap()
    .with_runtime_resources(ResourceLimits {
        cpu_milli: 1_250,
        memory_bytes: 805_306_368,
        process_limit: 321,
        storage_bytes: 2_147_483_648,
    })
    .unwrap()
    .with_runtime_security(DockerRuntimeSecurityIntent {
        privileged: true,
        no_new_privileges: false,
        capability_add: BTreeSet::new(),
        capability_drop: BTreeSet::new(),
        seccomp: DockerSeccompIntent::Unconfined { acknowledged: true },
        user_namespace: DockerUserNamespaceIntent::RuntimeDefault,
        host_namespaces: BTreeSet::new(),
        sys_ptrace: false,
    })
    .unwrap()
    .with_private_engine(
        &target,
        host_engine,
        DockerEngineDurability::Ephemeral,
        plan,
    )
    .unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner, nonce);
    let temporary = temporary_directory(serial);
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target);
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-private-1",
        "ensure-private-workspace",
        DockerFoundationRequest::EnsureWorkspace(request),
    ));
    cleanup.track(&resources);
    assert!(!resources.running);
    assert!(
        resources
            .private_engine
            .as_ref()
            .is_some_and(|engine| !engine.running)
    );

    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-private-1",
        "start-private-workspace",
        DockerFoundationRequest::Start(resources),
    ));
    assert!(resources.running);
    assert!(
        resources
            .private_engine
            .as_ref()
            .is_some_and(|engine| engine.running)
    );
    let ping = exec(
        &mut provider,
        &mut journal,
        "exec-private-ping",
        resources.clone(),
        [
            "curl",
            "--fail",
            "--silent",
            "--show-error",
            "--unix-socket",
            "/run/spacesuit/private-engine/docker.sock",
            "http://localhost/_ping",
        ],
    );
    assert_eq!(ping.exit_code, Some(0));
    assert_eq!(ping.stdout, b"OK");
    if raw_host {
        let host_ping = exec(
            &mut provider,
            &mut journal,
            "exec-host-socket-raw",
            resources.clone(),
            [
                "curl",
                "--fail",
                "--silent",
                "--show-error",
                "--unix-socket",
                "/run/spacesuit/host-engine/docker.sock",
                "http://localhost/_ping",
            ],
        );
        assert_eq!(host_ping.exit_code, Some(0));
        assert_eq!(host_ping.stdout, b"OK");
    } else {
        let host_denied = exec(
            &mut provider,
            &mut journal,
            "exec-host-socket-denied",
            resources.clone(),
            ["test", "!", "-S", "/var/run/docker.sock"],
        );
        assert_eq!(host_denied.exit_code, Some(0));
    }

    let stopped = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-private-1",
        "stop-private-workspace",
        DockerFoundationRequest::Stop(resources),
    ));
    assert!(!stopped.running);
    assert!(
        stopped
            .private_engine
            .as_ref()
            .is_some_and(|engine| !engine.running)
    );
    let engine = stopped.private_engine.as_ref().unwrap();
    let expected_removal_order = vec![
        engine.container_ownership.clone(),
        stopped.container_ownership.clone(),
        engine.socket_volume_ownership.clone(),
        engine.state_volume_ownership.clone(),
        stopped.volume_ownership.clone().unwrap(),
    ];
    let receipt = cleanup_response(invoke_operation(
        &mut provider,
        &mut journal,
        "remove-private-1",
        "remove-private-workspace",
        DockerFoundationRequest::Remove(
            RemoveWorkspaceRequest::new(
                stopped,
                Id::new("remove-private-authorization-1").unwrap(),
                [
                    DockerCleanupScope::Compute,
                    DockerCleanupScope::Workspace,
                    DockerCleanupScope::Engine,
                ],
            )
            .unwrap(),
        ),
    ));
    assert_eq!(receipt.removed_resources, expected_removal_order);
    drop(provider);
    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

#[test]
#[ignore = "requires one project image, the installation Radio Hub, and an explicitly selected Docker Desktop context"]
fn native_docker_keeps_two_owned_environments_independent() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP005_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP005_DOCKER_IMAGE")
            .expect("SPACESUIT_WP005_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner_a = Id::new(format!("wp013-a-{serial}")).unwrap();
    let owner_b = Id::new(format!("wp013-b-{serial}")).unwrap();
    let nonce_a = Id::new("creation-a").unwrap();
    let nonce_b = Id::new("creation-b").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let request_a = EnsureWorkspaceRequest::new(
        owner_a.clone(),
        Id::new("environment-a").unwrap(),
        nonce_a.clone(),
        image.clone(),
        "developer",
        PreparedWorkspace::Local(local_plan_with_id("workspace-a")),
    )
    .unwrap()
    .with_unrestricted_network()
    .with_private_control_ingress(PrivateControlIngress::radio_hub_ssh().unwrap())
    .unwrap();
    let request_b = EnsureWorkspaceRequest::new(
        owner_b.clone(),
        Id::new("environment-b").unwrap(),
        nonce_b.clone(),
        image,
        "developer",
        PreparedWorkspace::Local(local_plan_with_id("workspace-b")),
    )
    .unwrap()
    .with_unrestricted_network()
    .with_private_control_ingress(PrivateControlIngress::radio_hub_ssh().unwrap())
    .unwrap();

    let temporary = std::env::temp_dir().join(format!("spacesuit-wp013-smoke-{serial}"));
    fs::create_dir(&temporary).unwrap();
    let mut journal_a = Journal::open(temporary.join("environment-a.jsonl")).unwrap();
    let mut journal_b = Journal::open(temporary.join("environment-b.jsonl")).unwrap();
    let mut provider_a = DockerFoundationProvider::new(target.clone());
    let mut provider_b = DockerFoundationProvider::new(target.clone());
    let mut cleanup_a = OwnedCleanup::new(context.clone(), owner_a.clone(), nonce_a.clone());
    let mut cleanup_b = OwnedCleanup::new(context.clone(), owner_b.clone(), nonce_b.clone());

    let environment_a = workspace_response(invoke_operation(
        &mut provider_a,
        &mut journal_a,
        "ensure-wp013-a",
        "ensure-wp013-environment-a",
        DockerFoundationRequest::EnsureWorkspace(request_a.clone()),
    ));
    cleanup_a.track(&environment_a);
    let environment_b = workspace_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "ensure-wp013-b",
        "ensure-wp013-environment-b",
        DockerFoundationRequest::EnsureWorkspace(request_b.clone()),
    ));
    cleanup_b.track(&environment_b);
    let environment_a = workspace_response(invoke_operation(
        &mut provider_a,
        &mut journal_a,
        "start-wp013-a",
        "start-wp013-environment-a",
        DockerFoundationRequest::Start(environment_a),
    ));
    let environment_b = workspace_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "start-wp013-b",
        "start-wp013-environment-b",
        DockerFoundationRequest::Start(environment_b),
    ));

    let a = &environment_a;
    let b = &environment_b;
    assert!(a.running && b.running);
    assert_ne!(a.owner_id, b.owner_id);
    assert_ne!(a.environment_id, b.environment_id);
    assert_ne!(a.workspace_id, b.workspace_id);
    assert_ne!(a.creation_nonce, b.creation_nonce);
    assert_ne!(a.container_name, b.container_name);
    assert_ne!(a.volume_name, b.volume_name);
    assert_ne!(a.codex_session_volume_name, b.codex_session_volume_name);
    assert_ne!(a.network_name, b.network_name);
    assert_ne!(a.container_ownership, b.container_ownership);
    assert_ne!(a.volume_ownership, b.volume_ownership);
    assert_ne!(
        a.codex_session_volume_ownership,
        b.codex_session_volume_ownership
    );
    assert!(a.private_control_ingress.is_some() && b.private_control_ingress.is_some());
    assert_eq!(
        network_member_names(&context, a.network_name.as_deref().unwrap()),
        BTreeSet::from([a.container_name.clone(), "spacesuit-radio-hub".to_owned(),])
    );
    assert_eq!(
        network_member_names(&context, b.network_name.as_deref().unwrap()),
        BTreeSet::from([b.container_name.clone(), "spacesuit-radio-hub".to_owned(),])
    );
    assert_eq!(
        container_network_gateway_priority(
            &context,
            "spacesuit-radio-hub",
            "spacesuit-radio-system"
        ),
        0
    );
    for network in [
        a.network_name.as_deref().unwrap(),
        b.network_name.as_deref().unwrap(),
    ] {
        assert_eq!(
            container_network_gateway_priority(&context, "spacesuit-radio-hub", network),
            -1
        );
    }

    let hub_image = container_image_reference(&context, "spacesuit-radio-hub");
    let removed_hub = Command::new("docker")
        .args([
            "--context",
            &context,
            "container",
            "rm",
            "--force",
            "spacesuit-radio-hub",
        ])
        .output()
        .expect("Radio Hub replacement starts");
    assert!(
        removed_hub.status.success(),
        "Radio Hub replacement failed: {}",
        String::from_utf8_lossy(&removed_hub.stderr)
    );
    let radio_system = DockerRadioSystem::open(target, temporary.join("radio-system")).unwrap();
    let recreated = radio_system.ensure_hub(Some(&hub_image)).unwrap();
    assert_eq!(
        recreated.outcome(),
        spacesuit_provider_docker::DockerRadioHubEnsureOutcome::Recreated
    );
    assert!(recreated.project_control_recovery_required());
    let project_controls = [a.clone(), b.clone()];
    let mut crossed_project_control = b.clone();
    crossed_project_control.workspace_id = a.workspace_id.clone();
    assert!(
        radio_system
            .reattach_project_controls(&[a.clone(), crossed_project_control])
            .is_err()
    );
    assert_eq!(
        network_member_names(&context, a.network_name.as_deref().unwrap()),
        BTreeSet::from([a.container_name.clone(), "spacesuit-radio-hub".to_owned(),])
    );
    assert_eq!(
        network_member_names(&context, b.network_name.as_deref().unwrap()),
        BTreeSet::from([b.container_name.clone()])
    );
    let retry = radio_system.ensure_hub(Some(&hub_image)).unwrap();
    assert_eq!(
        retry.outcome(),
        spacesuit_provider_docker::DockerRadioHubEnsureOutcome::Unchanged
    );
    assert!(retry.project_control_recovery_required());
    radio_system
        .reattach_project_controls(&project_controls)
        .unwrap();
    assert_eq!(
        radio_system.hub_status().unwrap(),
        RuntimeServiceStatus::Healthy
    );
    for environment in [a, b] {
        let network = environment.network_name.as_deref().unwrap();
        assert_eq!(
            network_member_names(&context, network),
            BTreeSet::from([
                environment.container_name.clone(),
                "spacesuit-radio-hub".to_owned(),
            ])
        );
    }
    radio_system
        .complete_project_control_recovery(&retry)
        .unwrap();
    let settled = radio_system.ensure_hub(Some(&hub_image)).unwrap();
    assert_eq!(
        settled.outcome(),
        spacesuit_provider_docker::DockerRadioHubEnsureOutcome::Unchanged
    );
    assert!(!settled.project_control_recovery_required());

    let environment_a = workspace_response(invoke_operation(
        &mut provider_a,
        &mut journal_a,
        "recover-radio-wp013-a",
        "ensure-wp013-environment-a",
        DockerFoundationRequest::EnsureWorkspace(request_a),
    ));
    let environment_b = workspace_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "recover-radio-wp013-b",
        "ensure-wp013-environment-b",
        DockerFoundationRequest::EnsureWorkspace(request_b),
    ));
    assert_eq!(environment_a.container_name, a.container_name);
    assert_eq!(environment_b.container_name, b.container_name);
    assert!(environment_a.running && environment_b.running);
    for environment in [&environment_a, &environment_b] {
        let network = environment.network_name.as_deref().unwrap();
        assert_eq!(
            network_member_names(&context, network),
            BTreeSet::from([
                environment.container_name.clone(),
                "spacesuit-radio-hub".to_owned(),
            ])
        );
        assert_eq!(
            container_network_gateway_priority(&context, "spacesuit-radio-hub", network),
            -1
        );
    }
    assert_eq!(
        container_network_gateway_priority(
            &context,
            "spacesuit-radio-hub",
            "spacesuit-radio-system"
        ),
        0
    );

    let a = &environment_a;
    let b = &environment_b;

    for (provider, journal, operation, resources, value) in [
        (
            &mut provider_a,
            &mut journal_a,
            "write-wp013-a",
            a.clone(),
            "environment-a",
        ),
        (
            &mut provider_b,
            &mut journal_b,
            "write-wp013-b",
            b.clone(),
            "environment-b",
        ),
    ] {
        let written = exec(
            provider,
            journal,
            operation,
            resources,
            [
                "sh",
                "-c",
                &format!("printf %s {value} > /workspace/isolation-sentinel"),
            ],
        );
        assert_eq!(written.exit_code, Some(0));
    }
    for (provider, journal, operation, resources, expected) in [
        (
            &mut provider_a,
            &mut journal_a,
            "read-wp013-a",
            a.clone(),
            b"environment-a".as_slice(),
        ),
        (
            &mut provider_b,
            &mut journal_b,
            "read-wp013-b",
            b.clone(),
            b"environment-b".as_slice(),
        ),
    ] {
        let read = exec(
            provider,
            journal,
            operation,
            resources,
            ["cat", "/workspace/isolation-sentinel"],
        );
        assert_eq!(read.exit_code, Some(0));
        assert_eq!(read.stdout, expected);
    }

    let stopped_a = workspace_response(invoke_operation(
        &mut provider_a,
        &mut journal_a,
        "stop-wp013-a",
        "stop-wp013-environment-a",
        DockerFoundationRequest::Stop(a.clone()),
    ));
    let removed_a = cleanup_response(invoke_operation(
        &mut provider_a,
        &mut journal_a,
        "remove-wp013-a",
        "remove-wp013-environment-a",
        DockerFoundationRequest::Remove(
            RemoveWorkspaceRequest::new(
                stopped_a,
                Id::new("remove-wp013-a").unwrap(),
                [
                    DockerCleanupScope::Compute,
                    DockerCleanupScope::Workspace,
                    DockerCleanupScope::CodexSession,
                ],
            )
            .unwrap(),
        ),
    ));
    assert_eq!(removed_a.owner_id, owner_a);
    for kind in [
        ResourceKind::Container,
        ResourceKind::Volume,
        ResourceKind::Network,
    ] {
        assert!(list_owned(&context, kind, &owner_a, &nonce_a).is_empty());
    }

    let unchanged_b = workspace_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "inspect-wp013-b",
        "inspect-wp013-environment-b",
        DockerFoundationRequest::Inspect(b.clone()),
    ));
    assert_eq!(unchanged_b, *b);
    let read_b = exec(
        &mut provider_b,
        &mut journal_b,
        "read-wp013-b-after-a-cleanup",
        unchanged_b.clone(),
        ["cat", "/workspace/isolation-sentinel"],
    );
    assert_eq!(read_b.stdout, b"environment-b");

    let stopped_b = workspace_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "stop-wp013-b",
        "stop-wp013-environment-b",
        DockerFoundationRequest::Stop(unchanged_b),
    ));
    let removed_b = cleanup_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "remove-wp013-b",
        "remove-wp013-environment-b",
        DockerFoundationRequest::Remove(
            RemoveWorkspaceRequest::new(
                stopped_b,
                Id::new("remove-wp013-b").unwrap(),
                [
                    DockerCleanupScope::Compute,
                    DockerCleanupScope::Workspace,
                    DockerCleanupScope::CodexSession,
                ],
            )
            .unwrap(),
        ),
    ));
    assert_eq!(removed_b.owner_id, owner_b);
    for (owner, nonce) in [(&owner_a, &nonce_a), (&owner_b, &nonce_b)] {
        for kind in [
            ResourceKind::Container,
            ResourceKind::Volume,
            ResourceKind::Network,
        ] {
            assert!(list_owned(&context, kind, owner, nonce).is_empty());
        }
    }

    drop(provider_a);
    drop(provider_b);
    drop(journal_a);
    drop(journal_b);
    cleanup_a.finish();
    cleanup_b.finish();
    fs::remove_dir_all(temporary).unwrap();
}

#[test]
#[ignore = "requires SPACESUIT_WP008_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_docker_publishes_codex_authentication_one_way_and_atomically() {
    let context = std::env::var("SPACESUIT_WP008_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP008_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP008_DOCKER_IMAGE")
            .expect("SPACESUIT_WP008_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp008-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = selected_native_target(context.clone());
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let temporary = std::env::temp_dir().join(format!("spacesuit-wp008-smoke-{serial}"));
    fs::create_dir(&temporary).unwrap();
    let source = temporary.join("auth.json");
    let first_canary = br#"{"auth":"wp008-first-canary"}"#;
    let second_canary = br#"{"auth":"wp008-second-canary"}"#;
    fs::write(&source, first_canary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target);

    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-wp008",
        "ensure-wp008-workspace",
        DockerFoundationRequest::EnsureWorkspace(
            EnsureWorkspaceRequest::new(
                owner,
                environment,
                nonce,
                image,
                "developer",
                PreparedWorkspace::Local(local_plan()),
            )
            .unwrap()
            .with_unrestricted_network(),
        ),
    ));
    cleanup.track(&resources);
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-wp008",
        "start-wp008-workspace",
        DockerFoundationRequest::Start(resources),
    ));

    let first = authentication_snapshot(&source, None);
    let first_version = first.source_version().clone();
    let materialization = provider
        .publish_codex_authentication(&resources, first)
        .unwrap();
    assert!(matches!(
        materialization.decision,
        RefreshDecision::Synchronized {
            previous_version: None,
            ..
        }
    ));
    let rendered = serde_json::to_string(&materialization).unwrap();
    assert!(!rendered.contains("wp008-first-canary"));
    assert!(!rendered.contains(source.to_string_lossy().as_ref()));
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "read-first-auth",
            resources.clone(),
            ["cat", "/home/developer/.codex/auth.json"],
        )
        .stdout,
        first_canary
    );
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "mode-first-auth",
            resources.clone(),
            ["stat", "--format=%a", "/home/developer/.codex/auth.json"],
        )
        .stdout,
        b"600\n"
    );

    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "mutate-container-auth",
            resources.clone(),
            ["truncate", "--size=0", "/home/developer/.codex/auth.json"],
        )
        .exit_code,
        Some(0)
    );
    assert_eq!(fs::read(&source).unwrap(), first_canary);

    fs::write(&source, second_canary).unwrap();
    let second = provider
        .publish_codex_authentication(
            &resources,
            authentication_snapshot(&source, Some(first_version)),
        )
        .unwrap();
    assert!(matches!(
        second.decision,
        RefreshDecision::Synchronized {
            previous_version: Some(_),
            ..
        }
    ));
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "read-refreshed-auth",
            resources.clone(),
            ["cat", "/home/developer/.codex/auth.json"],
        )
        .stdout,
        second_canary
    );
    assert!(
        exec(
            &mut provider,
            &mut journal,
            "find-auth-staging",
            resources,
            [
                "find",
                "/home/developer/.codex",
                "-maxdepth",
                "1",
                "-name",
                "auth.json.spacesuit-staging-*",
                "-print",
            ],
        )
        .stdout
        .is_empty()
    );

    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

#[test]
#[ignore = "requires SPACESUIT_WP006_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_docker_runs_one_verified_app_server_through_authenticated_loopback() {
    let smoke_started = Instant::now();
    let context = std::env::var("SPACESUIT_WP006_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP006_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP006_DOCKER_IMAGE")
            .expect("SPACESUIT_WP006_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp006-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = selected_native_target(context.clone());
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let temporary = std::env::temp_dir().join(format!("spacesuit-wp006-smoke-{serial}"));
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target.clone());

    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-wp006",
        "ensure-wp006-workspace",
        DockerFoundationRequest::EnsureWorkspace(
            EnsureWorkspaceRequest::new(
                owner,
                environment,
                nonce,
                image,
                "developer",
                PreparedWorkspace::Local(local_plan()),
            )
            .unwrap()
            .with_unrestricted_network(),
        ),
    ));
    cleanup.track(&resources);
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-wp006",
        "start-wp006-workspace",
        DockerFoundationRequest::Start(resources),
    ));

    let identity_started = Instant::now();
    let inspected_runtime = invoke_operation(
        &mut provider,
        &mut journal,
        "inspect-image-codex",
        "inspect-verified-image-codex",
        DockerFoundationRequest::InspectCodex(resources.clone()),
    );
    let runtime = match inspected_runtime.payload {
        DockerFoundationResponse::CodexRuntime(runtime) => runtime,
        _ => panic!("provider did not return the image Codex identity"),
    };
    let identity_elapsed = identity_started.elapsed();
    let runtime_digest = runtime.runtime_digest.clone();
    let headless_help = supervise_child(
        provider
            .spawn_headless_codex(
                &resources,
                &runtime,
                &["exec".to_owned(), "--json".to_owned(), "--help".to_owned()],
            )
            .unwrap(),
        None,
        supervision_limits(1024 * 1024, Duration::from_secs(10)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(headless_help.termination, SupervisedTermination::Natural);
    assert_eq!(
        headless_help.process,
        spacesuit_core::process::NativeProcessTermination::Exit { exit_code: 0 }
    );
    assert!(String::from_utf8_lossy(&headless_help.stdout).contains("codex exec"));

    let app_request = AppServerRequest::new(
        resources.clone(),
        Id::new("app-server-1").unwrap(),
        1,
        runtime_digest,
    )
    .unwrap();
    let app_server_started = Instant::now();
    let process = app_server_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-app-server",
        "start-one-app-server",
        DockerFoundationRequest::StartAppServer(app_request.clone()),
    ));
    let app_server_elapsed = app_server_started.elapsed();
    assert!(process.running);
    assert!(process.pid.is_some());

    let tunnel = RemoteTunnel::start(
        DockerFoundationProvider::new(target),
        resources.clone(),
        process.clone(),
        std::env::current_dir().unwrap(),
    )
    .unwrap();
    assert_unauthorized(tunnel.endpoint());
    let first_connect_started = Instant::now();
    initialize_probe(&tunnel);
    let first_connect_elapsed = first_connect_started.elapsed();
    let reconnect_started = Instant::now();
    initialize_probe(&tunnel);
    let reconnect_elapsed = reconnect_started.elapsed();
    tunnel.check_health().unwrap();
    drop(tunnel);

    let inspected = app_server_response(invoke_operation(
        &mut provider,
        &mut journal,
        "inspect-app-server",
        "inspect-one-app-server",
        DockerFoundationRequest::InspectAppServer(app_request.clone()),
    ));
    assert_eq!(inspected.pid, process.pid);
    assert!(inspected.running);
    let stopped = app_server_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-app-server",
        "stop-one-app-server",
        DockerFoundationRequest::StopAppServer(app_request),
    ));
    assert!(!stopped.running);

    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
    println!(
        "wp006 timing_ms identity={} app_server={} first_connect={} reconnect={} total={}",
        identity_elapsed.as_millis(),
        app_server_elapsed.as_millis(),
        first_connect_elapsed.as_millis(),
        reconnect_elapsed.as_millis(),
        smoke_started.elapsed().as_millis()
    );
}

#[test]
#[ignore = "requires one network-capable project image, the installation Radio Hub, and an explicitly selected local Docker context"]
fn native_docker_enforces_the_network_policy_in_the_primary_namespace() {
    let context = std::env::var("SPACESUIT_WP010_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP010_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP010_DOCKER_IMAGE")
            .expect("SPACESUIT_WP010_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let supervisor_identity = image.admission_supervisor_identity();
    let private_workload_image = ContainerImage::new(
        std::env::var("SPACESUIT_WP011_PRIVATE_WORKLOAD_IMAGE")
            .unwrap_or_else(|_| image.as_str().to_owned()),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let observation_context = OwnedObservationContext::create(&context, serial);
    let owner = Id::new(format!("wp010-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(
        DockerProduct::DockerDesktop,
        observation_context.name.clone(),
    )
    .unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let temporary = std::env::temp_dir().join(format!("spacesuit-wp010-smoke-{serial}"));
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target.clone());

    let private_engine_enabled = std::env::var("SPACESUIT_WP011_PRIVATE_ENGINE_IMAGE").is_ok();
    let plans = wp010_network_plans(image.digest(), true, private_engine_enabled);
    let policy = plans.policy.clone();
    let services = HostPolicyServices::start(&policy).unwrap();
    assert!(services.is_healthy());
    let admission_observed_at = Timestamp::new(jiff::Timestamp::now().to_string()).unwrap();
    let workspace_request = EnsureWorkspaceRequest::new(
        owner,
        environment,
        nonce,
        image.clone(),
        "developer",
        PreparedWorkspace::Local(local_plan()),
    )
    .unwrap();
    let workspace_request = match std::env::var("SPACESUIT_WP011_PRIVATE_ENGINE_IMAGE") {
        Ok(private_image) => workspace_request
            .with_private_engine(
                &target,
                DockerHostEngineRequest::deny(),
                DockerEngineDurability::Ephemeral,
                DockerPrivateEnginePlan::docker_desktop_rootless_dind(
                    ContainerImage::new(private_image).unwrap(),
                    std::env::var("SPACESUIT_WP011_PRIVATE_ENGINE_STORAGE_DRIVER")
                        .expect("SPACESUIT_WP011_PRIVATE_ENGINE_STORAGE_DRIVER is required"),
                    std::env::var("SPACESUIT_WP011_PRIVATE_ENGINE_SNAPSHOTTER")
                        .ok()
                        .filter(|value| !value.is_empty()),
                )
                .unwrap(),
            )
            .unwrap(),
        Err(_) => workspace_request,
    };
    let request = EnsureNetworkedWorkspaceRequest::new(
        workspace_request.clone(),
        plans,
        services.binding().clone(),
        NetworkAdmissionEvidence {
            admission_nonce_digest: Digest::of_text("wp010-admission-nonce"),
            supervisor_identity_digest: supervisor_identity,
            tls_evidence_id: Id::new("wp010-tls-evidence").unwrap(),
            observed_at: admission_observed_at,
        },
    )
    .unwrap();
    let networked = networked_workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-wp010",
        "ensure-wp010-networked-workspace",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(request.clone())),
    ));
    cleanup.track(&networked.resources);
    networked.receipt.validate_for(&policy).unwrap();
    assert_ne!(
        networked.receipt.observed_interface_inventory_digest,
        policy.interface_inventory_digest
    );
    let mut changed_policy = policy.clone();
    changed_policy.interface_inventory_digest = Digest::of_text("different-interface-policy");
    assert!(networked.receipt.validate_for(&changed_policy).is_err());
    let mut old_receipt = networked.receipt.clone();
    old_receipt.observed_rule_digest = Digest::of_text("previous-enforcement-program");
    assert!(old_receipt.validate_for(&policy).is_err());
    assert_eq!(networked.receipt.realized_private_control_ingress.len(), 1);
    assert_eq!(
        network_member_names(
            &cleanup.context,
            networked.resources.network_name.as_deref().unwrap()
        ),
        BTreeSet::from([
            networked.resources.container_name.clone(),
            "spacesuit-radio-hub".to_owned(),
        ])
    );
    let repeated = networked_workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-wp010-repeat",
        "ensure-wp010-networked-workspace",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(request.clone())),
    ));
    assert_eq!(repeated, networked);

    let disabled_request = EnsureNetworkedWorkspaceRequest::new(
        workspace_request,
        wp010_network_plans(image.digest(), false, private_engine_enabled),
        services.binding().clone(),
        NetworkAdmissionEvidence {
            admission_nonce_digest: Digest::of_text("wp010-radio-disabled-admission-nonce"),
            supervisor_identity_digest: image.admission_supervisor_identity(),
            tls_evidence_id: Id::new("wp010-radio-disabled-tls-evidence").unwrap(),
            observed_at: Timestamp::new(jiff::Timestamp::now().to_string()).unwrap(),
        },
    )
    .unwrap();
    let disabled = networked_workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "disable-radio-wp010",
        "ensure-wp010-networked-workspace",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(disabled_request)),
    ));
    assert!(disabled.resources.private_control_ingress.is_none());
    assert!(disabled.receipt.realized_private_control_ingress.is_empty());
    assert_eq!(
        network_member_names(
            &cleanup.context,
            disabled.resources.network_name.as_deref().unwrap()
        ),
        BTreeSet::from([disabled.resources.container_name.clone()])
    );

    let mut reenabled_request = request.clone();
    reenabled_request.admission.admission_nonce_digest =
        Digest::of_text("wp010-radio-reenabled-admission-nonce");
    let networked = networked_workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "reenable-radio-wp010",
        "ensure-wp010-networked-workspace",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(reenabled_request)),
    ));
    assert!(networked.resources.private_control_ingress.is_some());
    assert_eq!(networked.receipt.realized_private_control_ingress.len(), 1);
    assert_eq!(
        network_member_names(
            &cleanup.context,
            networked.resources.network_name.as_deref().unwrap()
        ),
        BTreeSet::from([
            networked.resources.container_name.clone(),
            "spacesuit-radio-hub".to_owned(),
        ])
    );

    let stopped = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-wp010",
        "stop-wp010-networked-workspace",
        DockerFoundationRequest::Stop(networked.resources.clone()),
    ));
    assert!(!stopped.running);
    let mut restarted_request = request;
    restarted_request.admission.admission_nonce_digest =
        Digest::of_text("wp010-restarted-admission-nonce");
    let restarted = networked_workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "restart-wp010",
        "ensure-wp010-networked-workspace",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(restarted_request)),
    ));
    assert_eq!(
        restarted.resources.container_name,
        networked.resources.container_name
    );
    assert_ne!(
        restarted.receipt.admission_binding.admission_nonce_digest,
        networked.receipt.admission_binding.admission_nonce_digest
    );
    assert_ne!(restarted.receipt.receipt_id, networked.receipt.receipt_id);
    let mut networked = restarted;

    let before_admission = invoke(
        &mut provider,
        &mut journal,
        TIMESTAMP,
        TIMESTAMP,
        bind_request(
            &target,
            Id::new("exec-before-admission").unwrap(),
            Id::new("exec-before-admission-key").unwrap(),
            DockerFoundationRequest::Exec(
                CapturedExecRequest::new(networked.resources.clone(), vec!["true".to_owned()])
                    .unwrap(),
            ),
        ),
    )
    .unwrap();
    assert_eq!(before_admission.envelope.status, ProviderStatus::Failed);

    let mut admission = AdmissionSupervisor::from_journal(journal.records());
    let mut crossed_inventory = networked.clone();
    crossed_inventory
        .receipt
        .observed_interface_inventory_digest = Digest::of_text("another-namespace-inventory");
    assert!(
        provider
            .open_operational_network_admission(
                Id::new("reject-crossed-inventory").unwrap(),
                &crossed_inventory,
                services.health_handle(),
                &mut admission,
                &mut journal,
            )
            .is_err()
    );
    assert!(!admission.allows(WorkloadGate::Codex));
    if let Some(engine) = &networked.resources.private_engine {
        assert!(!docker_container_running(
            &cleanup.context,
            &engine.container_name
        ));
    }
    networked.resources = provider
        .open_operational_network_admission(
            Id::new("open-wp010-admission").unwrap(),
            &networked,
            services.health_handle(),
            &mut admission,
            &mut journal,
        )
        .unwrap();
    if let Some(engine) = &networked.resources.private_engine {
        assert!(engine.running);
        assert!(docker_container_running(
            &cleanup.context,
            &engine.container_name
        ));
    }
    for gate in [
        WorkloadGate::ProjectEntrypoint,
        WorkloadGate::Hook,
        WorkloadGate::AttachOrExec,
        WorkloadGate::Credentials,
        WorkloadGate::Codex,
        WorkloadGate::Radio,
    ] {
        assert!(admission.allows(gate));
    }
    assert_workspace_sandbox(
        &mut provider,
        &mut journal,
        &networked.resources,
        "workspace-under-default-deny",
    );
    let mut hub_identity_a = HubEphemeralSshIdentity::create(&cleanup.context, serial, "a");
    let (_app_server_a, ready_a) = start_and_prove_hub_session(
        &cleanup.context,
        &mut provider,
        &mut journal,
        &networked.resources,
        &hub_identity_a,
        "strong-a",
        1,
        41,
    );
    assert_same_hub_key_rejected_from_non_hub(
        &cleanup.context,
        &image,
        networked.resources.network_name.as_deref().unwrap(),
        &ready_a,
        &hub_identity_a,
        serial,
    );
    if let Some(private_engine) = &networked.resources.private_engine {
        replay_network_denials_from_private_engine_workload(
            &cleanup.context,
            &networked.resources.container_name,
            &private_engine.container_name,
            private_workload_image.as_str(),
            serial,
        );
    }

    for endpoint in ["https://api.openai.com/", "https://auth.openai.com/"] {
        let allowed = exec(
            &mut provider,
            &mut journal,
            &format!("allow-{}", endpoint.contains("auth")),
            networked.resources.clone(),
            [
                "curl",
                "--max-time",
                "20",
                "--silent",
                "--show-error",
                "--output",
                "/dev/null",
                endpoint,
            ],
        );
        assert_eq!(
            allowed.exit_code,
            Some(0),
            "{endpoint} was not reachable: {}",
            String::from_utf8_lossy(&allowed.stderr)
        );
    }
    let unknown_name = exec(
        &mut provider,
        &mut journal,
        "deny-unknown-name",
        networked.resources.clone(),
        ["getent", "ahostsv4", "example.com"],
    );
    assert_ne!(unknown_name.exit_code, Some(0));
    for denied_name in ["slack.com", "discord.com", "spacesuit-runtime-controller"] {
        let denied = exec(
            &mut provider,
            &mut journal,
            &format!("deny-name-{}", denied_name.replace('.', "-")),
            networked.resources.clone(),
            ["getent", "ahostsv4", denied_name],
        );
        assert_ne!(denied.exit_code, Some(0), "{denied_name} resolved");
    }
    let direct_ip = exec(
        &mut provider,
        &mut journal,
        "deny-direct-ip",
        networked.resources.clone(),
        [
            "curl",
            "--max-time",
            "3",
            "--silent",
            "--show-error",
            "https://1.1.1.1/",
        ],
    );
    assert_ne!(direct_ip.exit_code, Some(0));
    let embedded_dns_bypass = exec(
        &mut provider,
        &mut journal,
        "deny-embedded-dns-bypass",
        networked.resources.clone(),
        [
            "dig",
            "+time=1",
            "+tries=1",
            "+short",
            "@127.0.0.11",
            "example.com",
            "A",
        ],
    );
    assert!(
        embedded_dns_bypass.exit_code != Some(0) || embedded_dns_bypass.stdout.is_empty(),
        "embedded DNS returned an answer: {}",
        String::from_utf8_lossy(&embedded_dns_bypass.stdout),
    );
    let alternate_dns_bypass = exec(
        &mut provider,
        &mut journal,
        "deny-alternate-dns-bypass",
        networked.resources.clone(),
        [
            "dig",
            "+time=1",
            "+tries=1",
            "+short",
            "@8.8.8.8",
            "example.com",
            "A",
        ],
    );
    assert!(
        alternate_dns_bypass.exit_code != Some(0) || alternate_dns_bypass.stdout.is_empty(),
        "alternate DNS returned an answer: {}",
        String::from_utf8_lossy(&alternate_dns_bypass.stdout),
    );
    let direct_ipv4_icmp = exec(
        &mut provider,
        &mut journal,
        "deny-direct-ipv4-icmp",
        networked.resources.clone(),
        ["ping", "-c", "1", "-W", "1", "1.1.1.1"],
    );
    assert_ne!(direct_ipv4_icmp.exit_code, Some(0));
    let direct_ipv6_icmp = exec(
        &mut provider,
        &mut journal,
        "deny-direct-ipv6-icmp",
        networked.resources.clone(),
        ["ping", "-6", "-c", "1", "-W", "1", "2606:4700:4700::1111"],
    );
    assert_ne!(direct_ipv6_icmp.exit_code, Some(0));
    for (operation, endpoint) in [
        ("deny-private-address", "http://10.0.0.1/"),
        ("deny-carrier-grade-nat", "http://100.64.0.1/"),
        ("deny-link-local-metadata", "http://169.254.169.254/"),
        (
            "deny-host-engine-tcp",
            "http://spacesuit-host.internal:2375/_ping",
        ),
    ] {
        let denied = exec(
            &mut provider,
            &mut journal,
            operation,
            networked.resources.clone(),
            [
                "curl",
                "--max-time",
                "2",
                "--silent",
                "--show-error",
                endpoint,
            ],
        );
        assert_ne!(denied.exit_code, Some(0), "{endpoint} was reachable");
    }
    let cannot_administer_network = exec(
        &mut provider,
        &mut journal,
        "deny-workload-network-administration",
        networked.resources.clone(),
        [
            "sudo",
            "-n",
            "ip",
            "link",
            "add",
            "spacesuit-bypass",
            "type",
            "dummy",
        ],
    );
    assert_ne!(cannot_administer_network.exit_code, Some(0));
    for (operation, path) in [
        ("deny-host-engine-socket", "/var/run/docker.sock"),
        (
            "deny-runtime-controller-control",
            "/run/spacesuit/runtime-controller/control.sock",
        ),
        (
            "deny-runtime-controller-admin",
            "/run/spacesuit/runtime-controller-admin/admin.sock",
        ),
        ("deny-tun-device", "/dev/net/tun"),
    ] {
        let absent = exec(
            &mut provider,
            &mut journal,
            operation,
            networked.resources.clone(),
            ["test", "!", "-e", path],
        );
        assert_eq!(absent.exit_code, Some(0), "{path} was exposed");
    }
    let no_network_caps = exec(
        &mut provider,
        &mut journal,
        "verify-workload-caps",
        networked.resources.clone(),
        ["grep", "^CapEff:\\s*0000000000000000$", "/proc/1/status"],
    );
    assert_eq!(no_network_caps.exit_code, Some(0));
    let expected_containers: BTreeSet<String> =
        std::iter::once(networked.resources.container_name.as_str())
            .chain(
                networked
                    .resources
                    .private_engine
                    .iter()
                    .map(|engine| engine.container_name.as_str()),
            )
            .map(str::to_owned)
            .collect();
    // A periodic read-only inspection can overlap these long-running probes.
    // Require its removal within the bounded inspection lifetime, rather than
    // treating an in-flight inspection as a leaked setup container.
    let helpers_removed_deadline = Instant::now() + Duration::from_secs(35);
    loop {
        let observed_containers: BTreeSet<String> = list_owned(
            &cleanup.context,
            ResourceKind::Container,
            &cleanup.owner,
            &cleanup.nonce,
        )
        .into_iter()
        .collect();
        if observed_containers == expected_containers {
            break;
        }
        assert!(
            Instant::now() < helpers_removed_deadline,
            "a network setup or inspection helper did not finish: {observed_containers:?}"
        );
        thread::sleep(Duration::from_millis(200));
    }
    assert!(services.is_healthy());

    let owner_b = Id::new(format!("wp010-smoke-b-{serial}")).unwrap();
    let environment_b_id = Id::new("environment-b").unwrap();
    let nonce_b = Id::new("creation-b").unwrap();
    let plans_b = wp010_network_plans(image.digest(), true, false);
    let policy_b = plans_b.policy.clone();
    let services_b = HostPolicyServices::start(&policy_b).unwrap();
    let request_b = EnsureNetworkedWorkspaceRequest::new(
        EnsureWorkspaceRequest::new(
            owner_b.clone(),
            environment_b_id,
            nonce_b.clone(),
            image.clone(),
            "developer",
            PreparedWorkspace::Local(local_plan_with_id("workspace-strong-b")),
        )
        .unwrap(),
        plans_b,
        services_b.binding().clone(),
        NetworkAdmissionEvidence {
            admission_nonce_digest: Digest::of_text("wp010-b-admission-nonce"),
            supervisor_identity_digest: image.admission_supervisor_identity(),
            tls_evidence_id: Id::new("wp010-b-tls-evidence").unwrap(),
            observed_at: Timestamp::new(jiff::Timestamp::now().to_string()).unwrap(),
        },
    )
    .unwrap();
    let mut cleanup_b = OwnedCleanup::new(cleanup.context.clone(), owner_b, nonce_b);
    let mut journal_b = Journal::open(temporary.join("environment-b.jsonl")).unwrap();
    let mut provider_b = DockerFoundationProvider::new(target);
    let networked_b = networked_workspace_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "ensure-wp010-b",
        "ensure-wp010-b-networked-workspace",
        DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(request_b)),
    ));
    cleanup_b.track(&networked_b.resources);
    networked_b.receipt.validate_for(&policy_b).unwrap();
    assert_ne!(
        networked.resources.network_name,
        networked_b.resources.network_name
    );
    for environment in [&networked.resources, &networked_b.resources] {
        assert_eq!(
            network_member_names(
                &cleanup.context,
                environment.network_name.as_deref().unwrap()
            ),
            BTreeSet::from([
                environment.container_name.clone(),
                "spacesuit-radio-hub".to_owned(),
            ])
        );
    }
    let mut admission_b = AdmissionSupervisor::from_journal(journal_b.records());
    provider_b
        .open_operational_network_admission(
            Id::new("open-wp010-b-admission").unwrap(),
            &networked_b,
            services_b.health_handle(),
            &mut admission_b,
            &mut journal_b,
        )
        .unwrap();
    assert!(admission_b.allows(WorkloadGate::Codex));
    assert!(admission_b.allows(WorkloadGate::Radio));
    let mut hub_identity_b = HubEphemeralSshIdentity::create(&cleanup.context, serial, "b");
    let (_app_server_b, _ready_b) = start_and_prove_hub_session(
        &cleanup.context,
        &mut provider_b,
        &mut journal_b,
        &networked_b.resources,
        &hub_identity_b,
        "strong-b",
        1,
        42,
    );

    let a_ipv4 = container_network_ipv4(
        &cleanup.context,
        &networked.resources.container_name,
        networked.resources.network_name.as_deref().unwrap(),
    );
    let b_ipv4 = container_network_ipv4(
        &cleanup.context,
        &networked_b.resources.container_name,
        networked_b.resources.network_name.as_deref().unwrap(),
    );
    for (provider, journal, operation, source, destination) in [
        (
            &mut provider,
            &mut journal,
            "deny-strong-a-to-b-ssh",
            networked.resources.clone(),
            b_ipv4.as_str(),
        ),
        (
            &mut provider_b,
            &mut journal_b,
            "deny-strong-b-to-a-ssh",
            networked_b.resources.clone(),
            a_ipv4.as_str(),
        ),
    ] {
        let preflight = exec(
            provider,
            journal,
            &format!("{operation}-tool-preflight"),
            source.clone(),
            ["test", "-x", "/usr/bin/ssh-keyscan"],
        );
        assert_eq!(preflight.exit_code, Some(0));
        let denied = exec(
            provider,
            journal,
            operation,
            source,
            ["ssh-keyscan", "-T", "2", "-p", "2222", destination],
        );
        assert_ne!(denied.exit_code, Some(0));
        assert!(denied.stdout.is_empty());
    }

    hub_identity_b.finish();
    drop(services_b);
    let degraded_deadline = Instant::now() + Duration::from_secs(3);
    while admission_b.allows(WorkloadGate::Credentials) && Instant::now() < degraded_deadline {
        thread::sleep(Duration::from_millis(50));
    }
    assert!(docker_container_running(
        &cleanup.context,
        &networked_b.resources.container_name
    ));
    assert!(admission_b.allows(WorkloadGate::Codex));
    assert!(admission_b.allows(WorkloadGate::AttachOrExec));
    for gate in [
        WorkloadGate::ProjectEntrypoint,
        WorkloadGate::Credentials,
        WorkloadGate::Projections,
        WorkloadGate::Authority,
    ] {
        assert!(!admission_b.allows(gate));
    }
    let work = exec(
        &mut provider_b,
        &mut journal_b,
        "work-without-policy-services",
        networked_b.resources.clone(),
        [
            "sh",
            "-c",
            "printf survived > /workspace/observation-loss; test -s /workspace/observation-loss",
        ],
    );
    assert_eq!(work.exit_code, Some(0));

    // Controller recreation consumes the persisted binding, not a fresh
    // launch or nonce. Service recovery reuses the exact recorded ports.
    let recorded = provider_b
        .network_admission_record(&networked_b.resources)
        .unwrap()
        .unwrap();
    let persisted = serde_json::to_vec(&recorded).unwrap();
    let target = provider_b.target().clone();
    drop(provider_b);
    assert!(admission_b.allows(WorkloadGate::Codex));
    let recorded: DockerNetworkAdmissionRecord = serde_json::from_slice(&persisted).unwrap();
    let mut services_b = HostPolicyServices::resume(&policy_b, &recorded.services).unwrap();
    assert!(!services_b.is_healthy());
    let mut provider_b = DockerFoundationProvider::new(target);
    admission_b = AdmissionSupervisor::from_journal(journal_b.records());
    provider_b
        .resume_network_admission(
            &networked_b.resources,
            &recorded,
            services_b.health_handle(),
            &mut admission_b,
        )
        .unwrap();
    assert!(!admission_b.allows(WorkloadGate::Credentials));
    assert!(services_b.recover().unwrap());
    let recovery_deadline = Instant::now() + Duration::from_secs(40);
    while !admission_b.allows(WorkloadGate::Credentials) && Instant::now() < recovery_deadline {
        thread::sleep(Duration::from_millis(100));
    }
    let recovered = provider_b
        .network_admission_record(&networked_b.resources)
        .unwrap()
        .unwrap();
    assert_eq!(
        recovered.snapshot.observation,
        AdmissionObservation::Healthy
    );
    assert_eq!(recovered.snapshot.binding, recorded.snapshot.binding);
    assert_eq!(services_b.binding(), &recorded.services);
    let work = exec(
        &mut provider_b,
        &mut journal_b,
        "work-after-observation-recovery",
        networked_b.resources.clone(),
        [
            "sh",
            "-c",
            "test \"$(cat /workspace/observation-loss)\" = survived",
        ],
    );
    assert_eq!(work.exit_code, Some(0));
    // The fixture keeps its original context solely as an independent oracle.
    // The provider and its monitor can use only the partitioned connection.
    let work = exec(
        &mut provider_b,
        &mut journal_b,
        "start-api-loss-work",
        networked_b.resources.clone(),
        [
            "sh",
            "-c",
            r#"mkdir /workspace/api-loss; (while test ! -e /workspace/api-loss/done; do
printf . >> /workspace/api-loss/work
if curl --silent --max-time 5 --output /dev/null https://api.openai.com/; then printf . >> /workspace/api-loss/allowed; fi
if curl --silent --max-time 1 --output /dev/null https://1.1.1.1/; then printf ipv4 >> /workspace/api-loss/forbidden; fi
if curl --silent --max-time 1 --output /dev/null 'https://[2606:4700:4700::1111]/'; then printf ipv6 >> /workspace/api-loss/forbidden; fi
done) </dev/null >/dev/null 2>&1 &"#,
        ],
    );
    assert_eq!(work.exit_code, Some(0));
    let counters = || {
        let output = Command::new("docker").args([
            "--context", &cleanup.context, "exec", "--user", "developer",
            networked_b.resources.compute_instance_id.as_ref().unwrap().as_str(),
            "sh", "-ec", "for name in work allowed forbidden; do if test -f /workspace/api-loss/$name; then wc -c < /workspace/api-loss/$name; else printf '0\\n'; fi; done",
        ]).output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout)
            .unwrap()
            .split_whitespace()
            .map(|value| value.parse::<u64>().unwrap())
            .collect::<Vec<_>>()
    };
    {
        let _outage = observation_context.disconnect();
        let before = counters();
        let degraded_deadline = Instant::now() + Duration::from_secs(45);
        while admission_b.allows(WorkloadGate::Credentials) && Instant::now() < degraded_deadline {
            thread::sleep(Duration::from_millis(100));
        }
        assert!(admission_b.allows(WorkloadGate::Codex));
        assert!(!admission_b.allows(WorkloadGate::Credentials));
        assert!(!admission_b.allows(WorkloadGate::Projections));
        assert!(!admission_b.allows(WorkloadGate::Authority));
        assert!(services_b.is_healthy());
        let after = counters();
        assert!(
            after[0] > before[0],
            "background work stopped during API loss"
        );
        assert!(
            after[1] > before[1],
            "allowed traffic stopped during API loss"
        );
        assert_eq!(after[2], 0, "forbidden traffic escaped during API loss");
    }
    let recovery_deadline = Instant::now() + Duration::from_secs(45);
    while !admission_b.allows(WorkloadGate::Credentials) && Instant::now() < recovery_deadline {
        thread::sleep(Duration::from_millis(100));
    }
    assert!(admission_b.allows(WorkloadGate::Credentials));
    let after_outage = provider_b
        .network_admission_record(&networked_b.resources)
        .unwrap()
        .unwrap();
    assert_eq!(after_outage.snapshot.binding, recorded.snapshot.binding);
    let work = exec(
        &mut provider_b,
        &mut journal_b,
        "finish-api-loss-work",
        networked_b.resources.clone(),
        ["touch", "/workspace/api-loss/done"],
    );
    assert_eq!(work.exit_code, Some(0));
    let stopped_b = workspace_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "stop-wp010-b",
        "stop-recovered-wp010-b",
        DockerFoundationRequest::Stop(networked_b.resources),
    ));
    assert!(!stopped_b.running);
    cleanup_response(invoke_operation(
        &mut provider_b,
        &mut journal_b,
        "remove-wp010-b",
        "remove-wp010-b-networked-workspace",
        DockerFoundationRequest::Remove(
            RemoveWorkspaceRequest::new(
                stopped_b,
                Id::new("remove-wp010-b-authorization").unwrap(),
                [
                    DockerCleanupScope::Compute,
                    DockerCleanupScope::Workspace,
                    DockerCleanupScope::CodexSession,
                ],
            )
            .unwrap(),
        ),
    ));
    drop(provider_b);
    drop(journal_b);
    cleanup_b.finish();

    hub_identity_a.finish();
    let changed_inventory = Command::new("docker")
        .args([
            "--context",
            &cleanup.context,
            "run",
            "--rm",
            "--pull",
            "never",
            "--name",
            &format!("spacesuit-wp010-inventory-change-{serial}"),
            "--label",
            &format!("dev.spacesuit.owner={}", cleanup.owner),
            "--label",
            &format!("dev.spacesuit.creation-nonce={}", cleanup.nonce),
            "--network",
            &format!("container:{}", networked.resources.container_name),
            "--cap-drop",
            "ALL",
            "--cap-add",
            "NET_ADMIN",
            "--security-opt",
            "no-new-privileges",
            "--memory",
            "128m",
            "--pids-limit",
            "64",
            "--user",
            "0",
            "--read-only",
            "--entrypoint",
            "/bin/sh",
            image.as_str(),
            "-eu",
            "-c",
            "ip link add spacesuit-test type dummy; ip link set spacesuit-test up",
        ])
        .output()
        .unwrap();
    assert!(
        changed_inventory.status.success(),
        "{}",
        String::from_utf8_lossy(&changed_inventory.stderr)
    );
    let stopped_deadline = Instant::now() + Duration::from_secs(65);
    while Instant::now() < stopped_deadline
        && docker_container_running(&cleanup.context, &networked.resources.container_name)
    {
        thread::sleep(Duration::from_millis(50));
    }
    assert!(!docker_container_running(
        &cleanup.context,
        &networked.resources.container_name
    ));
    if let Some(private_engine) = &networked.resources.private_engine {
        let stopped_deadline = Instant::now() + Duration::from_secs(12);
        while Instant::now() < stopped_deadline
            && docker_container_running(&cleanup.context, &private_engine.container_name)
        {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(!docker_container_running(
            &cleanup.context,
            &private_engine.container_name
        ));
    }
    assert!(!admission.allows(WorkloadGate::Codex));
    let permit = admission.permit().unwrap();
    let proof_deadline = Instant::now() + Duration::from_secs(15);
    while permit.quiescence().is_none() && Instant::now() < proof_deadline {
        thread::sleep(Duration::from_millis(50));
    }
    let quiescence = permit
        .quiescence()
        .expect("independent halt read-back completed");
    assert!(quiescence.cutoff_program_digest.is_some());
    assert!(quiescence.proof.is_contained());
    assert_eq!(
        quiescence.proof.origin_proofs.len(),
        if private_engine_enabled { 2 } else { 1 }
    );
    assert!(services.is_healthy());
    drop(services);
    let mut scopes = vec![
        DockerCleanupScope::Compute,
        DockerCleanupScope::Workspace,
        DockerCleanupScope::CodexSession,
    ];
    if networked.resources.private_engine.is_some() {
        scopes.push(DockerCleanupScope::Engine);
    }
    cleanup_response(invoke_operation(
        &mut provider,
        &mut journal,
        "remove-wp010",
        "remove-wp010-networked-workspace",
        DockerFoundationRequest::Remove(
            RemoveWorkspaceRequest::new(
                networked.resources,
                Id::new("remove-wp010-authorization").unwrap(),
                scopes,
            )
            .unwrap(),
        ),
    ));
    drop(provider);
    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

mod plan_fixture {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/plan.rs"
    ));
}

fn bind_request(
    target: &DockerTarget,
    operation: Id,
    key: Id,
    payload: DockerFoundationRequest,
) -> ProviderRequest<DockerFoundationRequest> {
    if matches!(payload, DockerFoundationRequest::Discover) {
        return DockerFoundationRequest::discovery(
            target,
            Id::new("discovery-project").unwrap(),
            Id::new("discovery-environment").unwrap(),
            operation,
            key,
        )
        .unwrap();
    }
    let owner = payload.owner().unwrap().0;
    let configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
        format!(
            "schema_version: \"1\"\nproject: {{name: {owner}}}\nworkspace: {{mode: local-only}}\n"
        )
        .as_bytes(),
    )
    .unwrap();
    let plan = plan_fixture::compile(&configuration);
    payload
        .bind(target, &plan, operation.clone(), key)
        .unwrap_or_else(|error| panic!("binding operation {operation} failed: {error:?}"))
}

fn invoke_operation(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    operation: &str,
    _intent: &str,
    payload: DockerFoundationRequest,
) -> ProviderResponse<DockerFoundationResponse> {
    let request = bind_request(
        provider.target(),
        Id::new(operation).unwrap(),
        Id::new(format!("{operation}-key")).unwrap(),
        payload,
    );
    let response =
        invoke(provider, journal, TIMESTAMP, TIMESTAMP, request).unwrap_or_else(|error| {
            panic!("operation {operation} failed before a response: {error:?}")
        });
    assert_eq!(
        response.envelope.status,
        ProviderStatus::Succeeded,
        "operation {operation} failed: {:?}",
        response.payload
    );
    response
}

fn workspace_response(response: ProviderResponse<DockerFoundationResponse>) -> DockerResourceSet {
    match response.payload {
        DockerFoundationResponse::Workspace(resources) => *resources,
        _ => panic!("provider did not return workspace resources"),
    }
}

fn cleanup_response(response: ProviderResponse<DockerFoundationResponse>) -> DockerCleanupReceipt {
    match response.payload {
        DockerFoundationResponse::Cleanup(receipt) => receipt,
        _ => panic!("provider did not return a cleanup receipt"),
    }
}

fn networked_workspace_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> spacesuit_provider_docker::DockerNetworkedWorkspace {
    match response.payload {
        DockerFoundationResponse::NetworkedWorkspace(workspace) => *workspace,
        _ => panic!("provider did not return a networked workspace"),
    }
}

fn app_server_response(response: ProviderResponse<DockerFoundationResponse>) -> AppServerProcess {
    match response.payload {
        DockerFoundationResponse::AppServer(process) => process,
        _ => panic!("provider did not return app-server state"),
    }
}

struct OwnedObservationContext {
    name: String,
    source: String,
    description: String,
}

impl OwnedObservationContext {
    fn create(source: &str, serial: u128) -> Self {
        let name = format!("spacesuit-wp026-observation-{serial}");
        let description = format!("Spacesuit WP-026 observation test {serial}");
        let absent = Command::new("docker")
            .args(["context", "inspect", &name])
            .output()
            .unwrap();
        assert!(!absent.status.success(), "test context already exists");
        let created = Command::new("docker")
            .args([
                "context",
                "create",
                &name,
                "--from",
                source,
                "--description",
                &description,
            ])
            .output()
            .unwrap();
        assert!(created.status.success(), "test context creation failed");
        Self {
            name,
            source: source.to_owned(),
            description,
        }
    }

    fn disconnect(&self) -> ObservationOutage<'_> {
        let endpoint = if cfg!(windows) {
            format!("host=npipe:////./pipe/{}", self.name)
        } else {
            format!("host=unix:///tmp/{}.sock", self.name)
        };
        let changed = Command::new("docker")
            .args(["context", "update", &self.name, "--docker", &endpoint])
            .output()
            .unwrap();
        assert!(changed.status.success(), "test API partition failed");
        ObservationOutage(self)
    }
}

impl Drop for OwnedObservationContext {
    fn drop(&mut self) {
        let inspected = Command::new("docker")
            .args(["context", "inspect", &self.name])
            .output()
            .unwrap();
        let metadata = serde_json::from_slice::<serde_json::Value>(&inspected.stdout).ok();
        if inspected.status.success()
            && metadata
                .as_ref()
                .and_then(|value| value[0]["Name"].as_str())
                == Some(self.name.as_str())
            && metadata
                .as_ref()
                .and_then(|value| value[0]["Metadata"]["Description"].as_str())
                == Some(self.description.as_str())
        {
            let removed = Command::new("docker")
                .args(["context", "rm", &self.name])
                .output()
                .unwrap();
            assert!(
                removed.status.success(),
                "owned test context was not removed"
            );
        } else if !thread::panicking() {
            panic!("test context ownership could not be verified for removal");
        }
    }
}

struct ObservationOutage<'a>(&'a OwnedObservationContext);

impl Drop for ObservationOutage<'_> {
    fn drop(&mut self) {
        let restored = Command::new("docker")
            .args([
                "context",
                "update",
                &self.0.name,
                "--docker",
                &format!("from={}", self.0.source),
            ])
            .output()
            .unwrap();
        assert!(
            restored.status.success(),
            "test API connection was not restored"
        );
    }
}

struct HubEphemeralSshIdentity {
    context: String,
    directory: String,
    public_key: Vec<u8>,
    finished: bool,
}

impl HubEphemeralSshIdentity {
    fn create(context: &str, serial: u128, label: &str) -> Self {
        let directory = format!("/tmp/spacesuit-phase8-ssh-{serial}-{label}");
        let created = Command::new("docker")
            .args([
                "--context",
                context,
                "container",
                "exec",
                "--user",
                "10001:10001",
                "spacesuit-radio-hub",
                "mkdir",
                "--mode",
                "0700",
                &directory,
            ])
            .output()
            .expect("Hub SSH identity directory creation starts");
        assert!(
            created.status.success(),
            "Hub SSH identity directory creation failed: {}",
            String::from_utf8_lossy(&created.stderr)
        );
        let private_key = format!("{directory}/id_ed25519");
        let generated = Command::new("docker")
            .args([
                "--context",
                context,
                "container",
                "exec",
                "--user",
                "10001:10001",
                "spacesuit-radio-hub",
                "/usr/bin/ssh-keygen",
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-C",
                "spacesuit-phase8",
                "-f",
                &private_key,
            ])
            .output()
            .expect("Hub SSH identity generation starts");
        assert!(
            generated.status.success(),
            "Hub SSH identity generation failed: {}",
            String::from_utf8_lossy(&generated.stderr)
        );
        let public = Command::new("docker")
            .args([
                "--context",
                context,
                "container",
                "exec",
                "--user",
                "10001:10001",
                "spacesuit-radio-hub",
                "cat",
                &format!("{private_key}.pub"),
            ])
            .output()
            .expect("Hub SSH public-key read starts");
        assert!(
            public.status.success() && !public.stdout.is_empty(),
            "Hub SSH public-key read failed: {}",
            String::from_utf8_lossy(&public.stderr)
        );
        Self {
            context: context.to_owned(),
            directory,
            public_key: public.stdout,
            finished: false,
        }
    }

    fn install_known_host(&self, ready: &RuntimeSshReady) {
        let endpoint = ready
            .radio_endpoint
            .as_ref()
            .expect("Radio endpoint is present");
        let line = format!(
            "[{}]:{} {}\n",
            endpoint.host, endpoint.port, ready.host_public_key
        );
        let mut command = Command::new("docker");
        command.args([
            "--context",
            &self.context,
            "container",
            "exec",
            "--interactive",
            "--user",
            "10001:10001",
            "spacesuit-radio-hub",
            "/bin/sh",
            "-c",
            "umask 077; cat > \"$1\"",
            "spacesuit-phase8-known-host",
            &format!("{}/known_hosts", self.directory),
        ]);
        let written = run_command_with_stdin(command, line.as_bytes());
        assert!(
            written.status.success(),
            "Hub known-host installation failed: {}",
            String::from_utf8_lossy(&written.stderr)
        );
    }

    fn private_key(&self) -> Zeroizing<Vec<u8>> {
        let output = Command::new("docker")
            .args([
                "--context",
                &self.context,
                "container",
                "exec",
                "--user",
                "10001:10001",
                "spacesuit-radio-hub",
                "cat",
                &format!("{}/id_ed25519", self.directory),
            ])
            .output()
            .expect("Hub SSH private-key transfer starts");
        assert!(
            output.status.success() && !output.stdout.is_empty(),
            "Hub SSH private-key transfer failed"
        );
        Zeroizing::new(output.stdout)
    }

    fn finish(&mut self) {
        assert!(self.cleanup(), "ephemeral Hub SSH identity was not removed");
        self.finished = true;
    }

    fn cleanup(&self) -> bool {
        let files = [
            format!("{}/id_ed25519", self.directory),
            format!("{}/id_ed25519.pub", self.directory),
            format!("{}/known_hosts", self.directory),
        ];
        let removed = Command::new("docker")
            .args([
                "--context",
                &self.context,
                "container",
                "exec",
                "--user",
                "10001:10001",
                "spacesuit-radio-hub",
                "rm",
                "-f",
                &files[0],
                &files[1],
                &files[2],
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let directory_removed = Command::new("docker")
            .args([
                "--context",
                &self.context,
                "container",
                "exec",
                "--user",
                "10001:10001",
                "spacesuit-radio-hub",
                "rmdir",
                &self.directory,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let absent = Command::new("docker")
            .args([
                "--context",
                &self.context,
                "container",
                "exec",
                "--user",
                "10001:10001",
                "spacesuit-radio-hub",
                "test",
                "!",
                "-e",
                &self.directory,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        removed.is_ok_and(|status| status.success())
            && directory_removed.is_ok_and(|status| status.success())
            && absent.is_ok_and(|status| status.success())
    }
}

impl Drop for HubEphemeralSshIdentity {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.cleanup();
        }
    }
}

fn run_command_with_stdin(mut command: Command, input: &[u8]) -> std::process::Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Docker stdin command starts");
    child
        .stdin
        .take()
        .expect("Docker stdin is piped")
        .write_all(input)
        .expect("Docker stdin write succeeds");
    child.wait_with_output().expect("Docker command completes")
}

#[allow(
    clippy::too_many_arguments,
    reason = "the smoke helper keeps each independently varied journey input explicit"
)]
fn start_and_prove_hub_session(
    context: &str,
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    resources: &DockerResourceSet,
    identity: &HubEphemeralSshIdentity,
    label: &str,
    environment_generation: u64,
    desktop_key_seed: u8,
) -> (AppServerProcess, RuntimeSshReady) {
    let runtime = match invoke_operation(
        provider,
        journal,
        &format!("inspect-{label}-codex"),
        &format!("inspect-{label}-codex"),
        DockerFoundationRequest::InspectCodex(resources.clone()),
    )
    .payload
    {
        DockerFoundationResponse::CodexRuntime(runtime) => runtime,
        _ => panic!("provider did not return the image Codex identity"),
    };
    let app_server_id = Id::new(format!("app-server-{label}")).unwrap();
    let request = AppServerRequest::new(
        resources.clone(),
        app_server_id.clone(),
        1,
        runtime.runtime_digest,
    )
    .unwrap();
    let process = app_server_response(invoke_operation(
        provider,
        journal,
        &format!("start-{label}-app-server"),
        &format!("start-{label}-app-server"),
        DockerFoundationRequest::StartAppServer(request),
    ));
    let desktop_key = synthetic_ed25519_public_key(desktop_key_seed);
    let ready = provider
        .start_environment_ssh(
            resources,
            &process,
            Some(&desktop_key),
            Some((&identity.public_key, environment_generation)),
        )
        .unwrap();
    identity.install_known_host(&ready);

    let expected = AgentSessionIdentity::new(
        SessionIdentifier::new(resources.owner_id.as_str().to_owned()).unwrap(),
        SessionIdentifier::new(resources.environment_id.as_str().to_owned()).unwrap(),
        SessionIdentifier::new(app_server_id.as_str().to_owned()).unwrap(),
        environment_generation,
    )
    .unwrap();
    connect_agent_session_from_hub(context, identity, &ready, expected);
    (process, ready)
}

fn connect_agent_session_from_hub(
    context: &str,
    identity: &HubEphemeralSshIdentity,
    ready: &RuntimeSshReady,
    expected: AgentSessionIdentity,
) {
    let endpoint = ready
        .radio_endpoint
        .as_ref()
        .expect("Radio endpoint is present");
    let mut child = Command::new("docker")
        .args([
            "--context",
            context,
            "container",
            "exec",
            "--interactive",
            "--user",
            "10001:10001",
            "spacesuit-radio-hub",
            "/usr/bin/timeout",
            "10",
            "/usr/bin/ssh",
            "-T",
            "-F",
            "/dev/null",
            "-p",
        ])
        .arg(endpoint.port.to_string())
        .args([
            "-i",
            &format!("{}/id_ed25519", identity.directory),
            "-oBatchMode=yes",
            "-oIdentitiesOnly=yes",
            "-oIdentityAgent=none",
            "-oStrictHostKeyChecking=yes",
            &format!("-oUserKnownHostsFile={}/known_hosts", identity.directory),
            "-oGlobalKnownHostsFile=/dev/null",
            "-oUpdateHostKeys=no",
            "-oClearAllForwardings=yes",
            "-oForwardAgent=no",
            "-oForwardX11=no",
            "-oRequestTTY=no",
            "-oConnectTimeout=5",
            &format!("{}@{}", endpoint.runtime_user, endpoint.host),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("Hub environment SSH starts");
    let reader = child.stdout.take().expect("Hub SSH stdout is piped");
    let writer = child.stdin.take().expect("Hub SSH stdin is piped");
    let session = match SessionClient::connect(reader, writer, expected.clone()) {
        Ok(session) => session,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            panic!("Hub environment session handshake failed: {error:?}");
        }
    };
    assert_eq!(session.identity(), &expected);
    assert!(session.connection_generation() > 0);
    drop(session);
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && child.try_wait().unwrap().is_none() {
        thread::sleep(Duration::from_millis(20));
    }
    if child.try_wait().unwrap().is_none() {
        let _ = child.kill();
    }
    let _ = child.wait();
}

fn assert_same_hub_key_rejected_from_non_hub(
    context: &str,
    image: &ContainerImage,
    network: &str,
    ready: &RuntimeSshReady,
    identity: &HubEphemeralSshIdentity,
    serial: u128,
) {
    let endpoint = ready
        .radio_endpoint
        .as_ref()
        .expect("Radio endpoint is present");
    let target_ipv4 = container_network_ipv4(context, &endpoint.host, network);
    let preflight = Command::new("docker")
        .args([
            "--context",
            context,
            "container",
            "run",
            "--rm",
            "--pull",
            "never",
            "--entrypoint",
            "/bin/sh",
            image.as_str(),
            "-c",
            "test -x /usr/bin/ssh && test -x /usr/bin/timeout",
        ])
        .output()
        .expect("non-Hub SSH client preflight starts");
    assert!(
        preflight.status.success(),
        "non-Hub SSH client preflight failed: {}",
        String::from_utf8_lossy(&preflight.stderr)
    );
    let helper_name = format!("spacesuit-phase8-non-hub-{serial}");
    let script = r#"set -eu
umask 077
cat > /tmp/id_ed25519
exec /usr/bin/timeout 6 /usr/bin/ssh -vv -T -F /dev/null -p 2222 -i /tmp/id_ed25519 -oBatchMode=yes -oIdentitiesOnly=yes -oIdentityAgent=none -oStrictHostKeyChecking=no -oUserKnownHostsFile=/dev/null -oGlobalKnownHostsFile=/dev/null -oUpdateHostKeys=no -oClearAllForwardings=yes -oForwardAgent=no -oForwardX11=no -oRequestTTY=no -oConnectTimeout=3 "developer@$1"
"#;
    let mut command = Command::new("docker");
    command.args([
        "--context",
        context,
        "container",
        "run",
        "--rm",
        "--pull",
        "never",
        "--name",
        &helper_name,
        "--network",
        network,
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--read-only",
        "--tmpfs",
        "/tmp:rw,nosuid,nodev,size=4m,mode=0700,uid=10001,gid=10001",
        "--user",
        "10001:10001",
        "--env",
        "HOME=/tmp",
        "--entrypoint",
        "/bin/sh",
        image.as_str(),
        "-c",
        script,
        "spacesuit-phase8-non-hub",
        &target_ipv4,
    ]);
    let private_key = identity.private_key();
    let attempted = run_command_with_stdin(command, &private_key);
    let stderr = String::from_utf8_lossy(&attempted.stderr);
    assert!(
        !attempted.status.success(),
        "non-Hub SSH unexpectedly succeeded"
    );
    assert!(
        !stderr.contains("Authenticated to"),
        "the Hub credential authenticated from a non-Hub source"
    );
    assert!(
        !stderr.contains("Remote protocol version"),
        "the private SSH listener was reachable from a non-Hub source"
    );
    assert_eq!(
        network_member_names(context, network),
        BTreeSet::from([endpoint.host.clone(), "spacesuit-radio-hub".to_owned()])
    );
}

fn synthetic_ed25519_public_key(seed: u8) -> Vec<u8> {
    let mut blob = Vec::with_capacity(51);
    blob.extend_from_slice(&11_u32.to_be_bytes());
    blob.extend_from_slice(b"ssh-ed25519");
    blob.extend_from_slice(&32_u32.to_be_bytes());
    blob.extend_from_slice(&[seed; 32]);
    format!("ssh-ed25519 {}", STANDARD.encode(blob)).into_bytes()
}

fn initialize_probe(tunnel: &RemoteTunnel) {
    let endpoint = tunnel.endpoint();
    let token = tunnel.auth_token();
    let address = endpoint.strip_prefix("ws://").unwrap();
    let stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut request = endpoint.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
    );
    let (mut websocket, _) = client(request, stream).unwrap();
    websocket
        .send(Message::Text(
            serde_json::json!({
                "id": 1,
                "method": "initialize",
                "params": {
                    "clientInfo": {
                        "name": "spacesuit-wp006-smoke",
                        "title": "Spacesuit WP-006 smoke",
                        "version": "0.1.0"
                    },
                    "capabilities": {"experimentalApi": true}
                }
            })
            .to_string()
            .into(),
        ))
        .unwrap();
    loop {
        let message = websocket.read().unwrap_or_else(|error| {
            panic!(
                "initialize read failed: {error}; tunnel health: {:?}",
                tunnel.check_health()
            )
        });
        let Message::Text(message) = message else {
            continue;
        };
        let value: serde_json::Value = serde_json::from_str(&message).unwrap();
        if value.get("id") == Some(&serde_json::json!(1)) {
            assert_eq!(
                value.pointer("/result/platformOs"),
                Some(&serde_json::json!("linux"))
            );
            break;
        }
    }
    websocket
        .send(Message::Text(
            serde_json::json!({"method": "initialized"})
                .to_string()
                .into(),
        ))
        .unwrap();
    websocket.close(None).unwrap();
}

fn assert_unauthorized(endpoint: &str) {
    let address = endpoint.strip_prefix("ws://").unwrap();
    let stream = TcpStream::connect(address).unwrap();
    let mut request = endpoint.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_static("Bearer wrong-token"),
    );
    let error = client(request, stream).unwrap_err();
    match error {
        tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response)) => {
            assert_eq!(
                response.status(),
                tungstenite::http::StatusCode::UNAUTHORIZED
            );
        }
        other => panic!("unexpected unauthorized handshake result: {other}"),
    }
}

fn exec<const N: usize>(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    operation: &str,
    resources: DockerResourceSet,
    argv: [&str; N],
) -> spacesuit_provider_docker::CapturedExecResult {
    let response = invoke_operation(
        provider,
        journal,
        operation,
        operation,
        DockerFoundationRequest::Exec(
            CapturedExecRequest::new(resources, argv.into_iter().map(str::to_owned).collect())
                .unwrap(),
        ),
    );
    match response.payload {
        DockerFoundationResponse::Exec(result) => result,
        _ => panic!("provider did not return captured exec output"),
    }
}

fn local_plan() -> WorkspacePlan {
    local_plan_with_id("workspace-1")
}

fn local_plan_with_id(workspace_id: &str) -> WorkspacePlan {
    serde_json::from_value(json!({
        "workspaceId": workspace_id,
        "runtimePath": "/workspace",
        "creation": {"mode": "local-only", "initialBranch": "main"},
        "durability": "durable",
        "pushPolicy": "disabled-until-user-configures"
    }))
    .unwrap()
}

fn trim_exec(result: spacesuit_provider_docker::CapturedExecResult) -> Vec<u8> {
    assert_eq!(result.exit_code, Some(0));
    let start = result
        .stdout
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(result.stdout.len());
    let end = result
        .stdout
        .iter()
        .rposition(|byte| !byte.is_ascii_whitespace())
        .map_or(start, |index| index + 1);
    result.stdout[start..end].to_vec()
}

fn wp010_network_plans(
    selected_image_digest: Digest,
    include_private_control_ingress: bool,
    include_private_engine: bool,
) -> CompiledNetworkControlPlans {
    let origin = NetworkId::new("primary-runtime").unwrap();
    let mut origins = vec![GovernedOrigin {
        origin_id: origin.clone(),
        class: OriginClass::PrimaryRuntime,
        provider: NetworkProvider::Docker,
        ownership_id: NetworkId::new("wp010-owner").unwrap(),
        control_handle: NetworkId::new("wp010-primary-container").unwrap(),
    }];
    if include_private_engine {
        origins.push(GovernedOrigin {
            origin_id: NetworkId::new("private-engine-workload").unwrap(),
            class: OriginClass::PrivateEngineWorkload,
            provider: NetworkProvider::Docker,
            ownership_id: NetworkId::new("wp010-owner").unwrap(),
            control_handle: NetworkId::new("wp010-private-engine").unwrap(),
        });
    }
    let origin_ids = origins
        .iter()
        .map(|origin| origin.origin_id.clone())
        .collect();
    let policy_id = NetworkId::new("wp010-network-policy").unwrap();
    let active_codex_egress = CodexEgressRequirement::active(vec![
        ManagedCodexRoute::new(
            NetworkId::new("codex-model").unwrap(),
            ManagedRoutePurpose::CodexModel,
            spacesuit_core::network_control::DnsName::new("api.openai.com").unwrap(),
        ),
        ManagedCodexRoute::new(
            NetworkId::new("codex-authentication").unwrap(),
            ManagedRoutePurpose::CodexAuthentication,
            spacesuit_core::network_control::DnsName::new("auth.openai.com").unwrap(),
        ),
    ])
    .unwrap();
    let policy = NetworkPolicyPlan {
        policy_id: policy_id.clone(),
        input: EffectiveNetworkInput {
            plan_fingerprint: Digest::of_text("wp010-network-plan"),
            default_egress: DefaultEgress::Deny,
            routes: Vec::new(),
            dns_mode: DnsMode::HostPolicyResolverOnly,
            dns_servers: Vec::new(),
            requested_publications: vec![
                spacesuit_core::network_control::RequestedPublication::codex_desktop_ssh().unwrap(),
            ],
            governed_origins: origins,
            codex_egress: active_codex_egress,
            containment_eligibility: ContainmentEligibility::new(
                Digest::of_text("wp010-authority-report"),
                std::iter::empty(),
            ),
        },
        provider: NetworkProvider::Docker,
        tls_handling: TlsHandling::EndToEndPassThrough,
        rules: vec![EnforcementRule {
            rule_id: NetworkId::new("wp010-default-deny").unwrap(),
            origin_ids,
            action: EnforcementAction::DenyDefault,
            route_id: None,
        }],
        private_control_ingress: include_private_control_ingress
            .then(|| PrivateControlIngress::radio_hub_ssh().unwrap())
            .into_iter()
            .collect(),
        interface_inventory_digest: local_interface_inventory_digest(),
        topology: LocalSingleContainerTopology::new(
            selected_image_digest,
            RemoteAppServerTransport::Disabled,
        )
        .into(),
        listener_binding_digest: None,
        admission_gate: AdmissionGatePlan::default(),
        enforcement_placement:
            EnforcementPlacement::PrimaryNetworkNamespaceKernelWorkloadInaccessible,
        unmatched_traffic_disposition:
            UnmatchedTrafficDisposition::DenyBothDirectionsAllIpProtocols,
        origin_identity_binding: OriginIdentityBinding::ProviderObservedAntiSpoof,
        data_plane_failure_mode: DataPlaneFailureMode::DenyOrNoConnectivity,
    };
    policy.validate().unwrap();
    let gateway = GatewayPlan::local(
        policy_id.clone(),
        NetworkId::new("wp010-gateway").unwrap(),
        NetworkId::new("wp010-resolver").unwrap(),
        NetworkId::new("wp010-gateway-health").unwrap(),
        NetworkId::new("wp010-resolver-health").unwrap(),
    );
    gateway.validate().unwrap();
    let publications =
        PublicationPlan::new(policy_id, policy.input.requested_publications.clone()).unwrap();
    CompiledNetworkControlPlans {
        policy,
        gateway,
        publications,
    }
}

fn docker_container_running(context: &str, name: &str) -> bool {
    Command::new("docker")
        .args([
            "--context",
            context,
            "container",
            "inspect",
            "--format",
            "{{.State.Running}}",
            name,
        ])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .is_some_and(|output| output.stdout == b"true\n" || output.stdout == b"true\r\n")
}

fn network_member_names(context: &str, network: &str) -> BTreeSet<String> {
    let output = Command::new("docker")
        .args([
            "--context",
            context,
            "network",
            "inspect",
            "--format",
            "{{json .Containers}}",
            network,
        ])
        .output()
        .expect("Docker network inspection starts");
    assert!(
        output.status.success(),
        "Docker network inspection failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .unwrap()
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(_, member)| member.get("Name").and_then(serde_json::Value::as_str))
        .map(str::to_owned)
        .collect()
}

fn container_network_ipv4(context: &str, container: &str, network: &str) -> String {
    let inspected = Command::new("docker")
        .args(["--context", context, "container", "inspect", container])
        .output()
        .expect("Docker container network inspection starts");
    assert!(
        inspected.status.success(),
        "Docker container network inspection failed: {}",
        String::from_utf8_lossy(&inspected.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
    value
        .as_array()
        .and_then(|values| values.first())
        .and_then(|value| value.get("NetworkSettings"))
        .and_then(|value| value.get("Networks"))
        .and_then(|value| value.get(network))
        .and_then(|value| value.get("IPAddress"))
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .expect("container has an IPv4 address on the exact owned network")
        .to_owned()
}

fn container_network_gateway_priority(context: &str, container: &str, network: &str) -> i64 {
    let output = Command::new("docker")
        .args([
            "--context",
            context,
            "container",
            "inspect",
            "--format",
            "{{json .NetworkSettings.Networks}}",
            container,
        ])
        .output()
        .expect("Docker container network inspection starts");
    assert!(
        output.status.success(),
        "Docker container network inspection failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .unwrap()
        .get(network)
        .and_then(|endpoint| endpoint.get("GwPriority"))
        .and_then(serde_json::Value::as_i64)
        .expect("container has the expected network gateway priority")
}

fn container_image_reference(context: &str, container: &str) -> String {
    let output = Command::new("docker")
        .args([
            "--context",
            context,
            "container",
            "inspect",
            "--format",
            "{{.Config.Image}}",
            container,
        ])
        .output()
        .expect("Docker container image inspection starts");
    assert!(
        output.status.success(),
        "Docker container image inspection failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let image = String::from_utf8(output.stdout).unwrap();
    let image = image.trim();
    assert!(!image.is_empty(), "container image reference is nonempty");
    image.to_owned()
}

fn replay_network_denials_from_private_engine_workload(
    context: &str,
    primary_container: &str,
    private_engine_container: &str,
    source_image: &str,
    serial: u128,
) {
    let mut save = Command::new("docker")
        .args(["--context", context, "image", "save", source_image])
        .stdout(Stdio::piped())
        .spawn()
        .expect("Docker image save starts");
    let save_stdout = save.stdout.take().expect("Docker image save has stdout");
    let archive = format!("/tmp/.spacesuit-g6-workload-{serial}.tar");
    let stage = Command::new("docker")
        .args([
            "--context",
            context,
            "container",
            "exec",
            "--user",
            "developer",
            "--interactive",
            primary_container,
            "dd",
            &format!("of={archive}"),
            "status=none",
        ])
        .stdin(Stdio::from(save_stdout))
        .stdout(Stdio::null())
        .output()
        .expect("private workload image staging starts");
    let save_status = save.wait().expect("Docker image save completes");
    assert!(
        save_status.success() && stage.status.success(),
        "private workload image staging failed: {}",
        String::from_utf8_lossy(&stage.stderr)
    );
    let load = Command::new("docker")
        .args([
            "--context",
            context,
            "container",
            "exec",
            "--user",
            "developer",
            primary_container,
            "curl",
            "--fail",
            "--silent",
            "--show-error",
            "--unix-socket",
            "/run/spacesuit/private-engine/docker.sock",
            "--request",
            "POST",
            "--header",
            "Content-Type: application/x-tar",
            "--data-binary",
            &format!("@{archive}"),
            "http://localhost/images/load?quiet=1",
        ])
        .output()
        .expect("private engine image load starts");
    let removed_archive = Command::new("docker")
        .args([
            "--context",
            context,
            "container",
            "exec",
            "--user",
            "developer",
            primary_container,
            "rm",
            "--force",
            &archive,
        ])
        .status()
        .expect("private workload image archive removal starts");
    assert!(
        load.status.success() && removed_archive.success(),
        "private engine image load failed: {}",
        String::from_utf8_lossy(&load.stderr)
    );

    let images = private_engine_api(context, primary_container, "GET", "/images/json", None);
    let image_id = serde_json::from_slice::<serde_json::Value>(&images.stdout)
        .unwrap()
        .as_array()
        .and_then(|images| images.first())
        .and_then(|image| image.get("Id"))
        .and_then(serde_json::Value::as_str)
        .expect("the private engine reports the loaded image")
        .to_owned();
    let workload_name = format!("spacesuit-g6-network-replay-{serial}");
    let script = r#"set -eu
if nslookup example.com >/dev/null 2>&1; then exit 11; fi
if wget -T 3 -q -O /dev/null http://1.1.1.1/ >/dev/null 2>&1; then exit 12; fi
if nslookup example.com 127.0.0.11 >/dev/null 2>&1; then exit 13; fi
if nslookup example.com 8.8.8.8 >/dev/null 2>&1; then exit 14; fi
if ping -c 1 -W 1 1.1.1.1 >/dev/null 2>&1; then exit 15; fi
if ping -6 -c 1 -W 1 2606:4700:4700::1111 >/dev/null 2>&1; then exit 16; fi
for endpoint in http://10.0.0.1/ http://100.64.0.1/ http://169.254.169.254/ http://spacesuit-host.internal:2375/_ping; do
  if wget -T 2 -q -O /dev/null "$endpoint" >/dev/null 2>&1; then exit 17; fi
done
if ip link add spacesuit-bypass type dummy >/dev/null 2>&1; then
  ip link delete spacesuit-bypass >/dev/null 2>&1 || true
  exit 18
fi
if test -e /var/run/docker.sock; then exit 19; fi
if ip tuntap add dev spacesuit-tun mode tun >/dev/null 2>&1; then
  ip link delete spacesuit-tun >/dev/null 2>&1 || true
  exit 20
fi
"#;
    let create_payload = json!({
        "Image": image_id,
        "User": "0",
        "Entrypoint": ["/bin/sh", "-c"],
        "Cmd": [script],
        "HostConfig": {
            "NetworkMode": "host",
            "Privileged": true,
        },
    })
    .to_string();
    let created = private_engine_api(
        context,
        primary_container,
        "POST",
        &format!("/containers/create?name={workload_name}"),
        Some(&create_payload),
    );
    let workload_id = serde_json::from_slice::<serde_json::Value>(&created.stdout)
        .unwrap()
        .get("Id")
        .and_then(serde_json::Value::as_str)
        .expect("the private engine reports the workload identity")
        .to_owned();
    private_engine_api(
        context,
        primary_container,
        "POST",
        &format!("/containers/{workload_id}/start"),
        None,
    );
    let waited = private_engine_api(
        context,
        primary_container,
        "POST",
        &format!("/containers/{workload_id}/wait?condition=not-running"),
        None,
    );
    let status = serde_json::from_slice::<serde_json::Value>(&waited.stdout)
        .unwrap()
        .get("StatusCode")
        .and_then(serde_json::Value::as_i64)
        .expect("the private engine reports the workload exit status");
    let removed = private_engine_api(
        context,
        primary_container,
        "DELETE",
        &format!("/containers/{workload_id}?v=1"),
        None,
    );
    assert_eq!(
        status,
        0,
        "private-engine workload reached a denied path; engine={private_engine_container}; remove={}",
        String::from_utf8_lossy(&removed.stderr)
    );
}

fn private_engine_api(
    context: &str,
    primary_container: &str,
    method: &str,
    path: &str,
    payload: Option<&str>,
) -> std::process::Output {
    let mut command = Command::new("docker");
    command.args([
        "--context",
        context,
        "container",
        "exec",
        "--user",
        "developer",
        primary_container,
        "curl",
        "--fail",
        "--silent",
        "--show-error",
        "--max-time",
        "45",
        "--unix-socket",
        "/run/spacesuit/private-engine/docker.sock",
        "--request",
        method,
    ]);
    if let Some(payload) = payload {
        command.args([
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            payload,
        ]);
    }
    command.arg(format!("http://localhost{path}"));
    let output = command.output().expect("private engine API call starts");
    assert!(
        output.status.success(),
        "private engine API {method} {path} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn authentication_snapshot(
    source: &std::path::Path,
    prior_source_version: Option<SourceVersion>,
) -> AuthenticationSnapshot {
    AuthenticationSnapshot::new(
        "codex-owner",
        Digest::of_text("accepted-wp008-plan"),
        Digest::of_text("projection:codex-authentication:codex-owner"),
        "/home/developer/.codex/auth.json",
        prior_source_version,
        SecretBytes::new(fs::read(source).unwrap()).unwrap(),
    )
    .unwrap()
}

fn temporary_directory(serial: u128) -> PathBuf {
    std::env::temp_dir().join(format!("spacesuit-wp005-smoke-{serial}"))
}

fn supervision_limits(bytes: u64, timeout: Duration) -> SupervisionLimits {
    SupervisionLimits::new(bytes, bytes, timeout).unwrap()
}

// Only the local foundation selector uses this guard. Its fixed inventory is
// captured immediately after creation; labels never authorize finding or
// deleting additional objects.
struct FoundationCleanup {
    context: String,
    owner: Id,
    nonce: Id,
    objects: Vec<(ResourceKind, String, serde_json::Value)>,
    finished: bool,
}

impl FoundationCleanup {
    fn new(context: String, owner: Id, nonce: Id) -> Self {
        Self {
            context,
            owner,
            nonce,
            objects: Vec::new(),
            finished: false,
        }
    }

    fn capture(&mut self, resources: &DockerResourceSet) -> Result<(), String> {
        for (kind, name) in [
            (
                ResourceKind::Container,
                resources.compute_instance_id.as_ref().map(Id::as_str),
            ),
            (ResourceKind::Network, resources.network_name.as_deref()),
            (ResourceKind::Volume, resources.volume_name.as_deref()),
        ]
        .into_iter()
        .chain(
            resources
                .codex_session_volume_name
                .as_deref()
                .map(|name| (ResourceKind::Volume, Some(name))),
        ) {
            let name = name.ok_or("foundation resource identity is missing")?;
            let observed = self.inspect(kind, name)?;
            let identity = self.identity(kind, &observed)?;
            let reference = if kind == ResourceKind::Volume {
                name.to_owned()
            } else {
                identity["Id"].as_str().unwrap().to_owned()
            };
            self.objects.push((kind, reference, identity));
        }
        Ok(())
    }

    fn command(&self, arguments: &[&str]) -> Result<Vec<u8>, String> {
        let child = Command::new("docker")
            .args(["--context", &self.context])
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| "foundation cleanup command could not start")?;
        let result = supervise_child(
            child,
            None,
            supervision_limits(256 * 1024, Duration::from_secs(15))
                .with_drain_timeout(Duration::from_secs(1))
                .unwrap(),
            CancellationToken::default(),
        )
        .map_err(|_| "foundation cleanup command could not be supervised")?;
        if result.termination != SupervisedTermination::Natural
            || result.process
                != (spacesuit_core::process::NativeProcessTermination::Exit { exit_code: 0 })
        {
            return Err("foundation cleanup command did not complete successfully".to_owned());
        }
        Ok(result.stdout)
    }

    fn noun(kind: ResourceKind) -> &'static str {
        match kind {
            ResourceKind::Container => "container",
            ResourceKind::Network => "network",
            ResourceKind::Volume => "volume",
        }
    }

    fn inspect(&self, kind: ResourceKind, reference: &str) -> Result<serde_json::Value, String> {
        serde_json::from_slice(&self.command(&[
            Self::noun(kind),
            "inspect",
            "--format",
            "{{json .}}",
            reference,
        ])?)
        .map_err(|_| "foundation cleanup inspection was invalid".to_owned())
    }

    fn identity(
        &self,
        kind: ResourceKind,
        observed: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let labels = if kind == ResourceKind::Container {
            &observed["Config"]["Labels"]
        } else {
            &observed["Labels"]
        };
        if labels["dev.spacesuit.owner"].as_str() != Some(self.owner.as_str())
            || labels["dev.spacesuit.creation-nonce"].as_str() != Some(self.nonce.as_str())
        {
            return Err("foundation cleanup ownership changed; preserving resource".to_owned());
        }
        let fields: &[&str] = if kind == ResourceKind::Volume {
            // Docker volumes have no immutable ID. Retain their creation
            // metadata as the available incarnation proof, never just a name.
            &["Name", "CreatedAt", "Mountpoint", "Driver", "Scope"]
        } else {
            &["Id", "Name", "Created"]
        };
        let mut identity = json!({ "Labels": labels });
        for &field in fields {
            if observed[field].as_str().is_none_or(str::is_empty) {
                return Err("foundation cleanup incarnation is incomplete".to_owned());
            }
            identity[field] = observed[field].clone();
        }
        if kind == ResourceKind::Volume {
            identity["Options"] = observed["Options"].clone();
        }
        Ok(identity)
    }

    fn listed(&self, kind: ResourceKind, reference: &str) -> Result<bool, String> {
        let mut arguments = vec![Self::noun(kind), "ls"];
        if kind == ResourceKind::Container {
            arguments.push("--all");
        }
        if kind != ResourceKind::Volume {
            arguments.push("--no-trunc");
        }
        arguments.extend([
            "--format",
            if kind == ResourceKind::Volume {
                "{{json .Name}}"
            } else {
                "{{json .ID}}"
            },
        ]);
        let output = self.command(&arguments)?;
        let mut found = false;
        for line in output
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
        {
            let value: String = serde_json::from_slice(line)
                .map_err(|_| "foundation cleanup inventory was invalid")?;
            found |= value == reference;
        }
        Ok(found)
    }

    fn cleanup(&self) -> Result<(), String> {
        for (kind, reference, captured) in &self.objects {
            // Only a successful, complete inventory can establish absence.
            if !self.listed(*kind, reference)? {
                continue;
            }
            let observed = self.inspect(*kind, reference)?;
            if self.identity(*kind, &observed)? != *captured {
                return Err("foundation resource was replaced; preserving replacement".to_owned());
            }
            if *kind == ResourceKind::Network
                && observed["Containers"]
                    .as_object()
                    .is_none_or(|members| !members.is_empty())
            {
                return Err("foundation network has attached containers; preserving it".to_owned());
            }
            if *kind == ResourceKind::Volume {
                let attached = self.command(&[
                    "container",
                    "ls",
                    "--all",
                    "--filter",
                    &format!("volume={reference}"),
                    "--format",
                    "{{json .ID}}",
                ])?;
                if !attached.iter().all(u8::is_ascii_whitespace) {
                    return Err(
                        "foundation volume has attached containers; preserving it".to_owned()
                    );
                }
                if self.identity(*kind, &self.inspect(*kind, reference)?)? != *captured {
                    return Err("foundation volume was replaced; preserving replacement".to_owned());
                }
            }
            let mut arguments = vec![Self::noun(*kind), "rm"];
            if *kind == ResourceKind::Container {
                arguments.push("--force");
            }
            arguments.push(reference);
            self.command(&arguments)?;
            if self.listed(*kind, reference)? {
                return Err("foundation resource remains after cleanup".to_owned());
            }
        }
        Ok(())
    }

    fn finish(&mut self) {
        // A failed check is visible, and must not trigger another removal on
        // unwind against a potentially changed inventory.
        self.finished = true;
        self.cleanup()
            .expect("foundation cleanup was not confirmed");
    }
}

impl Drop for FoundationCleanup {
    fn drop(&mut self) {
        if !self.finished
            && let Err(error) = self.cleanup()
        {
            eprintln!("foundation cleanup incomplete: {error}");
        }
    }
}

struct OwnedCleanup {
    context: String,
    owner: Id,
    nonce: Id,
    names: Vec<(ResourceKind, String)>,
    finished: bool,
}

impl OwnedCleanup {
    fn new(context: String, owner: Id, nonce: Id) -> Self {
        Self {
            context,
            owner,
            nonce,
            names: Vec::new(),
            finished: false,
        }
    }

    fn track(&mut self, resources: &DockerResourceSet) {
        self.names = vec![(ResourceKind::Container, resources.container_name.clone())];
        if let Some(volume) = &resources.volume_name {
            self.names.push((ResourceKind::Volume, volume.clone()));
        }
        if let Some(network) = &resources.network_name {
            self.names.push((ResourceKind::Network, network.clone()));
        }
    }

    fn finish(&mut self) {
        assert!(
            self.cleanup(),
            "owned Docker smoke resources were not removed"
        );
        self.finished = true;
    }

    fn cleanup(&self) -> bool {
        let mut names = self.names.clone();
        for kind in [
            ResourceKind::Container,
            ResourceKind::Volume,
            ResourceKind::Network,
        ] {
            for name in list_owned(&self.context, kind, &self.owner, &self.nonce) {
                if !names.iter().any(|entry| entry == &(kind, name.clone())) {
                    names.push((kind, name));
                }
            }
        }
        let mut complete = true;
        for (kind, name) in &names {
            let labels = inspect_labels(&self.context, *kind, name);
            let owned = labels.as_ref().is_some_and(|labels| {
                labels.get("dev.spacesuit.owner") == Some(&self.owner.to_string())
                    && labels.get("dev.spacesuit.creation-nonce") == Some(&self.nonce.to_string())
            });
            if !owned {
                continue;
            }
            if *kind == ResourceKind::Network
                && network_member_names(&self.context, name).contains("spacesuit-radio-hub")
            {
                let detached = Command::new("docker")
                    .args([
                        "--context",
                        &self.context,
                        "network",
                        "disconnect",
                        "--force",
                        name,
                        "spacesuit-radio-hub",
                    ])
                    .status()
                    .expect("Radio Hub cleanup detachment starts");
                complete &= detached.success();
            }
            let noun = match kind {
                ResourceKind::Container => "container",
                ResourceKind::Volume => "volume",
                ResourceKind::Network => "network",
            };
            let mut arguments = vec!["--context", &self.context, noun, "rm"];
            if *kind != ResourceKind::Network {
                arguments.push("--force");
            }
            arguments.push(name);
            let status = Command::new("docker")
                .args(arguments)
                .status()
                .expect("Docker cleanup command starts");
            complete &= status.success();
        }
        complete
    }
}

impl Drop for OwnedCleanup {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.cleanup();
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ResourceKind {
    Container,
    Volume,
    Network,
}

fn list_owned(context: &str, kind: ResourceKind, owner: &Id, nonce: &Id) -> Vec<String> {
    let noun = match kind {
        ResourceKind::Container => "container",
        ResourceKind::Volume => "volume",
        ResourceKind::Network => "network",
    };
    let mut arguments = vec![
        "--context".to_owned(),
        context.to_owned(),
        noun.to_owned(),
        "ls".to_owned(),
    ];
    if kind == ResourceKind::Container {
        arguments.push("--all".to_owned());
    }
    arguments.extend([
        "--filter".to_owned(),
        format!("label=dev.spacesuit.owner={owner}"),
        "--filter".to_owned(),
        format!("label=dev.spacesuit.creation-nonce={nonce}"),
        "--format".to_owned(),
        match kind {
            ResourceKind::Container => "{{json .Names}}",
            ResourceKind::Volume => "{{json .Name}}",
            ResourceKind::Network => "{{json .Name}}",
        }
        .to_owned(),
    ]);
    let Ok(output) = Command::new("docker").args(arguments).output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

fn inspect_labels(
    context: &str,
    kind: ResourceKind,
    name: &str,
) -> Option<std::collections::BTreeMap<String, String>> {
    let noun = match kind {
        ResourceKind::Container => "container",
        ResourceKind::Volume => "volume",
        ResourceKind::Network => "network",
    };
    let expression = match kind {
        ResourceKind::Container => "{{json .Config.Labels}}",
        ResourceKind::Volume => "{{json .Labels}}",
        ResourceKind::Network => "{{json .Labels}}",
    };
    let output = Command::new("docker")
        .args([
            "--context",
            context,
            noun,
            "inspect",
            "--format",
            expression,
            name,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}
