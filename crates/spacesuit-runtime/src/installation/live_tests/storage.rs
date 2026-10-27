//! K20: actual ENOSPC in each installed store, using the existing bounded disk.
//! K11's seed-failure evidence separately covers a boot whose required durable
//! initialization cannot complete. These cases exercise already running stores.
use super::*;
use capped_disk::CappedDisk;
use serde_json::{Value, json};
use spacesuit_core::{backend::RuntimeResources, runtime_control::FreshOutcome};
use spacesuit_provider_kubernetes::KubernetesResourceSet;
use spacesuit_radio::{HubAdminResponse, HubAdminResult};
use zeroize::Zeroizing;

type Administration = crate::KubernetesControllerAdministration;
type Connection = crate::LaunchedEnvironment<KubernetesResourceSet>;

fn connection(administration: &Administration, project: &Id) -> Connection {
    let environment = Id::new(
        spacesuit_core::environment::derive_environment_id(project.as_str(), &Default::default())
            .unwrap(),
    )
    .unwrap();
    match administration
        .controller_admin(&ControllerAdminRequest::EnvironmentConnection {
            project_id: project.clone(),
            environment_id: environment,
        })
        .unwrap()
    {
        ControllerAdminResponse::EnvironmentConnection { connection } => *connection,
        _ => panic!("storage fixture connection unavailable"),
    }
}

fn identity(connection: &Connection) -> Value {
    let physical = connection.resources.physical().unwrap();
    json!({"pod":physical.pod_uid,"container":physical.container_id,
        "restarts":physical.restart_count,"boot":connection.resources.compute_instance_id(),
        "generation":connection.environment_generation,"process":connection.process})
}

fn hub(fixture: &InstalledFixture, action: &str) -> HubAdminResponse {
    let response = fixture
        .client
        .exchange_hub_admin(
            &fixture.deployment,
            action,
            Zeroizing::default(),
            CancellationToken::default(),
        )
        .unwrap();
    assert!(response.stdout.len() <= 8192 && response.stderr.len() <= 8192);
    assert!(
        response.stderr.is_empty(),
        "Hub admin emitted an unexpected diagnostic"
    );
    let parsed: HubAdminResponse = serde_json::from_slice(&response.stdout).unwrap();
    assert_eq!(response.exit_code == Some(0), parsed.ok);
    assert_eq!(parsed.ok, parsed.result.is_some() && parsed.error.is_none());
    parsed
}

fn hub_enabled(fixture: &InstalledFixture) -> bool {
    match hub(fixture, "status").result.unwrap() {
        HubAdminResult::Status { status } => status.enabled,
        _ => panic!("Hub status response unavailable"),
    }
}

