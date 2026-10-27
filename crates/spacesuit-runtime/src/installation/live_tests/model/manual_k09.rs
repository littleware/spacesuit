//! Private retained K09 arrangement and independent observation; UI actions stay manual.
use super::*;
use controller_loss::{Client, TESTS, identity};
use spacesuit_core::configuration::Digest;
use spacesuit_core::host_control::AdmissionObservation;
use spacesuit_provider_kubernetes::KubernetesRuntimeProvider;

const NAME: &str = "wp026-k09-clients";
const INTERRUPT: &str = "set -eu\ncd /workspace\ncase \"$1\" in probe|desktop|phone) ;; *) exit 2 ;; esac\ntest ! -e \"$1-interrupt-started\"\nprintf '%s\\n' \"$$\" > \"$1-interrupt.pid\"\nsed 's/.*) //' /proc/$$/stat | awk '{print $20}' > \"$1-interrupt.start\"\nprintf '%s\\n' \"$1\" > \"$1-interrupt-started\"\nsleep 120\nprintf '%s\\n' finished > \"$1-interrupt-finished\"\n";

fn has_edit_marker(source: &str, stage: &str) -> bool {
    let marker = format!("# k09-{stage}");
    source.lines().any(|line| {
        line.trim_end()
            .strip_suffix(&marker)
            .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with(char::is_whitespace))
    })
}

fn edit_failures(source: &str, proofs: &[(&str, Vec<u8>)]) -> Vec<String> {
    let mut failures = Vec::new();
    for (stage, bytes) in proofs {
        if bytes != format!("{stage}\n").as_bytes() {
            failures.push(format!("{stage}: proof bytes differ or file is missing"));
        }
        if !has_edit_marker(source, stage) {
            failures.push(format!("{stage}: exact comment marker is missing"));
        }
    }
    failures
}

fn read_optional_file(project: &Id, path: &str) -> Vec<u8> {
    exec(
        project,
        &[
            "sh",
            "-c",
            "if test -f \"$1\"; then cat \"$1\"; fi",
            "k09",
            path,
        ],
        true,
    )
}

fn command_stopped(project: &Id, role: &str) -> bool {
    // The immutable script records both PID and start tick before its readiness
    // marker. A reused PID or an exited zombie is not the selected live command.
    exec(
        project,
        &[
            "sh",
            "-c",
            "set -eu; cd /workspace; pid=$(cat \"$1-interrupt.pid\"); start=$(cat \"$1-interrupt.start\"); if test -e /proc/$pid/stat; then current=$(sed 's/.*) //' /proc/$pid/stat); state=$(printf '%s' \"$current\" | awk '{print $1}'); ticks=$(printf '%s' \"$current\" | awk '{print $20}'); if test \"$ticks\" = \"$start\" && test \"$state\" != Z && test \"$state\" != X; then printf running; exit 0; fi; fi; printf stopped",
            "k09",
            role,
        ],
        true,
    ) == b"stopped"
}

