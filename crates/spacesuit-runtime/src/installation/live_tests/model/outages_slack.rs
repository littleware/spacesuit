//! TC-INT-BACKEND-KUBERNETES-001 K19: actual Slack task during endpoint loss.
use super::*;
use controller_loss::{Client, TESTS, api::Partition, identity};
use spacesuit_core::configuration::Digest;
use spacesuit_provider_kubernetes::{KubernetesRuntimeProvider, ObjectName};
use std::time::Instant;

fn phase(directory: &Path, name: &str, channel: &Value) {
    std::fs::write(
        directory.join("phase.json"),
        serde_json::to_vec(&json!({"phase":name,"channelName":channel})).unwrap(),
    )
    .unwrap();
    eprintln!("K19 Slack phase={name}");
}

fn browser_observed(directory: &Path, name: &str) {
    let deadline = Instant::now() + Duration::from_secs(900);
    while !directory.join(name).is_file() {
        assert!(
            Instant::now() < deadline,
            "Slack browser observation expired"
        );
        std::thread::sleep(Duration::from_secs(1));
    }
}

pub(super) fn marker(project: &Id, path: &str) {
    let deadline = Instant::now() + Duration::from_secs(240);
    while exec(
        project,
        &[
            "sh",
            "-c",
            "if test -f \"$1\"; then printf ready; fi",
            "fixture",
            path,
        ],
        true,
    ) != b"ready"
    {
        assert!(Instant::now() < deadline, "Slack task marker unavailable");
        std::thread::sleep(Duration::from_secs(1));
    }
}

