//! FR-WORKSPACE-001-ACQUIRE, FR-WORKSPACE-002-REFS and FR-WORKSPACE-003-DURABILITY:
//! real SSH Git acquisition, pinned recovery after source advancement, and
//! retained work with no remote in an owned environment.
use super::*;
use crate::{
    KubernetesResourceSet, KubernetesRuntimeProvider, KubernetesWorkspaceExporter, ResourceKind,
    ResourceScope,
};
use spacesuit_core::{
    backend::{
        ContainerImage, DevContainerAttachIdentity, RuntimeEffect, RuntimeProvider,
        RuntimeResources, RuntimeWorkspaceRequest, removal_preview,
    },
    configuration::{ConfigurationDocument, ResolvedPlan},
    host_control::{HostControlError, Journal},
    operations::{DestructiveOperation, DurabilityScope, ExportPreview, OperationScope},
    projections::{compile_projection_manifest, prepare_projection_set},
    workspace::{ExportDestinationKind, RefSource, ResolvedWorkspaceCreation},
};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use zeroize::Zeroizing;

struct Keys(PathBuf);
impl Keys {
    fn create() -> Self {
        let path = std::env::temp_dir().join(format!(
            "spacesuit-git-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        let keys = Self(path);
        for name in ["identity", "host"] {
            assert!(
                Command::new("ssh-keygen")
                    .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                    .arg(keys.0.join(name))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let host = fs::read_to_string(keys.0.join("host.pub")).unwrap();
        fs::write(
            keys.0.join("known_hosts"),
            format!("[localhost]:2223 {host}"),
        )
        .unwrap();
        keys
    }
}
impl Drop for Keys {
    fn drop(&mut self) {
        for name in [
            "identity",
            "identity.pub",
            "host",
            "host.pub",
            "known_hosts",
            "workspace.tar",
            "workspace-stopped.tar",
            "export.jsonl",
        ] {
            let _ = fs::remove_file(self.0.join(name));
        }
        for name in ["workspace.tar", "workspace-stopped.tar"] {
            let _ = fs::remove_file(
                self.0
                    .join(format!("{name}.spacesuit-partial-{}", std::process::id())),
            );
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn selected(
    client: &KubernetesClient,
    deployment: &Deployment,
    resources: &KubernetesResourceSet,
) -> Result<PodSelection, crate::KubernetesError> {
    let handle = resources
        .handles()
        .iter()
        .find(|handle| handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute)
        .unwrap();
    client
        .inspect_resource(deployment, handle)?
        .expect("owned Git test Pod");
    let selected = client.select_pod(
        deployment,
        &deployment.workload_namespace,
        &handle.name,
        &ObjectName::new("environment")?,
    )?;
    assert_eq!(selected.uid, handle.uid);
    Ok(selected)
}

pub(super) fn execute(
    client: &KubernetesClient,
    deployment: &Deployment,
    resources: &KubernetesResourceSet,
    argv: &[&str],
    input: Zeroizing<Vec<u8>>,
) -> Result<Vec<u8>, crate::KubernetesError> {
    let result = client.exec_captured(
        deployment,
        &selected(client, deployment, resources)?,
        &argv.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>(),
        input,
        4096,
        Duration::from_secs(30),
        CancellationToken::default(),
    )?;
    if result.exit_code != Some(0) {
        return Err(crate::KubernetesError::new(
            crate::KubernetesReason::StateIncompatible,
            "environment fixture command failed",
        ));
    }
    Ok(result.stdout)
}

fn check_running_export(
    client: &KubernetesClient,
    deployment: &Deployment,
    resources: &KubernetesResourceSet,
    plan: &ResolvedPlan,
    directory: &Path,
    head: &[u8],
) -> Result<(), crate::KubernetesError> {
    // FR-BACKEND-KUBERNETES-006-OPERATIONS: use the real transport and shared receipt.
    let original_pod = selected(client, deployment, resources)?;
    let destination = directory.join("workspace.tar");
    let mut exporter = KubernetesWorkspaceExporter::new(
        KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?,
        resources.clone(),
        &destination,
    )
    .unwrap();
    let observations = exporter.observations().unwrap();
    let preview = ExportPreview::create(
        OperationScope::Environment {
            project_id: resources.project_id().clone(),
            environment_id: resources.environment_id().clone(),
        },
        plan.fingerprint().clone(),
        Id::new("workspace-export-check").unwrap(),
        &observations,
    )
    .unwrap();
    let mut journal = Journal::open(directory.join("export.jsonl")).unwrap();
    let receipt = preview
        .execution(&observations, &mut journal)
        .apply(&mut exporter)
        .unwrap();
    let mut archive = Vec::new();
    fs::File::open(&destination)
        .unwrap()
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut archive)
        .unwrap();
    assert!(
        archive.len() <= 4 * 1024 * 1024,
        "fixture archive exceeded its bound"
    );
    let digest = Digest::of_bytes(&archive);
    assert_eq!(receipt.export.content_digest, digest);
    assert_eq!(receipt.preview_digest, preview.preview_digest);
    assert_eq!(receipt.ownership, preview.workspace_ownership);
    assert_eq!(
        receipt.export.workspace_id,
        preview.workspace_ownership.resource_id.as_str()
    );
    assert_eq!(
        receipt.export.destination_kind,
        ExportDestinationKind::Archive
    );
    assert_eq!(receipt.export.head_ref, "main");
    assert!(!receipt.export.unborn);
    assert_eq!(
        receipt.export.head_commit.as_deref(),
        Some(std::str::from_utf8(head.trim_ascii()).unwrap())
    );
    for (path, expected) in [
        ("./tracked", "first synthetic commit\nowned change\ndirty\n"),
        ("./untracked", "untracked\n"),
    ] {
        assert_eq!(
            execute(
                client,
                deployment,
                resources,
                &["/usr/bin/tar", "-xOf", "-", path],
                Zeroizing::new(archive.clone()),
            )?,
            expected.as_bytes()
        );
    }
    assert!(
        KubernetesWorkspaceExporter::new(
            KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?,
            resources.clone(),
            &destination,
        )
        .is_err()
    );
    assert_eq!(Digest::of_bytes(&fs::read(&destination).unwrap()), digest);
    client.check_pod(deployment, &original_pod)?;
    Ok(())
}

#[test]
#[ignore = "requires explicit local k3d and installed engine and environment image pins"]
fn ssh_workspace_recovers_and_keeps_work_after_source_change() {
    let (client, facts, mut deployment, mut cleanup) = installed_engine_fixture("workspace-check");
    // A failed check must retain the installation needed for exact node cleanup.
    let namespaces = std::mem::take(&mut cleanup.namespaces);
    let image = ImagePin::new(std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap()).unwrap();
    let result = (|| {
        client.prepare_storage(&deployment)?;
        deployment.default_runtime.qualification_digest = client.qualify_installation(
            &deployment,
            &facts,
            &image,
            &Id::new("qualify-workspace-installation").unwrap(),
        )?;
        let discovery = client.discover_runtime(&deployment)?;
        let sources = crate::PreparedSourceBindings {
            schema_version: crate::PreparedSourceVersion::V1,
            runtime_id: deployment.runtime_id.clone(),
            workload_namespace_uid: deployment.workload_namespace.uid.clone(),
            bindings: Vec::new(),
        };
        let binding = discovery.plan_binding(&deployment, &sources)?;
        check(&client, &deployment, &image, &|configuration| {
            compile_environment_plan(configuration, &discovery, &binding)
        })
    })();
    result.expect("remote workspace check or cleanup failed; installation retained");
    cleanup.namespaces = namespaces;
    cleanup.finish_with_storage(&deployment);
}

fn check(
    client: &KubernetesClient,
    deployment: &Deployment,
    image: &ImagePin,
    compile: &impl Fn(&ConfigurationDocument) -> ResolvedPlan,
) -> Result<(), crate::KubernetesError> {
    let keys = Keys::create();
    let mut document = json!({
        "schema_version":"1", "project":{"name":"provider-git-check"}, "runtime":"qualification",
        "workspace":{"mode":"remote","repository":{"url":"ssh://developer@localhost:2223/tmp/spacesuit-git-fixture/repository.git"}},
        "authentication":{"hosts":{"localhost":{"private_key_file":keys.0.join("identity"),"known_hosts_file":keys.0.join("known_hosts")}}},
        "container":{"engine":{"host":"deny","private":{"enabled":false}}},"network":{"mode":"default-allow"}
    });
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&document).unwrap())
            .unwrap()
            .with_kubernetes_backend(&deployment.backend_configuration()?)
            .unwrap();
    let plan = compile(&configuration);
    let projections = prepare_projection_set(
        compile_projection_manifest(&configuration, &plan).unwrap(),
        &keys.0,
    )
    .unwrap();
    assert_eq!(
        projections
            .files
            .iter()
            .filter(|file| file.projection_id().as_str() == "workspace-localhost")
            .map(|file| file.target_path())
            .collect::<Vec<_>>(),
        [
            "/home/developer/.ssh/identity",
            "/home/developer/.ssh/known_hosts"
        ],
    );
    let mut request = RuntimeWorkspaceRequest {
        image_root_layout: (!configuration.network_control_enabled()).then(|| fixture_image_layout(image.as_str())),
        codex_egress: None,
        workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan).unwrap(),
        configuration,
        environment_instance: Default::default(),
        image: ContainerImage::new(image.as_str()).unwrap(),
        dev_container_attach: DevContainerAttachIdentity::for_project_root(&keys.0).unwrap(),
        projections,
        prior: None,
        rebuild: false,
        cleanup: None,
    };
    let server_input = Zeroizing::new(
        serde_json::to_vec(&json!({
            "key":fs::read_to_string(keys.0.join("host")).unwrap(),
            "authorized":fs::read_to_string(keys.0.join("identity.pub")).unwrap(),
        }))
        .unwrap(),
    );
    let saved = Arc::new(Mutex::new(None::<KubernetesResourceSet>));
    let commits = Arc::new(Mutex::new(Vec::<String>::new()));
    let mut provider = KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?;
    let observed = saved.clone();
    let observed_commits = commits.clone();
    let control = client.clone();
    let installed = deployment.clone();
    let provisioned = AtomicBool::new(false);
    let interrupted = AtomicBool::new(false);
    provider.set_progress_recorder(Some(Arc::new(move |_, resources| {
        if !provisioned.swap(true, Ordering::Relaxed) {
            let output = execute(
                &control,
                &installed,
                resources,
                &["/bin/bash", "--noprofile", "--norc", "-c", SERVER_SETUP],
                server_input.clone(),
            )?;
            *observed_commits.lock().unwrap() = String::from_utf8(output)
                .unwrap()
                .split_whitespace()
                .map(str::to_owned)
                .collect();
        }
        // Serialize exactly the record the Controller would recover.
        *observed.lock().unwrap() =
            Some(serde_json::from_slice(&serde_json::to_vec(resources).unwrap()).unwrap());
        if resources.workspace_progress().is_some_and(|workspace| {
            workspace.phase == crate::resources::WorkspacePhase::Publishing
        }) && !interrupted.swap(true, Ordering::Relaxed)
        {
            return Err(HostControlError::partial_state());
        }
        Ok(())
    })));
    let effect = RuntimeEffect::new(
        &Id::new("remote-workspace-check").unwrap(),
        "realize",
        &plan,
    )
    .unwrap();
    let failure = |error: spacesuit_core::backend::ProviderFailure| crate::KubernetesError {
        reason: crate::KubernetesReason::StateIncompatible,
        detail: error
            .diagnostic
            .map_or("remote workspace acquisition failed", |diagnostic| {
                diagnostic.detail
            }),
        may_have_mutated: error.may_have_mutated,
    };
    let Err(interrupted) = provider.realize_environment(&effect, &request) else {
        panic!("publication interruption must be visible");
    };
    let pending = saved
        .lock()
        .unwrap()
        .clone()
        .expect("durable acquisition progress");
    assert_eq!(
        pending.workspace_progress().unwrap().phase,
        crate::resources::WorkspacePhase::Publishing,
        "{interrupted:?}",
    );
    let commits = commits.lock().unwrap().clone();
    assert_eq!(commits.len(), 2);
    let ResolvedWorkspaceCreation::Remote {
        resolved_ref,
        ref_source,
        ..
    } = pending.workspace_progress().unwrap().plan.creation()
    else {
        panic!("remote plan")
    };
    assert_eq!(*ref_source, RefSource::AdvertisedDefault);
    assert_eq!(resolved_ref.commit(), commits[0]);
    execute(
        client,
        deployment,
        &pending,
        &[
            "git",
            "--git-dir=/tmp/spacesuit-git-fixture/repository.git",
            "update-ref",
            "refs/heads/main",
            &commits[1],
        ],
        Zeroizing::default(),
    )?;
    request.prior = Some(pending);
    let ready = provider
        .realize_environment(&effect, &request)
        .map_err(failure)?
        .payload
        .unwrap();
    assert_eq!(
        execute(
            client,
            deployment,
            &ready,
            &["git", "-C", "/workspace", "rev-parse", "HEAD"],
            Zeroizing::default()
        )?
        .trim_ascii(),
        commits[0].as_bytes()
    );
    execute(
        client,
        deployment,
        &ready,
        &[
            "sh",
            "-c",
            "set -eu; cd /workspace; printf 'owned change\n' >> tracked; git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qam retained; printf 'dirty\n' >> tracked; printf 'untracked\n' > untracked",
        ],
        Zeroizing::default(),
    )?;
    let before = execute(
        client,
        deployment,
        &ready,
        &["git", "-C", "/workspace", "rev-parse", "HEAD"],
        Zeroizing::default(),
    )?;
    check_running_export(client, deployment, &ready, &plan, &keys.0, &before)?;
    let stopped = provider.stop_environment(&effect, &ready)?;
    let stopped_destination = keys.0.join("workspace-stopped.tar");
    let files_before = fs::read_dir(&keys.0).unwrap().count();
    assert!(matches!(
        KubernetesWorkspaceExporter::new(
            KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?,
            stopped.clone(),
            &stopped_destination,
        ),
        Err(error) if error == HostControlError::invalid(
            "Kubernetes workspace export requires a running environment"
        )
    ));
    assert!(!stopped_destination.exists());
    assert_eq!(fs::read_dir(&keys.0).unwrap().count(), files_before);
    let pods: Api<Pod> = Api::namespaced(
        client.api.clone(),
        deployment.workload_namespace.name.as_str(),
    );
    assert!(
        client
            .call(
                "check stopped export created no Pod",
                false,
                pods.list(&Default::default())
            )?
            .items
            .is_empty()
    );
    for claim in stopped
        .handles()
        .iter()
        .filter(|handle| handle.kind == ResourceKind::PersistentVolumeClaim)
    {
        assert!(client.inspect_resource(deployment, claim)?.is_some());
    }
    assert!(!stopped.running());
    eprintln!(
        "workspace export: archive bytes, receipt and destination preservation passed; stopped export preserved claims and created no Pod"
    );
    document["workspace"]["repository"]["url"] =
        json!("ssh://developer@localhost:2223/tmp/spacesuit-git-fixture/changed.git");
    request.configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&document).unwrap())
            .unwrap()
            .with_kubernetes_backend(&deployment.backend_configuration()?)
            .unwrap();
    let changed_plan = compile(&request.configuration);
    request.workspace =
        spacesuit_core::workspace::prepare_workspace(&request.configuration, &changed_plan)
            .unwrap();
    assert_ne!(
        request.workspace.workspace_id(),
        ready.workspace_id().as_str()
    );
    request.projections = prepare_projection_set(
        compile_projection_manifest(&request.configuration, &changed_plan).unwrap(),
        &keys.0,
    )
    .unwrap();
    request.prior = Some(stopped);
    let effect = RuntimeEffect::new(
        &Id::new("changed-source-retained-restart").unwrap(),
        "realize",
        &changed_plan,
    )
    .unwrap();
    let retained = provider
        .realize_environment(&effect, &request)
        .map_err(failure)?
        .payload
        .unwrap();
    assert_ne!(ready.compute_instance_id(), retained.compute_instance_id());
    assert_eq!(ready.workspace_id(), retained.workspace_id());
    assert_eq!(ready.workspace_progress(), retained.workspace_progress());
    assert!(ready.lineage_matches(&retained, None));
    // The replacement Pod has an empty /tmp and no synthetic SSH server.
    assert_eq!(
        execute(
            client,
            deployment,
            &retained,
            &["git", "-C", "/workspace", "rev-parse", "HEAD"],
            Zeroizing::default()
        )?,
        before
    );
    execute(
        client,
        deployment,
        &retained,
        &[
            "sh",
            "-c",
            "test ! -e /tmp/spacesuit-git-fixture && test -s /workspace/untracked && test -n \"$(git -C /workspace diff -- tracked)\" && test -z \"$(find /workspace -maxdepth 1 -name '.spacesuit-acquire-*' -print)\"",
        ],
        Zeroizing::default(),
    )?;
    let stopped = provider.stop_environment(&effect, &retained)?;
    let installation = client.installation_removal_targets(deployment)?;
    let nodes = client.node_removal_targets(deployment)?;
    let preview = removal_preview(
        DestructiveOperation::Remove,
        &stopped,
        changed_plan.fingerprint(),
        vec![
            DurabilityScope::Compute,
            DurabilityScope::Workspace,
            DurabilityScope::CodexSession,
            DurabilityScope::Engine,
        ],
    )
    .unwrap();
    let removal = Id::new("remove-workspace-check").unwrap();
    provider.remove_environment_resources(
        &RuntimeEffect::new(&removal, "remove", &changed_plan).unwrap(),
        &stopped,
        &preview,
        removal.clone(),
    )?;
    assert!(provider.remaining_resources(&stopped)?.is_empty());
    client.remove_installation_claims(deployment, &installation)?;
    client.remove_node_files(deployment, &nodes)?;
    client.stop_node_engine(deployment, &nodes.engine_uid)?;
    eprintln!(
        "environment check: SSH Git acquisition, pinned publish recovery, local commits and dirty restart after source change passed"
    );
    Ok(())
}

const SERVER_SETUP: &str = r#"
set -euo pipefail
root=/tmp/spacesuit-git-fixture
mkdir -m 0755 "$root"
input=$(cat)
printf '%s' "$input" | jq -j '.key' > "$root/host"
chmod 0400 "$root/host"
printf '%s' "$input" | jq -j '.authorized' > "$root/authorized_keys"
mkdir "$root/source"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
git_fixture() { git -c user.name=Fixture -c user.email=fixture@example.invalid -C "$root/source" "$@" 2>/dev/null; }
git_fixture init --initial-branch=main >/dev/null
printf 'first synthetic commit\n' > "$root/source/tracked"
git_fixture add .
git_fixture commit -m first >/dev/null
first=$(git_fixture rev-parse HEAD)
printf 'second synthetic commit\n' > "$root/source/tracked"
git_fixture commit -am second >/dev/null
second=$(git_fixture rev-parse HEAD)
git_fixture tag second
git_fixture clone --bare "$root/source" "$root/repository.git" >/dev/null
git_fixture --git-dir="$root/repository.git" update-ref refs/heads/main "$first"
printf 'Port 2223\nListenAddress 127.0.0.1\nHostKey %s/host\nPidFile %s/pid\nAuthorizedKeysFile %s/authorized_keys\nAllowUsers developer\nStrictModes no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nPermitRootLogin no\nUsePAM no\nLogLevel QUIET\n' "$root" "$root" "$root" > "$root/sshd_config"
/usr/sbin/sshd -f "$root/sshd_config" </dev/null >/dev/null 2>/dev/null
printf '%s %s\n' "$first" "$second"
"#;