fn begin_foreground_interruption(
    client: &mut Client,
    project: &Id,
    thread: &str,
    role: &str,
) -> String {
    assert!(matches!(role, "probe" | "desktop"));
    let before = client.turns(thread);
    assert!(before.iter().all(|turn| turn[1] != "inProgress"));
    client.request(
        "thread/shellCommand",
        json!({"threadId":thread,
        "command":format!("exec sh /workspace/interrupt.sh {role}"), "timeoutMs":150_000}),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let path = format!("/workspace/{role}-interrupt-started");
    while read_optional_file(project, &path) != format!("{role}\n").as_bytes() {
        assert!(
            std::time::Instant::now() < deadline,
            "K09 foreground command did not start"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let turns = client.turns(thread);
    assert_eq!(turns.len(), before.len() + 1);
    assert_eq!(&turns[..before.len()], before.as_slice());
    assert_eq!(turns.last().unwrap()[1], "inProgress");
    assert!(
        !command_stopped(project, role),
        "K09 foreground command already exited"
    );
    turns.last().unwrap()[0].as_str().unwrap().to_owned()
}

#[test]
fn edit_markers_accept_standalone_and_inline_comments() {
    for source in [
        "# k09-desktop\n",
        "  # k09-desktop \n",
        "printf '%s\\n' 5 # k09-desktop\n",
    ] {
        assert!(has_edit_marker(source, "desktop"));
    }
    for source in [
        "# k09-desktop-reconnect\n",
        "# k09-desktop-extra\n",
        "printf '# k09-desktop'\n",
        "value# k09-desktop\n",
    ] {
        assert!(!has_edit_marker(source, "desktop"));
    }
}

#[test]
fn edit_observation_reports_all_failed_stages() {
    let failures = edit_failures(
        "# k09-desktop-reconnect\n",
        &[
            ("desktop", b"desktop\n".to_vec()),
            ("phone", Vec::new()),
            ("desktop-reconnect", b"desktop-reconnect\n".to_vec()),
        ],
    );
    assert_eq!(
        failures,
        [
            "desktop: exact comment marker is missing",
            "phone: proof bytes differ or file is missing",
            "phone: exact comment marker is missing"
        ]
    );
}

fn record_path() -> PathBuf {
    PathBuf::from(setting("SPACESUIT_WP026_K09_DIRECTORY")).join("fixture.json")
}

fn retained_fixture(project: &Id) -> InstalledFixture {
    let store = OperationsStore::for_current_user().unwrap();
    let installation = load(&store, project).unwrap().unwrap();
    assert!(installation.ready);
    InstalledFixture {
        client: KubernetesClient::connect(&installation.connection).unwrap(),
        deployment: installation.deployment.unwrap(),
        runtime: store
            .read_runtime::<KubernetesTarget>(project)
            .unwrap()
            .unwrap(),
        store,
    }
}

fn check_tests(project: &Id) {
    exec(project, &["sh", "/workspace/test_total.sh"], true);
    for (file, source) in [("test_total.sh", TESTS), ("interrupt.sh", INTERRUPT)] {
        let path = format!("/workspace/{file}");
        assert_eq!(
            exec(project, &["sha256sum", &path], true),
            format!("{}  {path}\n", &Digest::of_text(source).as_str()[7..]).as_bytes()
        );
    }
}

#[test]
#[ignore = "requires the owned candidate cell; intentionally retains one manual K09 fixture"]
fn prepare_desktop_phone_fixture() {
    let record = record_path();
    assert!(record.parent().unwrap().is_dir());
    let retained: Option<Value> = record
        .exists()
        .then(|| serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap());
    let original: Vec<[String; 3]> = retained.as_ref().map_or_else(
        || object_identities(&["get", "nodes,namespaces,pv"]),
        |previous| serde_json::from_value(previous["initialInventory"].clone()).unwrap(),
    );
    let project = Id::new(NAME).unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = if let Some(previous) = &retained {
            assert_eq!(previous["state"], "installed-preparing");
            assert_eq!(previous["project"], NAME);
            let fixture = retained_fixture(&project);
            assert_eq!(
                serde_json::to_value(&fixture.runtime.runtime_id).unwrap(),
                previous["runtimeId"]
            );
            fixture
        } else {
            assert!(store.read_project_runtime(&project).unwrap().is_none());
            assert!(load(&store, &project).unwrap().is_none());
            let fixture = installed_fixture(NAME, false);
            store
                .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
                .unwrap();
            register_model_project(&fixture, &project, "default-allow", None);
            let checkpoint = json!({"state":"installed-preparing","runtime":NAME,"project":NAME,
                "runtimeId":fixture.runtime.runtime_id,"initialInventory":original});
            std::fs::write(&record, serde_json::to_vec_pretty(&checkpoint).unwrap()).unwrap();
            fixture
        };
        let launch: Value = serde_json::from_slice(&command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                NAME,
                "--wait-ready",
                "--format",
                "json",
            ],
            true,
        ))
        .unwrap();
        let checkpoint = json!({"state":"launched-awaiting-seed","runtime":NAME,"project":NAME,
            "runtimeId":fixture.runtime.runtime_id,"initialInventory":original});
        std::fs::write(&record, serde_json::to_vec_pretty(&checkpoint).unwrap()).unwrap();
        exec(
            &project,
            &[
                "sh",
                "-c",
                "set -eu; printf '%s\\n' 'sum=0; for n; do sum=$((sum+n)); done; printf \"%s\\n\" \"$sum\"' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; printf '%s' \"$2\" > /workspace/interrupt.sh; git -C /workspace add total.sh test_total.sh interrupt.sh; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture",
                "fixture",
                TESTS,
                INTERRUPT,
            ],
            true,
        );
        check_tests(&project);
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(NAME, &Default::default()).unwrap(),
        )
        .unwrap();
        let admin =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let current = update::connection(&admin, &project, &environment);
        assert_eq!(
            controller_loss::api::inspect(&admin, &project, &environment).observation,
            AdmissionObservation::Healthy
        );
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let before = identity(&mut provider, &current);
        let before_claims = claims(&fixture.deployment);
        let mut details = json!({"state":"preparing-retained","runtime":NAME,"project":NAME,
            "runtimeId":fixture.runtime.runtime_id,"environmentId":environment,"desktopSshHost":launch["desktopSshHost"],
            "workspace":"/workspace","identity":before,"claims":before_claims,"initialInventory":original,
            "immutableTestSha256":Digest::of_text(TESTS),"immutableInterruptSha256":Digest::of_text(INTERRUPT),
            "workloadNamespace":fixture.deployment.workload_namespace.name,
            "systemNamespace":fixture.deployment.system_namespace.name,
            "cleanup":"public remove runtime --yes; exact baseline required"});
        std::fs::write(&record, serde_json::to_vec_pretty(&details).unwrap()).unwrap();
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            current.resources.clone(),
            current.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, "");
        let started = client.request(
            "thread/start",
            json!({"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}),
        );
        let thread = started["thread"]["id"].as_str().unwrap().to_owned();
        client.thread = thread.clone();
        details["threadId"] = json!(thread);
        details["taskSource"] = started["thread"]["source"].clone();
        std::fs::write(&record, serde_json::to_vec_pretty(&details).unwrap()).unwrap();
        // Establish persisted history on the creating connection. This is fixture
        // arrangement; only the following real native turn proves client work.
        let bootstrap = client.turn(&thread, "This is the K09 shared-client fixture. Reply ready. Do not run commands or change files.");
        client.finish(&bootstrap, "completed");
        let prior = client.turns(&thread);
        assert_eq!(prior.len(), 1);
        super::super::performance::continue_codex_console(
            &project,
            &thread,
            "Add '# k09-native' to total.sh; run sh test_total.sh; write native\\n to native-proof.",
            &mut || {
                let turns = client.turns(&thread);
                if turns.len() == prior.len() {
                    return false;
                }
                assert_eq!(turns.len(), prior.len() + 1);
                assert_eq!(&turns[..prior.len()], prior.as_slice());
                turns.last().unwrap()[1] == "completed"
            },
        );
        check_tests(&project);
        assert_eq!(
            exec(&project, &["cat", "/workspace/native-proof"], true),
            b"native\n"
        );
        assert!(has_edit_marker(
            &String::from_utf8(exec(&project, &["cat", "/workspace/total.sh"], true)).unwrap(),
            "native"
        ));
        let probe = begin_foreground_interruption(&mut client, &project, &thread, "probe");
        client.request("turn/interrupt", json!({"threadId":thread,"turnId":probe}));
        client.finish_with_timeout(&probe, "interrupted", Duration::from_secs(10));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !command_stopped(&project, "probe") {
            assert!(
                std::time::Instant::now() < deadline,
                "K09 foreground command survived interruption"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        exec(
            &project,
            &["test", "!", "-e", "/workspace/probe-interrupt-finished"],
            true,
        );
        details["foregroundInterruptionVerified"] = json!(true);
        let after = update::connection(&admin, &project, &environment);
        assert_eq!(identity(&mut provider, &after), before);
        assert_eq!(claims(&fixture.deployment), before_claims);
        let listing = client.request(
            "thread/list",
            json!({"sourceKinds":["cli","vscode","appServer","exec"],"limit":20}),
        );
        assert_eq!(listing["data"].as_array().unwrap().len(), 1);
        assert_eq!(listing["data"][0]["id"], thread);
        details["state"] = json!("prepared-manual-ui-pending");
        details["turnHistory"] = json!(client.turns(&thread));
        details["nativeClientUsefulTurn"] = json!(true);
        std::fs::write(&record, serde_json::to_vec_pretty(&details).unwrap()).unwrap();
        eprintln!(
            "K09 prepared: actual native continuation, immutable tests and unchanged environment/thread passed; Desktop and phone pending"
        );
    }));
    if let Err(failure) = result {
        if record.exists() {
            eprintln!(
                "K09 preparation failed; recorded owned environment retained for diagnosis, not ready for manual acceptance"
            );
            std::panic::resume_unwind(failure);
        }
        if load(&store, &project).unwrap().is_some() {
            assert_eq!(remove_command(&project, &["--yes"])["complete"], true);
        }
        assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
        assert_profiles_removed(&original);
        std::panic::resume_unwind(failure);
    }
}