fn failed_exec_output(project: &Id, script: &str, expected: &[u8]) {
    let output = fixture_command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "exec",
            "--registered-project",
            project.as_str(),
            "--timeout-seconds",
            "240",
            "--maximum-buffered-bytes",
            "4194304",
            "--maximum-retained-bytes",
            "4194304",
            "--",
            "/bin/sh",
            "-c",
            script,
        ],
    )
    .run_supervised_secret(
        Zeroizing::default(),
        SupervisionLimits::new(1024 * 1024, 64 * 1024, Duration::from_secs(300)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(output.termination, SupervisedTermination::Natural);
    assert_ne!(
        output.process,
        NativeProcessTermination::Exit { exit_code: 0 }
    );
    // The CLI's final host-control diagnostic excludes private content. Do not
    // expose arbitrary command stderr when this bounded record is absent.
    let stderr = String::from_utf8_lossy(&output.stderr);
    let diagnostic = stderr
        .lines()
        .last()
        .filter(|line| line.starts_with("OPS_") && line.len() <= 512)
        .unwrap_or("bounded host-control diagnostic unavailable");
    assert_eq!(output.stdout, expected, "full-store failure: {diagnostic}");
}

fn environment_case(fixture: &InstalledFixture, project: &Id, cap: &mut CappedDisk) {
    let administration = Administration::for_runtime(&fixture.runtime).unwrap();
    model::exec(
        project,
        &[
            "/bin/sh",
            "-c",
            "set -eu; printf 'durable-before-full\n' > /workspace/wp026-storage-prior; sync -f /workspace/wp026-storage-prior; sync -f /workspace",
        ],
        true,
    );
    failed_exec_output(
        project,
        "printf 'nonzero-output\\n'; exit 73",
        b"nonzero-output\n",
    );
    let before = identity(&connection(&administration, project));
    let before_claims = claims(&fixture.deployment);
    cap.fill_running(fixture, "environment");
    failed_exec_output(
        project,
        r#"set -eu
if ! test "$(cat /workspace/wp026-storage-prior)" = durable-before-full; then printf 'prior-marker-mismatch\n'; exit 1; fi
if diagnostic=$( (umask 077; set -C; LC_ALL=C dd if=/dev/zero bs=4096 count=1 conv=fsync > /workspace/wp026-storage-next) 2>&1); then printf 'write-unexpectedly-succeeded\n'; exit 1; fi
case "$diagnostic" in *"No space left on device"*) ;; *) printf 'non-enospc-write-failure\n'; exit 1;; esac
printf 'ENOSPC\n'
exit 73"#,
        b"ENOSPC\n",
    );
    assert_eq!(identity(&connection(&administration, project)), before);
    assert_eq!(claims(&fixture.deployment), before_claims);
    cap.free_filler();
    model::exec(
        project,
        &[
            "/bin/sh",
            "-c",
            "set -eu; test \"$(cat /workspace/wp026-storage-prior)\" = durable-before-full; printf 'durable-after-full\n' > /workspace/wp026-storage-next; sync -f /workspace/wp026-storage-next; sync -f /workspace; test \"$(cat /workspace/wp026-storage-next)\" = durable-after-full",
        ],
        true,
    );
    assert_eq!(identity(&connection(&administration, project)), before);
    eprintln!(
        "K20 environment store: running write exposed ENOSPC without success; prior durable marker, boot, process and claims preserved; new fsynced work passed after exact filler removal"
    );
}

fn controller_case(fixture: &InstalledFixture, project: &Id, cap: &mut CappedDisk) {
    let administration = Administration::for_runtime(&fixture.runtime).unwrap();
    let prior = quota::receipt(
        &administration,
        &ControllerAdminRequest::QueryLaunch {
            observe_progress: false,
            idempotency_key: Id::new("storage-initial").unwrap(),
        },
    );
    assert_eq!(prior.outcome, FreshOutcome::Created);
    let before = identity(&connection(&administration, project));
    let before_claims = claims(&fixture.deployment);
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let before_objects = object_identities(&[
        "get",
        "statefulsets,pods,pvc,services,configmaps",
        "-n",
        namespace,
    ]);
    let durable = cap.digest("runtime-controller/controller/controller-state.json");
    cap.fill_running(fixture, "controller");
    let request = quota::request(project, "full-refused", "storage-full-refused");
    assert!(
        matches!(
            administration.controller_admin(&request).unwrap(),
            ControllerAdminResponse::Failed {
                failure:
                    spacesuit_core::runtime_control::RuntimeControllerControlFailure::Unavailable
            }
        ),
        "full Controller store must return the bounded unavailable failure, not acknowledge launch"
    );
    assert_eq!(
        cap.digest("runtime-controller/controller/controller-state.json"),
        durable
    );
    assert_eq!(
        object_identities(&[
            "get",
            "statefulsets,pods,pvc,services,configmaps",
            "-n",
            namespace
        ]),
        before_objects
    );
    assert_eq!(claims(&fixture.deployment), before_claims);
    cap.free_filler();
    fixture.client.stop_controller(&fixture.deployment).unwrap();
    fixture
        .client
        .start_controller(&fixture.deployment)
        .unwrap();
    wait_ready(&fixture.client, &fixture.deployment).unwrap();
    cap.verify_running(fixture, "controller");
    assert_eq!(
        quota::receipt(
            &administration,
            &ControllerAdminRequest::QueryLaunch {
                observe_progress: false,
                idempotency_key: Id::new("storage-initial").unwrap(),
            }
        ),
        prior
    );
    assert_eq!(identity(&connection(&administration, project)), before);
    // Reuse the healthy environment under a new request: no extra environment
    // or model turn is needed to prove durable admission works after recovery.
    let recovered = quota::settled(
        &administration,
        quota::receipt(
            &administration,
            &quota::request(project, "default", "storage-after-recovery"),
        ),
    );
    assert_eq!(recovered.outcome, FreshOutcome::Created);
    assert_eq!(recovered.environment_id, prior.environment_id);
    model::exec(
        project,
        &[
            "/bin/sh",
            "-c",
            "set -eu; test \"$(cat /workspace/wp026-storage-prior)\" = durable-before-full; printf 'controller-recovered\n' > /workspace/wp026-storage-next; sync -f /workspace/wp026-storage-next; test \"$(cat /workspace/wp026-storage-next)\" = controller-recovered",
        ],
        true,
    );
    assert_eq!(identity(&connection(&administration, project)), before);
    eprintln!(
        "K20 Controller store: full-store launch returned unavailable with no new workload/claim or committed state; reopen preserved original receipt and protected boot; fresh admission and fsynced work recovered"
    );
}

