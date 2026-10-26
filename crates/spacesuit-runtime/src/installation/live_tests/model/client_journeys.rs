//! TC-ACC-BACKEND-KUBERNETES-001: actual online Slack/native continuation.
//! The external browser adapter acts on the real Slack UI; RPC is observation only.
use super::*;
use controller_loss::{Client, TESTS, identity, witness};
use outages_slack::{completed, marker};
use spacesuit_core::configuration::Digest;
use spacesuit_core::host_control::AdmissionObservation;
use spacesuit_provider_kubernetes::{KubernetesRuntimeProvider, ObjectName};
use std::time::Instant;

fn phase(directory: &Path, name: &str, details: &Value) {
    std::fs::write(
        directory.join("phase.json"),
        serde_json::to_vec_pretty(&json!({"phase":name,"details":details})).unwrap(),
    )
    .unwrap();
    eprintln!("Client journey phase={name}");
}

fn observed(directory: &Path, name: &str) {
    let deadline = Instant::now() + Duration::from_secs(900);
    while !directory.join(name).is_file() {
        assert!(
            Instant::now() < deadline,
            "Actual client observation expired"
        );
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn checked(project: &Id, immutable: &[u8], path: &str, contents: &[u8]) {
    exec(project, &["sh", "/workspace/test_total.sh"], true);
    assert_eq!(
        exec(project, &["sha256sum", "/workspace/test_total.sh"], true),
        immutable
    );
    assert_eq!(exec(project, &["cat", path], true), contents);
}

#[test]
#[ignore = "requires the owned cell, dedicated Slack app and actual Chrome interaction"]
fn online_slack_and_native_continuation() {
    run_client_journey(false, false);
}

#[test]
#[ignore = "requires the owned cell, dedicated Slack app and actual Chrome interaction"]
fn slack_continues_after_hub_replacement() {
    run_client_journey(true, false);
}

#[test]
#[ignore = "requires the owned cell, dedicated Slack app and actual Chrome interaction"]
fn strong_slack_and_native_continue_after_hub_replacement() {
    run_client_journey(true, true);
}

fn run_client_journey(hub_only: bool, strong_mode: bool) {
    let directory = PathBuf::from(setting("SPACESUIT_WP026_CLIENT_CONTROL_DIRECTORY"));
    assert!(directory.is_dir());
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
    let retain = std::env::var("SPACESUIT_WP026_RETAIN_CLIENT_FIXTURE").as_deref() == Ok("1");
    let name = Id::new("wp026-client-acceptance").unwrap();
    let default = Id::new("wp026-client-default").unwrap();
    let strong = Id::new("wp026-client-strong").unwrap();
    let project = if strong_mode {
        strong.clone()
    } else {
        default.clone()
    };
    let store = OperationsStore::for_current_user().unwrap();
    for selected in [&default, &strong] {
        assert!(store.read_project_runtime(selected).unwrap().is_none());
    }
    assert!(load(&store, &name).unwrap().is_none());
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let mut installed = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), true));
        let fixture = installed.as_ref().unwrap();
        let mut channels = json!({});
        for (selected, mode) in [(&default, "default-allow"), (&strong, "default-deny")] {
            store
                .write_project_runtime(&fixture.runtime.bind_project(selected.clone()))
                .unwrap();
            let (configuration, _) = network::register_radio_configuration(
                fixture,
                selected,
                model_project_configuration(fixture, selected, mode),
            );
            channels[selected.as_str()] = configuration["radio"]["slack"]["channel_name"].clone();
        }
        let launch: Value = serde_json::from_slice(&command(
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
        ))
        .unwrap();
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
        std::fs::write(
            directory.join("acceptance-input.txt"),
            "acceptance_value=43\n",
        )
        .unwrap();
        let mut details = json!({"runtime":name,"project":project,"strongProject":strong,"channels":channels,
            "desktopSshHost":launch["desktopSshHost"],"initialInventory":original});
        phase(&directory, "baseline-in-slack", &details);
        observed(&directory, "baseline-visible");
        marker(&project, "/workspace/slack-baseline");
        checked(&project, &immutable, "/workspace/slack-baseline", b"");
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                project.as_str(),
                &Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        let admin =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let current = update::connection(&admin, &project, &environment);
        let admitted = controller_loss::api::inspect(&admin, &project, &environment);
        assert_eq!(admitted.observation, AdmissionObservation::Healthy);
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let before = identity(&mut provider, &current);
        let before_claims = claims(&fixture.deployment);
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            current.resources.clone(),
            current.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, "");
        let listing = client.request("thread/list", json!({"sourceKinds":[],"limit":10}));
        let threads = listing["data"].as_array().unwrap();
        assert_eq!(threads.len(), 1);
        let thread = threads[0]["id"].as_str().unwrap().to_owned();
        let mut history = completed(&mut client, &thread, &[]);
        details["threadId"] = json!(thread);
        details["environmentId"] = json!(environment);
        details["identity"] = before.clone();
        details["claims"] = json!(before_claims);
        details["focusedHubContinuation"] = json!(hub_only);
        if !hub_only {
            phase(&directory, "native-continuation", &details);
            let prompt = "Add comment '# native-client continuation' to total.sh; run sh test_total.sh; write native\\n to native-proof.";
            let prior_turns = history.clone();
            super::super::performance::continue_codex_console(
                &project,
                &thread,
                prompt,
                &mut || {
                    let turns = client.turns(&thread);
                    if turns.len() == prior_turns.len() {
                        return false;
                    }
                    assert_eq!(turns.len(), prior_turns.len() + 1);
                    assert_eq!(&turns[..prior_turns.len()], prior_turns.as_slice());
                    turns.last().unwrap()[1] == "completed"
                },
            );
            history = completed(&mut client, &thread, &history);
            checked(&project, &immutable, "/workspace/native-proof", b"native\n");
            assert!(
                String::from_utf8(exec(&project, &["cat", "/workspace/total.sh"], true))
                    .unwrap()
                    .contains("# native-client continuation")
            );
            assert_eq!(identity(&mut provider, &current), before);
            eprintln!(
                "Client journey: actual official native process continued Slack thread; independent test and identities passed"
            );

            phase(&directory, "steer-start-in-slack", &details);
            observed(&directory, "steer-start-visible");
            marker(&project, "/workspace/steer-started");
            let active = client.turns(&thread);
            assert_eq!(active.len(), history.len() + 1);
            assert_eq!(&active[..history.len()], history.as_slice());
            assert_eq!(active.last().unwrap()[1], "inProgress");
            phase(&directory, "steer-active-in-slack", &details);
            observed(&directory, "steer-submitted");
            exec(&project, &["touch", "/workspace/steer-release"], true);
            marker(&project, "/workspace/steer-proof");
            history = completed(&mut client, &thread, &history);
            checked(&project, &immutable, "/workspace/steer-proof", b"steered\n");
            eprintln!(
                "Client journey: actual Slack steer changed the same active turn and passed the independent test"
            );

            phase(&directory, "interrupt-start-in-slack", &details);
            observed(&directory, "interrupt-start-visible");
            marker(&project, "/workspace/interrupt-started");
            let active = client.turns(&thread);
            assert_eq!(active.len(), history.len() + 1);
            assert_eq!(&active[..history.len()], history.as_slice());
            assert_eq!(active.last().unwrap()[1], "inProgress");
            phase(&directory, "interrupt-active-in-slack", &details);
            observed(&directory, "interrupt-submitted");
            let deadline = Instant::now() + Duration::from_secs(120);
            loop {
                let turns = client.turns(&thread);
                assert_eq!(turns.len(), active.len());
                assert_eq!(&turns[..history.len()], history.as_slice());
                assert_eq!(turns.last().unwrap()[0], active.last().unwrap()[0]);
                if turns.last().unwrap()[1] == "interrupted" {
                    history = turns;
                    break;
                }
                assert_eq!(turns.last().unwrap()[1], "inProgress");
                assert!(
                    Instant::now() < deadline,
                    "Actual Slack interrupt did not finish"
                );
                std::thread::sleep(Duration::from_secs(1));
            }
            exec(
                &project,
                &["test", "!", "-e", "/workspace/interrupt-must-not-exist"],
                true,
            );
            eprintln!(
                "Client journey: actual Slack interrupt stopped the exact active turn; no later turn or sentinel write"
            );

            phase(&directory, "attachment-in-slack", &details);
            observed(&directory, "attachment-submitted");
            marker(&project, "/workspace/attachment-result");
            history = completed(&mut client, &thread, &history);
            checked(
                &project,
                &immutable,
                "/workspace/attachment-result",
                b"43\n",
            );
        }
        phase(&directory, "reconnect-in-slack", &details);
        observed(&directory, "reconnect-visible");
        assert_eq!(client.turns(&thread), history);
        assert_eq!(identity(&mut provider, &current), before);

        let controller = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("controller-0").unwrap(),
                &ObjectName::new("controller").unwrap(),
            )
            .unwrap();
        let hub = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("hub-0").unwrap(),
                &ObjectName::new("hub").unwrap(),
            )
            .unwrap();
        fixture
            .client
            .set_hub_running(&fixture.deployment, false)
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            let pod = kubectl(&[
                "get",
                "pod",
                "hub-0",
                "-n",
                fixture.deployment.system_namespace.name.as_str(),
                "--ignore-not-found",
            ]);
            if pod.is_null() {
                break;
            }
            assert_eq!(pod["metadata"]["uid"], hub.uid.as_str());
            assert!(
                Instant::now() < deadline,
                "Hub stop did not confirm absence"
            );
            std::thread::sleep(Duration::from_millis(250));
        }
        assert_eq!(
            witness(
                fixture,
                &current,
                "set -eu; sh /workspace/test_total.sh; test -f /workspace/slack-baseline; sha256sum /workspace/test_total.sh"
            ),
            immutable,
        );
        fixture
            .client
            .set_hub_running(&fixture.deployment, true)
            .unwrap();
        wait_ready(&fixture.client, &fixture.deployment).unwrap();
        let next_hub = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("hub-0").unwrap(),
                &ObjectName::new("hub").unwrap(),
            )
            .unwrap();
        assert_ne!(next_hub.uid, hub.uid);
        fixture
            .client
            .check_pod(&fixture.deployment, &controller)
            .unwrap();
        assert_eq!(claims(&fixture.deployment), before_claims);
        phase(&directory, "hub-recovery-in-slack", &details);
        observed(&directory, "hub-recovery-visible");
        // Observe only: a native launch here could repair the route under test.
        let deadline = Instant::now() + Duration::from_secs(240);
        while client.turns(&thread) == history {
            assert!(
                Instant::now() < deadline,
                "Slack did not continue after Hub replacement"
            );
            std::thread::sleep(Duration::from_secs(1));
        }
        history = completed(&mut client, &thread, &history);
        assert_eq!(
            witness(
                fixture,
                &current,
                "set -eu; sh /workspace/test_total.sh; sha256sum /workspace/test_total.sh"
            ),
            immutable,
        );
        assert_eq!(
            witness(fixture, &current, "cat /workspace/hub-recovery-proof"),
            b"recovered\n"
        );
        // Inspect before any native launch or exec can reconcile the environment.
        let rebound = controller_loss::api::inspect(&admin, &project, &environment);
        assert_eq!(rebound.observation, AdmissionObservation::Healthy);
        assert_eq!(
            rebound.context.plan_fingerprint,
            admitted.context.plan_fingerprint
        );
        assert_eq!(
            rebound.context.primary_container_identity_digest,
            admitted.context.primary_container_identity_digest
        );
        assert_eq!(
            rebound.binding.network_namespace_identity_digest,
            admitted.binding.network_namespace_identity_digest
        );
        assert_eq!(
            rebound.binding.admission_nonce_digest,
            admitted.binding.admission_nonce_digest
        );
        assert_eq!(
            rebound.binding.supervisor_identity_digest,
            admitted.binding.supervisor_identity_digest
        );
        assert_eq!(
            rebound.binding.gateway_identity_digest,
            admitted.binding.gateway_identity_digest
        );
        assert_eq!(
            rebound.binding.resolver_identity_digest,
            admitted.binding.resolver_identity_digest
        );
        assert_ne!(rebound.binding.binding_id, admitted.binding.binding_id);
        assert_ne!(rebound.binding.bound_at, admitted.binding.bound_at);
        let refreshed = update::connection(&admin, &project, &environment);
        let after = identity(&mut provider, &refreshed);
        let ingress = fixture.client.hub_ingress(&fixture.deployment).unwrap();
        assert!(
            ingress
                .iter()
                .all(|route| route.provider_handle.as_str() == next_hub.uid.as_str())
        );
        assert_eq!(
            after["network"]["bindings"]["privateControlIngress"],
            json!(ingress)
        );
        // Only the verified Hub binding and its derived digests may change.
        let mut expected = before.clone();
        expected["network"]["bindings"]["privateControlIngress"] =
            after["network"]["bindings"]["privateControlIngress"].clone();
        expected["program"] = after["program"].clone();
        expected["resources"] = after["resources"].clone();
        assert_eq!(after, expected);
        assert_eq!(claims(&fixture.deployment), before_claims);
        for applied in [true, false] {
            let mut arguments = vec!["exec", "--registered-project", project.as_str()];
            if applied {
                arguments.push("--use-applied-config");
            }
            arguments.extend(["--", "true"]);
            command(&setting("SPACESUIT_K8S_TEST_CLI"), &arguments, true);
        }
        phase(&directory, "native-after-hub", &details);
        let prior_turns = history.clone();
        super::super::performance::continue_codex_console(
            &project,
            &thread,
            "Add '# native-after-hub' to total.sh; run sh test_total.sh; write ok\\n to native-hub.",
            &mut || {
                let turns = client.turns(&thread);
                if turns.len() == prior_turns.len() {
                    return false;
                }
                assert_eq!(turns.len(), prior_turns.len() + 1);
                assert_eq!(&turns[..prior_turns.len()], prior_turns.as_slice());
                turns.last().unwrap()[1] == "completed"
            },
        );
        history = completed(&mut client, &thread, &history);
        checked(&project, &immutable, "/workspace/native-hub", b"ok\n");
        assert!(
            String::from_utf8(exec(&project, &["cat", "/workspace/total.sh"], true))
                .unwrap()
                .contains("# native-after-hub")
        );
        let after_native = update::connection(&admin, &project, &environment);
        assert_eq!(identity(&mut provider, &after_native), after);
        assert_eq!(claims(&fixture.deployment), before_claims);
        details["identityAfterHub"] = after;
        details["admissionAfterHub"] = json!({"observation":rebound.observation,
            "bindingId":rebound.binding.binding_id,"boundAt":rebound.binding.bound_at,
            "nativeAppliedAndNormalExec":true,"nativeUsefulTurn":true});
        details["turnHistory"] = json!(history);
        details["immutableTestSha256"] = json!(Digest::of_text(TESTS));
        details["retainedForManual"] = json!(retain);
        if strong_mode {
            let session =
                spacesuit_core::environment::EnvironmentInstanceId::new("slack-fresh").unwrap();
            let fresh_environment = Id::new(
                spacesuit_core::environment::derive_environment_id(project.as_str(), &session)
                    .unwrap(),
            )
            .unwrap();
            details["freshSession"] = json!(session);
            phase(&directory, "fresh-in-slack", &details);
            observed(&directory, "fresh-visible");
            let fresh_admission =
                controller_loss::api::inspect(&admin, &project, &fresh_environment);
            assert_eq!(fresh_admission.observation, AdmissionObservation::Healthy);
            assert_ne!(
                fresh_admission.binding.admission_nonce_digest,
                rebound.binding.admission_nonce_digest
            );
            let fresh = update::connection(&admin, &project, &fresh_environment);
            assert_eq!(
                fresh.resources.physical().unwrap().security.mode,
                spacesuit_provider_kubernetes::PrivilegeMode::Strong
            );
            witness(fixture, &fresh, TESTS);
            assert_eq!(
                witness(fixture, &fresh, "cat /workspace/slack-fresh-proof"),
                b"fresh\n"
            );
            witness(
                fixture,
                &fresh,
                "set -eu; test \"$(id -u)\" = 1000; awk '/^Cap(Inh|Prm|Eff|Bnd|Amb):/ {if ($2 != \"0000000000000000\") exit 1; caps++} /^NoNewPrivs:/ {if ($2 != 1) exit 1; nnp++} END {if (caps != 5 || nnp != 1) exit 1}' /proc/self/status; awk 'NR == 1 {if ($2 == 0) exit 1}' /proc/self/uid_map; ! sudo -n id -u >/dev/null 2>&1",
            );
            let fresh_tunnel = crate::RemoteTunnel::start(
                provider.clone(),
                fresh.resources.clone(),
                fresh.process.clone(),
                std::env::current_dir().unwrap(),
            )
            .unwrap();
            let mut fresh_client = Client::connect(&fresh_tunnel, "");
            let listing = fresh_client.request("thread/list", json!({"sourceKinds":[],"limit":10}));
            let threads = listing["data"].as_array().unwrap();
            assert_eq!(threads.len(), 1);
            let fresh_thread = threads[0]["id"].as_str().unwrap();
            assert_ne!(fresh_thread, thread);
            assert_eq!(completed(&mut fresh_client, fresh_thread, &[]).len(), 1);
            assert_eq!(
                identity(&mut provider, &after_native),
                details["identityAfterHub"]
            );
            assert_eq!(
                witness(
                    fixture,
                    &after_native,
                    "set -eu; sh /workspace/test_total.sh; sha256sum /workspace/test_total.sh"
                ),
                immutable
            );
            let current_claims = claims(&fixture.deployment);
            assert!(
                before_claims
                    .iter()
                    .all(|claim| current_claims.contains(claim))
            );
            details["slackFresh"] = json!({"environmentId":fresh_environment,"threadId":fresh_thread,
                "admission":fresh_admission.observation,"independentSumCases":true,
                "nonRootZeroCapabilities":true,"originalWorkAndClaimsPreserved":true});
            eprintln!(
                "Client journey: actual Slack Fresh created independent strong work and passed sum and authority checks"
            );
        }
        std::fs::write(
            directory.join("handoff.json"),
            serde_json::to_vec_pretty(&details).unwrap(),
        )
        .unwrap();
        phase(&directory, "online-observations-complete", &details);
        observed(&directory, "final-visible");
        eprintln!(
            "Client journey: online observations passed; Desktop and designated owner-manual observations remain separate"
        );
    }));
    if result.is_ok() && retain {
        eprintln!(
            "Client journey: exact owned fixture deliberately retained for owner checks; cleanup and full-case acceptance pending"
        );
        return;
    }
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
        }
    }));
    assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
    assert!(load(&store, &name).unwrap().is_none());
    for selected in [&default, &strong] {
        assert!(store.read_project_runtime(selected).unwrap().is_none());
    }
    assert_profiles_removed(&original);
    assert!(removed.is_ok(), "Client fixture public removal failed");
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}
