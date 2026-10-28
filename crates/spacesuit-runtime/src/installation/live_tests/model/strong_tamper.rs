//! TC-INT-BACKEND-KUBERNETES-001 / K23: reject a modified staged package before opening.
use super::*;
use spacesuit_core::configuration::Digest;
use spacesuit_provider_kubernetes::{ResourceKind, ResourceScope};

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

#[test]
#[ignore = "requires idle local k3d, imported pins with activation diagnostics and selected Codex auth; no model turn"]
fn registered_strong_corrupted_package_is_refused_before_opening() {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-strong-tamper").unwrap();
    let project = Id::new("wp026-strong-tamper-selection").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), false);
        fixture
            .store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        register_model_project(&fixture, &project, "default-deny", None);
        let cli = setting("SPACESUIT_K8S_TEST_CLI");
        let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
        let id = project.as_str();
        let ns = fixture.deployment.workload_namespace.name.as_str();
        let launch = ["launch", "--registered-project", id, "--format", "json"];
        command(&cli, &launch, true);
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(id, &Default::default()).unwrap(),
        )
        .unwrap();
        let admin =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let before = update::connection(&admin, &project, &environment);
        let owned = |kind, scope| {
            before
                .resources
                .handles()
                .iter()
                .find(|h| h.kind == kind && h.scope == scope)
                .unwrap()
        };
        let primary = owned(ResourceKind::Pod, ResourceScope::Compute);
        let disk = owned(
            ResourceKind::PersistentVolumeClaim,
            ResourceScope::Environment,
        );
        let workload = owned(ResourceKind::StatefulSet, ResourceScope::Compute);
        let pod = kubectl(&["get", "pod", primary.name.as_str(), "-n", ns]);
        assert_eq!(pod["metadata"]["uid"], primary.uid.as_str());
        let mount = pod["spec"]["containers"][0]["volumeMounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["mountPath"] == "/opt/spacesuit")
            .unwrap();
        let volume = pod["spec"]["volumes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == mount["name"])
            .unwrap();
        assert_eq!(
            volume["persistentVolumeClaim"]["claimName"],
            disk.name.as_str()
        );
        let claim = kubectl(&["get", "pvc", disk.name.as_str(), "-n", ns]);
        assert_eq!(claim["metadata"]["uid"], disk.uid.as_str());
        let pv = kubectl(&["get", "pv", text(&claim["spec"]["volumeName"])]);
        assert_eq!(pv["spec"]["claimRef"]["uid"], claim["metadata"]["uid"]);
        assert_eq!(pv["spec"]["claimRef"]["name"], disk.name.as_str());
        assert_eq!(pv["spec"]["claimRef"]["namespace"], ns);
        let path = text(&pv["spec"]["hostPath"]["path"]);
        assert!(path.starts_with(&format!(
            "/var/lib/spacesuit-shared/{}/",
            &Digest::of_text(fixture.runtime.runtime_id.as_str()).as_str()[7..39]
        )));
        let subpath = text(&mount["subPath"]);
        assert!(!path.split('/').any(|p| matches!(p, "." | "..")));
        assert!(!subpath.split('/').any(|p| matches!(p, "" | "." | "..")));
        let root = format!("{path}/{subpath}");
        let node = text(&pod["spec"]["nodeName"]);
        assert!(node.starts_with(&format!(
            "k3d-{}-",
            std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
        )));
        // Exact owned storage is read with node tools, never closed environment code.
        let witness = || {
            command(
                "docker",
                &[
                    "--context",
                    &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                    "exec",
                    node,
                    "/bin/sh",
                    "-c",
                    "set -eu; checksum() { sum=$(sha256sum \"$1\"); printf '%s\\n' \"${sum%% *}\"; }; readlink \"$1/codex-package\"; for file in .spacesuit-runtime.json codex-package.json bin/codex; do checksum \"$1/codex-package/$file\"; done; if test -f \"$1/.codex-staged.tar.gz\"; then checksum \"$1/.codex-staged.tar.gz\"; else printf 'absent\\n'; fi",
                    "package-witness",
                    &root,
                ],
                true,
            )
        };
        let original = String::from_utf8(witness()).unwrap();
        assert_eq!(original.lines().nth(4), Some("absent"));
        let retained_claims = claims(&fixture.deployment);
        let digest = setting("SPACESUIT_K8S_CODEX_PACKAGE_DIGEST");
        let digest = Digest::try_from(digest).unwrap();
        command(&cli, &["codex", "--registered-project", id, "update"], true);
        let started = std::time::Instant::now();
        let mut previous_phase = None;
        loop {
            let ControllerAdminResponse::CodexUpdateStatus { status } = admin
                .controller_admin(&ControllerAdminRequest::CodexUpdateStatus {
                    project_id: project.clone(),
                    environment_id: environment.clone(),
                })
                .unwrap()
            else {
                panic!("update status unavailable");
            };
            if previous_phase != Some(status.phase) {
                eprintln!(
                    "strong tamper: preparation phase={:?} elapsed_ms={}",
                    status.phase,
                    started.elapsed().as_millis()
                );
                previous_phase = Some(status.phase);
            }
            assert_ne!(
                status.phase,
                crate::CodexUpdatePhase::Failed,
                "package preparation failed: {:?}",
                status.reason
            );
            if status.phase == crate::CodexUpdatePhase::Deferred {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(600),
                "package preparation did not finish: {:?}",
                status.phase
            );
            std::thread::sleep(Duration::from_secs(2));
        }
        // The observed mount supplies the path; basename is supervisor package::ARCHIVE.
        // Controller preparation can precede delivery into this environment.
        let archive = format!("{}/.codex-staged.tar.gz", text(&mount["mountPath"]));
        exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; for attempt in $(seq 1 180); do if test -f \"$1\"; then test \"$(sha256sum \"$1\" | cut -d' ' -f1)\" = \"$2\"; exit 0; fi; sleep 1; done; exit 1",
                "verified-staging",
                &archive,
                &digest.as_str()[7..],
            ],
            true,
        );
        let ControllerAdminResponse::CodexUpdateStatus { status } = admin
            .controller_admin(&ControllerAdminRequest::CodexUpdateStatus {
                project_id: project.clone(),
                environment_id: environment,
            })
            .unwrap()
        else {
            panic!("update status unavailable")
        };
        assert_eq!(status.phase, crate::CodexUpdatePhase::Deferred);
        assert_eq!(
            status.current_release.as_deref(),
            Some(before.runtime.release.as_str())
        );
        exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; test \"$(id -u)\" = 1000; printf modified >> \"$1\"; sync",
                "tamper-owned-archive",
                &archive,
            ],
            true,
        );
        let corrupted = witness();
        let corrupted = String::from_utf8(corrupted).unwrap();
        assert!(original.lines().count() == 5 && corrupted.lines().count() == 5);
        assert!(
            original.lines().take(4).eq(corrupted.lines().take(4)),
            "active package changed"
        );
        assert_ne!(corrupted.lines().nth(4).unwrap(), &digest.as_str()[7..]);
        command(
            &cli,
            &["stop", "--project", id, "--session", "default"],
            true,
        );
        command(&cli, &launch, false);
        let next = kubectl(&["get", "pod", primary.name.as_str(), "-n", ns]);
        assert_ne!(next["metadata"]["uid"], pod["metadata"]["uid"]);
        assert!(
            next["metadata"]["ownerReferences"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["kind"] == "StatefulSet"
                    && o["uid"] == workload.uid.as_str()
                    && o["controller"] == true)
        );
        assert_eq!(next["spec"]["volumes"], pod["spec"]["volumes"]);
        let selected = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.workload_namespace,
                &primary.name,
                &ObjectName::new("environment").unwrap(),
            )
            .unwrap();
        assert_eq!(selected.uid.as_str(), text(&next["metadata"]["uid"]));
        assert_eq!(selected.restart_count, 0);
        let observed = fixture
            .client
            .exec_captured(
                &fixture.deployment,
                &selected,
                &[
                    "/spacesuit/admission-supervisor".into(),
                    "inspect-primary".into(),
                ],
                zeroize::Zeroizing::default(),
                16 * 1024,
                Duration::from_secs(8),
                CancellationToken::default(),
            )
            .unwrap();
        assert!(observed.exit_code == Some(0) && observed.stderr.is_empty());
        let observed: Value = serde_json::from_slice(&observed.stdout).unwrap();
        assert_eq!(observed["state"], "closed");
        assert_eq!(observed["complete"], true);
        assert_eq!(observed["appServerProcesses"], json!([]));
        let logs = command(
            "kubectl",
            &[
                "--context",
                &context,
                "-n",
                ns,
                "logs",
                primary.name.as_str(),
                "--container",
                "environment",
                "--limit-bytes",
                "4096",
            ],
            true,
        );
        assert!(logs.split(|b| *b == b'\n').any(
            |line| line == b"Spacesuit admission supervisor: staged package activation refused"
        ));
        assert!(
            witness() == corrupted.as_bytes(),
            "active package or corrupted archive changed"
        );
        assert_eq!(claims(&fixture.deployment), retained_claims);
        fixture
            .client
            .check_pod(&fixture.deployment, &selected)
            .unwrap();
        eprintln!(
            "strong tamper: package activation refused; closed boot, prior active package and exact claims preserved"
        );
    }));
    if load(&store, &name).unwrap().is_some() {
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    }
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    result.expect("strong tamper fixture failed; owned runtime removed");
}