fn hub_case(fixture: &InstalledFixture, project: &Id, cap: &mut CappedDisk) {
    let administration = Administration::for_runtime(&fixture.runtime).unwrap();
    assert!(hub(fixture, "disable").ok);
    assert!(!hub_enabled(fixture));
    let before = identity(&connection(&administration, project));
    let before_claims = claims(&fixture.deployment);
    let durable = cap.digest("state/hub-state.json");
    cap.fill_running(fixture, "hub");
    let refused = hub(fixture, "enable");
    assert!(!refused.ok && refused.result.is_none());
    let error = refused.error.unwrap();
    assert_eq!(error.code, "RAD_STORAGE");
    assert!(!error.message.is_empty() && error.message.len() <= 1024);
    assert!(!hub_enabled(fixture));
    assert_eq!(cap.digest("state/hub-state.json"), durable);
    assert_eq!(identity(&connection(&administration, project)), before);
    assert_eq!(claims(&fixture.deployment), before_claims);
    cap.free_filler();
    fixture.client.stop_hub(&fixture.deployment).unwrap();
    fixture
        .client
        .set_hub_running(&fixture.deployment, true)
        .unwrap();
    wait_ready(&fixture.client, &fixture.deployment).unwrap();
    cap.verify_running(fixture, "hub");
    assert!(!hub_enabled(fixture));
    assert_eq!(cap.digest("state/hub-state.json"), durable);
    assert!(hub(fixture, "enable").ok && hub_enabled(fixture));
    fixture.client.stop_hub(&fixture.deployment).unwrap();
    fixture
        .client
        .set_hub_running(&fixture.deployment, true)
        .unwrap();
    wait_ready(&fixture.client, &fixture.deployment).unwrap();
    assert!(
        hub_enabled(fixture),
        "successful state write did not survive reopen"
    );
    model::exec(
        project,
        &[
            "/bin/sh",
            "-c",
            "set -eu; test \"$(cat /workspace/wp026-storage-prior)\" = durable-before-full; printf 'hub-recovered\n' > /workspace/wp026-storage-next; sync -f /workspace/wp026-storage-next; test \"$(cat /workspace/wp026-storage-next)\" = hub-recovered",
        ],
        true,
    );
    assert_eq!(identity(&connection(&administration, project)), before);
    eprintln!(
        "K20 Hub store: full-store publication returned RAD_STORAGE without acknowledgement or state change; prior state survived reopen; recovered write survived another reopen and protected useful work passed"
    );
}