pub(super) fn completed(client: &mut Client, thread: &str, previous: &[Value]) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(240);
    loop {
        let turns = client.turns(thread);
        assert_eq!(turns.len(), previous.len() + 1, "Slack turn count changed");
        assert_eq!(&turns[..previous.len()], previous, "Slack replayed a turn");
        let last = turns.last().unwrap();
        assert!(
            previous.iter().all(|turn| turn[0] != last[0]),
            "Slack reused a completed turn"
        );
        if last[1] == "completed" {
            return turns;
        }
        assert_eq!(last[1], "inProgress", "Slack turn failed");
        assert!(Instant::now() < deadline, "Slack turn did not complete");
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[test]
#[ignore = "requires the owned cell, dedicated Slack credentials and actual browser interaction"]
fn slack_outage_preserves_task_and_recovers_without_replay() {
    let directory = PathBuf::from(setting("SPACESUIT_WP026_SLACK_CONTROL_DIRECTORY"));
    assert!(directory.is_dir());
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
    let name = Id::new("wp026-k19-slack-outage").unwrap();
    let project = Id::new("wp026-k19-slack-selection").unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let mut installed = None;
    let mut partition = None;
    let mut fault_active = false;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), true));
        let fixture = installed.as_ref().unwrap();
        store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        let (configuration, _) = network::register_radio_configuration(
            fixture,
            &project,
            model_project_configuration(fixture, &project, "default-allow"),
        );
        let channel = &configuration["radio"]["slack"]["channel_name"];
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.as_str(),
                "--wait-ready",
                "--format",
                "json",
            ],
            true,
        );
        exec(
            &project,
            &[
                "sh",
                "-c",
                "set -eu; printf '%s\\n' 'printf \"%s\\n\" \"${1:-0}\"' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; git -C /workspace add total.sh test_total.sh; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture",
                "fixture",
                TESTS,
            ],
            true,
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], false);
        let immutable = format!(
            "{}  /workspace/test_total.sh\n",
            &Digest::of_text(TESTS).as_str()[7..]
        )
        .into_bytes();
        phase(&directory, "ready-for-baseline-task", channel);
        browser_observed(&directory, "baseline-visible");
        marker(&project, "/workspace/slack-baseline");
        exec(&project, &["sh", "/workspace/test_total.sh"], true);
        assert_eq!(
            exec(&project, &["sha256sum", "/workspace/test_total.sh"], true),
            immutable
        );
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                project.as_str(),
                &Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        let administration =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let current = update::connection(&administration, &project, &environment);
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let before = identity(&mut provider, &current);
        let before_claims = claims(&fixture.deployment);
        let select = |name, container| {
            fixture
                .client
                .select_pod(
                    &fixture.deployment,
                    &fixture.deployment.system_namespace,
                    &ObjectName::new(name).unwrap(),
                    &ObjectName::new(container).unwrap(),
                )
                .unwrap()
        };
        let controller = select("controller-0", "controller");
        let hub = select("hub-0", "hub");
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            current.resources.clone(),
            current.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, "");
        let listed = client.request("thread/list", json!({"sourceKinds":[],"limit":10}));
        let threads = listed["data"].as_array().unwrap();
        assert_eq!(threads.len(), 1, "Slack did not create exactly one task");
        assert!(listed["nextCursor"].is_null());
        let thread = threads[0]["id"].as_str().unwrap().to_owned();
        client.thread = thread.clone();
        let baseline = completed(&mut client, &thread, &[]);
        phase(&directory, "ready-for-outage-turn", channel);
        marker(&project, "/workspace/slack-started");
        let pending = client.turns(&thread);
        assert_eq!(pending.len(), baseline.len() + 1);
        assert_eq!(&pending[..baseline.len()], baseline.as_slice());
        assert_eq!(pending.last().unwrap()[1], "inProgress");
        partition = Some(Partition::external_https(fixture, hub.clone()));
        let fault = partition.as_ref().unwrap();
        fault_active = true;
        fault.block(fixture);
        let deadline = Instant::now() + Duration::from_secs(90);
        while !fault.traffic_observed(fixture) {
            assert!(
                Instant::now() < deadline,
                "Slack outage matched no HTTPS traffic"
            );
            std::thread::sleep(Duration::from_secs(1));
        }
        exec(&project, &["touch", "/workspace/slack-release"], true);
        let during = completed(&mut client, &thread, &baseline);
        assert_eq!(during.last().unwrap()[0], pending.last().unwrap()[0]);
        assert_eq!(
            exec(&project, &["cat", "/workspace/outage-work"], true),
            b"during\n"
        );
        fault.check(fixture);
        fixture
            .client
            .check_pod(&fixture.deployment, &controller)
            .unwrap();
        fixture.client.check_pod(&fixture.deployment, &hub).unwrap();
        assert_eq!(identity(&mut provider, &current), before);
        assert_eq!(claims(&fixture.deployment), before_claims);
        eprintln!("K19 Slack: actual HTTPS denial; same task completed useful work during loss");
        fault.restore(fixture);
        fault_active = false;
        phase(&directory, "ready-for-recovery-turn", channel);
        marker(&project, "/workspace/slack-recovered");
        let recovered = completed(&mut client, &thread, &during);
        assert_eq!(recovered.len(), 3);
        assert_eq!(
            exec(&project, &["cat", "/workspace/outage-work"], true),
            b"during\nrecovered\n"
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], true);
        assert_eq!(
            exec(&project, &["sha256sum", "/workspace/test_total.sh"], true),
            immutable
        );
        fixture
            .client
            .check_pod(&fixture.deployment, &controller)
            .unwrap();
        fixture.client.check_pod(&fixture.deployment, &hub).unwrap();
        assert_eq!(identity(&mut provider, &current), before);
        assert_eq!(claims(&fixture.deployment), before_claims);
        phase(&directory, "verify-recovery-in-slack", channel);
        browser_observed(&directory, "recovery-visible");
        eprintln!(
            "K19 Slack: browser observed recovery; three distinct completed turns on original task, exact work with no replay; process, Pod, Controller, Hub and claims unchanged"
        );
        drop(client);
        drop(tunnel);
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
    }));
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if fault_active {
            partition
                .as_ref()
                .unwrap()
                .restore(installed.as_ref().unwrap());
        }
    }));
    if restored.is_err() {
        partition.as_ref().unwrap().report_cleanup_failure();
    }
    assert!(
        restored.is_ok(),
        "Slack fault restoration failed; installation retained"
    );
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
        }
    }));
    assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
    assert!(load(&store, &name).unwrap().is_none());
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    assert_profiles_removed(&original);
    assert!(removed.is_ok(), "Slack owned runtime removal failed");
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
    eprintln!("K19 Slack: public runtime removal and exact baseline cleanup passed");
}