#[test]
#[ignore = "starts the explicit foreground command after the owner's Desktop edit; owner presses Stop"]
fn begin_desktop_interruption() {
    let mut baseline: Value =
        serde_json::from_slice(&std::fs::read(record_path()).unwrap()).unwrap();
    assert_eq!(baseline["foregroundInterruptionVerified"], true);
    let project = Id::new(NAME).unwrap();
    let environment = Id::new(baseline["environmentId"].as_str().unwrap()).unwrap();
    let fixture = retained_fixture(&project);
    let admin = crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let current = update::connection(&admin, &project, &environment);
    let mut provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    assert_eq!(identity(&mut provider, &current), baseline["identity"]);
    assert_eq!(
        serde_json::to_value(claims(&fixture.deployment)).unwrap(),
        baseline["claims"]
    );
    assert_eq!(
        exec(&project, &["cat", "/workspace/desktop-proof"], true),
        b"desktop\n"
    );
    let thread = baseline["threadId"].as_str().unwrap().to_owned();
    let tunnel = crate::RemoteTunnel::start(
        provider,
        current.resources,
        current.process,
        std::env::current_dir().unwrap(),
    )
    .unwrap();
    let mut client = Client::connect(&tunnel, &thread);
    let before = client.turns(&thread);
    let prior = baseline["turnHistory"].as_array().unwrap();
    assert_eq!(before.len(), prior.len() + 1);
    assert_eq!(&before[..prior.len()], prior.as_slice());
    assert_eq!(before.last().unwrap()[1], "completed");
    let turn = begin_foreground_interruption(&mut client, &project, &thread, "desktop");
    baseline["desktopInterruptionTurn"] = json!(turn);
    std::fs::write(record_path(), serde_json::to_vec_pretty(&baseline).unwrap()).unwrap();
    eprintln!(
        "K09 foreground command is running; press Stop in the existing Desktop task before 120 seconds elapse"
    );
}