fn run(component: &str) {
    let name = Id::new(format!("wp026-full-{component}")).unwrap();
    let project = Id::new(format!("wp026-full-{component}-project")).unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let original_inventory = object_identities(&["get", "nodes,namespaces,pv"]);
    assert_profiles_removed(&original_inventory);
    let mut cap = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture_with_quota(
            name.as_str(),
            component != "environment",
            Some(RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 1,
            }),
        );
        let administration = Administration::for_runtime(&fixture.runtime).unwrap();
        fixture
            .store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        quota::register(&fixture, &project, &administration);
        let initial = quota::settled(
            &administration,
            quota::receipt(
                &administration,
                &quota::request(&project, "default", "storage-initial"),
            ),
        );
        assert_eq!(initial.outcome, FreshOutcome::Created);
        let launched = connection(&administration, &project);
        cap = Some(if component == "environment" {
            CappedDisk::discover(&fixture, &launched)
        } else {
            CappedDisk::discover_system(&fixture, component)
        });
        let cap = cap.as_mut().unwrap();
        cap.remember_tasks();
        match component {
            "environment" => {
                command(
                    &setting("SPACESUIT_K8S_TEST_CLI"),
                    &[
                        "stop",
                        "--project",
                        project.as_str(),
                        "--session",
                        "default",
                        "--format",
                        "json",
                    ],
                    true,
                );
            }
            "controller" => fixture.client.stop_controller(&fixture.deployment).unwrap(),
            "hub" => fixture.client.stop_hub(&fixture.deployment).unwrap(),
            _ => unreachable!(),
        }
        cap.prepare();
        match component {
            "environment" => {
                command(
                    &setting("SPACESUIT_K8S_TEST_CLI"),
                    &[
                        "launch",
                        "--wait-ready",
                        "--registered-project",
                        project.as_str(),
                        "--format",
                        "json",
                    ],
                    true,
                );
            }
            "controller" => fixture
                .client
                .start_controller(&fixture.deployment)
                .unwrap(),
            "hub" => fixture
                .client
                .set_hub_running(&fixture.deployment, true)
                .unwrap(),
            _ => unreachable!(),
        }
        wait_ready(&fixture.client, &fixture.deployment).unwrap();
        cap.verify_running(&fixture, component);
        model::exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; printf 'durable-before-full\n' > /workspace/wp026-storage-prior; sync -f /workspace/wp026-storage-prior; sync -f /workspace",
            ],
            true,
        );
        match component {
            "environment" => environment_case(&fixture, &project, cap),
            "controller" => controller_case(&fixture, &project, cap),
            "hub" => hub_case(&fixture, &project, cap),
            _ => unreachable!(),
        }
    }));
    let cleanup = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(cap) = &mut cap {
            cap.restore_space();
            assert_eq!(
                remove_command(&name, &["--retain-state", "--yes"])["complete"],
                true
            );
            if component == "controller" {
                cap.restore_underlay();
            }
            cap.detach();
        }
        if load(&store, &name).unwrap().is_some() {
            assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
        }
        if let Some(cap) = &mut cap {
            cap.delete_image();
        }
    }));
    if let Err(failure) = cleanup {
        if let Some(cap) = &cap {
            cap.recovery();
        }
        std::panic::resume_unwind(failure);
    }
    assert_eq!(
        object_identities(&["get", "nodes,namespaces,pv"]),
        original_inventory
    );
    assert_profiles_removed(&original_inventory);
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    eprintln!(
        "K20 {component} full-storage case: exact installation, claim, node-profile, loop-image and local registration cleanup passed"
    );
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}

#[test]
#[ignore = "requires the owned k3d cell, imported candidate images and public CLI"]
fn running_environment_full_store_preserves_durable_work() {
    run("environment");
}

#[test]
#[ignore = "requires the owned k3d cell, imported candidate images and public CLI"]
fn controller_full_store_refuses_commit_and_recovers() {
    run("controller");
}

#[test]
#[ignore = "requires the owned k3d cell, imported candidate images and public CLI"]
fn hub_full_store_refuses_commit_and_recovers() {
    run("hub");
}
