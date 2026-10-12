//! FR-WORKSPACE-001-ACQUIRE, FR-WORKSPACE-002-REFS and FR-WORKSPACE-003-DURABILITY:
//! real SSH Git acquisition, pinned recovery after source advancement, and
//! retained work with no remote in an owned environment.
use super::*;
use crate::{KubernetesResourceSet, KubernetesRuntimeProvider, ResourceKind, ResourceScope};
use spacesuit_core::{
    backend::{
        ContainerImage, DevContainerAttachIdentity, RuntimeEffect, RuntimeProvider,
        RuntimeResources, RuntimeWorkspaceRequest,
    },
    configuration::{ConfigurationDocument, ResolvedPlan},
    host_control::HostControlError,
    projections::{compile_projection_manifest, prepare_projection_set},
    workspace::{RefSource, ResolvedWorkspaceCreation},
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
        ] {
            let _ = fs::remove_file(self.0.join(name));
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

#[test]
#[ignore = "requires explicit local k3d and installed engine and environment image pins"]
fn ssh_workspace_recovers_and_keeps_work_after_source_change() {
    let (client, facts, mut deployment, cleanup) = installed_engine_fixture("workspace-check");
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
    cleanup.finish_with_storage(&deployment);
    result.expect("real remote workspace acquisition did not pass");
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
    let stopped = provider.stop_environment(&effect, &ready)?;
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
    provider.stop_environment(&effect, &retained)?;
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