#[test]
#[ignore = "read-only independent evidence check after the owner performs the K09 UI steps"]
fn verify_desktop_phone_fixture() {
    let baseline: Value = serde_json::from_slice(&std::fs::read(record_path()).unwrap()).unwrap();
    let project = Id::new(NAME).unwrap();
    let environment = Id::new(baseline["environmentId"].as_str().unwrap()).unwrap();
    let fixture = retained_fixture(&project);
    let admin = crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let current = update::connection(&admin, &project, &environment);
    let mut provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    assert_eq!(identity(&mut provider, &current), baseline["identity"]);
    assert_eq!(
        serde_json::to_value(claims(&fixture.deployment)).unwrap(),
        baseline["claims"]
    );
    assert_eq!(
        controller_loss::api::inspect(&admin, &project, &environment).observation,
        AdmissionObservation::Healthy
    );
    check_tests(&project);
    let source = String::from_utf8(exec(&project, &["cat", "/workspace/total.sh"], true)).unwrap();
    let proofs: Vec<_> = [
        "native",
        "desktop",
        "desktop-reconnect",
        "phone",
        "phone-reconnect",
    ]
    .into_iter()
    .map(|stage| {
        (
            stage,
            read_optional_file(&project, &format!("/workspace/{stage}-proof")),
        )
    })
    .collect();
    let mut failures = edit_failures(&source, &proofs);
    let useful_edits_passed = failures.is_empty();
    let command_started =
        read_optional_file(&project, "/workspace/desktop-interrupt-started") == b"desktop\n";
    let command_finished = !exec(
        &project,
        &[
            "sh",
            "-c",
            "if test -e /workspace/desktop-interrupt-finished; then printf present; fi",
        ],
        true,
    )
    .is_empty();
    let command_is_stopped = command_started && command_stopped(&project, "desktop");
    if !command_started {
        failures.push("desktop: interruption command did not start".into());
    }
    if command_finished {
        failures.push("desktop: interrupted command reached its completion marker".into());
    }
    if command_started && !command_is_stopped {
        failures.push("desktop: interrupted command remains alive".into());
    }
    let thread = baseline["threadId"].as_str().unwrap();
    let tunnel = crate::RemoteTunnel::start(
        provider,
        current.resources,
        current.process,
        std::env::current_dir().unwrap(),
    )
    .unwrap();
    let mut client = Client::connect(&tunnel, thread);
    let turns = client.turns(thread);
    let prior = baseline["turnHistory"].as_array().unwrap();
    if turns.len() != prior.len() + 5 {
        failures.push("history: expected exactly five client turns after preparation".into());
    }
    if turns.get(..prior.len()) != Some(prior.as_slice()) {
        failures.push("history: prepared turns changed".into());
    }
    for (offset, (stage, status)) in [
        ("desktop", "completed"),
        ("desktop-interrupt", "interrupted"),
        ("desktop-reconnect", "completed"),
        ("phone", "completed"),
        ("phone-reconnect", "completed"),
    ]
    .into_iter()
    .enumerate()
    {
        if !turns
            .get(prior.len() + offset)
            .is_some_and(|turn| turn[1] == status)
        {
            failures.push(format!("{stage}: expected {status} turn is missing"));
        }
    }
    let desktop_interrupted = turns.get(prior.len() + 1).is_some_and(|turn| {
        turn[1] == "interrupted" && turn[0] == baseline["desktopInterruptionTurn"]
    });
    if baseline["foregroundInterruptionVerified"] != true || !desktop_interrupted {
        failures
            .push("desktop: foreground preflight or exact interrupted turn is unverified".into());
    }
    let listing = client.request(
        "thread/list",
        json!({"sourceKinds":["cli","vscode","appServer","exec"],"limit":20}),
    );
    if !listing["data"]
        .as_array()
        .is_some_and(|threads| threads.len() == 1 && threads[0]["id"] == thread)
    {
        failures.push("history: expected one unchanged upstream task".into());
    }
    let receipt = json!({"state":if failures.is_empty() {"independent-checks-passed-owner-ui-report-required"} else {"independent-checks-failed"},"threadId":thread,"turnHistory":turns,
        "identityPreserved":true,"claimsPreserved":true,"immutableTestsPassed":true,
        "requiredUsefulEditsPassed":useful_edits_passed,
        "desktopInterruptionPassed":desktop_interrupted && command_is_stopped && !command_finished,
        "failures":failures,
        "phoneInterruption":{"status":"deferred-by-owner","executed":false},
        "phoneReconnect":if failures.is_empty() {"same-thread distinct edit and independent test passed"} else {"consult stage failures"}});
    std::fs::write(
        record_path().with_file_name("verification.json"),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
    assert!(
        failures.is_empty(),
        "K09 independent checks failed: {}",
        failures.join("; ")
    );
    eprintln!(
        "K09 independent checks passed; correlate with owner Desktop/phone actions and versions before acceptance"
    );
}
