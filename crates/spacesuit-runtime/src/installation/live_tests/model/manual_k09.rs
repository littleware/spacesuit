//! Private retained K09 arrangement and independent observation; UI actions stay manual.
use super::*;
use controller_loss::{Client, TESTS, identity};
use spacesuit_core::configuration::Digest;
use spacesuit_core::host_control::AdmissionObservation;
use spacesuit_provider_kubernetes::KubernetesRuntimeProvider;

const NAME: &str = "wp026-k09-clients";
const INTERRUPT: &str = "set -eu\ncd /workspace\ncase \"$1\" in desktop|phone) ;; *) exit 2 ;; esac\ntest ! -e \"$1-interrupt-started\"\nprintf '%s\\n' \"$$\" > \"$1-interrupt.pid\"\nsed 's/.*) //' /proc/$$/stat | awk '{print $20}' > \"$1-interrupt.start\"\nprintf '%s\\n' \"$1\" > \"$1-interrupt-started\"\nsleep 120\nprintf '%s\\n' finished > \"$1-interrupt-finished\"\n";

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
        assert!(
            String::from_utf8(exec(&project, &["cat", "/workspace/total.sh"], true))
                .unwrap()
                .lines()
                .any(|line| line.trim() == "# k09-native")
        );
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
    for stage in [
        "native",
        "desktop",
        "desktop-reconnect",
        "phone",
        "phone-reconnect",
    ] {
        let file = format!("/workspace/{stage}-proof");
        let marker = format!("# k09-{stage}");
        assert_eq!(
            exec(&project, &["cat", &file], true),
            format!("{stage}\n").as_bytes()
        );
        assert!(
            String::from_utf8(exec(&project, &["cat", "/workspace/total.sh"], true))
                .unwrap()
                .lines()
                .any(|line| line.trim() == marker)
        );
    }
    assert_eq!(
        exec(
            &project,
            &["cat", "/workspace/desktop-interrupt-started"],
            true
        ),
        b"desktop\n"
    );
    exec(
        &project,
        &["test", "!", "-e", "/workspace/desktop-interrupt-finished"],
        true,
    );
    // Check the original shell's lifetime, not merely absence of its delayed
    // completion marker. A reused PID or an exited zombie is not a live command.
    exec(
        &project,
        &[
            "sh",
            "-c",
            "set -eu; pid=$(cat /workspace/desktop-interrupt.pid); start=$(cat /workspace/desktop-interrupt.start); if test -e /proc/$pid/stat; then current=$(sed 's/.*) //' /proc/$pid/stat); state=$(printf '%s' \"$current\" | awk '{print $1}'); ticks=$(printf '%s' \"$current\" | awk '{print $20}'); test \"$ticks\" != \"$start\" || test \"$state\" = Z || test \"$state\" = X; fi",
        ],
        true,
    );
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
    assert_eq!(turns.len(), prior.len() + 5);
    assert_eq!(&turns[..prior.len()], prior.as_slice());
    for (offset, status) in [
        (0, "completed"),
        (1, "interrupted"),
        (2, "completed"),
        (3, "completed"),
        (4, "completed"),
    ] {
        assert_eq!(turns[prior.len() + offset][1], status);
    }
    let listing = client.request(
        "thread/list",
        json!({"sourceKinds":["cli","vscode","appServer","exec"],"limit":20}),
    );
    assert_eq!(listing["data"].as_array().unwrap().len(), 1);
    assert_eq!(listing["data"][0]["id"], thread);
    let receipt = json!({"state":"independent-checks-passed-owner-ui-report-required","threadId":thread,"turnHistory":turns,
        "identityPreserved":true,"claimsPreserved":true,"immutableTestsPassed":true,
        "requiredUsefulEditsPassed":true,"desktopInterruptionPassed":true,
        "phoneInterruption":{"status":"deferred-by-owner","executed":false},
        "phoneReconnect":"same-thread distinct edit and independent test passed"});
    std::fs::write(
        record_path().with_file_name("verification.json"),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
    eprintln!(
        "K09 independent checks passed; correlate with owner Desktop/phone actions and versions before acceptance"
    );
}
