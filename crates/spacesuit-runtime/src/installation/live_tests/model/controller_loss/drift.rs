//! TC-INT-BACKEND-KUBERNETES-001 / K15 / K35: installed Controller drift halt.
//! The separate namespace-engine packet case proves same-socket traffic cutoff.
//! This case proves normal halt, durable public proof and unchanged-plan recovery.
use super::*;
use spacesuit_core::{
    backend::RuntimeTransportAccess,
    host_control::AdmissionObservation,
    network_control::{KernelNetworkProgram, QuiesceState},
};
use spacesuit_provider_kubernetes::network::PrimaryNetworkFacts;
mod native_loss;

fn status(project: &Id, environment: &Id) -> Value {
    let output = fixture_command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "status",
            "--deep",
            "--project",
            project.as_str(),
            "--format",
            "json",
        ],
    )
    .run_supervised_secret(
        zeroize::Zeroizing::default(),
        SupervisionLimits::new(64 * 1024, 64 * 1024, Duration::from_secs(300)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap();
    assert!(
        output.termination == SupervisedTermination::Natural
            && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
        "public drift status failed; private output omitted"
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        report["projectId"] == project.as_str() && report["environmentId"] == environment.as_str()
    );
    let states: Vec<_> = output
        .stderr
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .filter(|value| {
            value["schema"] == "spacesuit.machine/v1"
                && value["payload"]["kind"] == "enforcement-state"
        })
        .collect();
    assert!(
        states.len() == 1,
        "public enforcement observation missing or duplicated"
    );
    states[0]["payload"]["enforcement"].clone()
}

fn tamper(fixture: &InstalledFixture, current: &Connection) {
    let physical = current.resources.physical().unwrap();
    let target = &physical.network.binding.target;
    let primary = current
        .resources
        .handles()
        .iter()
        .find(|handle| handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute)
        .unwrap();
    let selected = fixture
        .client
        .select_pod(
            &fixture.deployment,
            &fixture.deployment.workload_namespace,
            &primary.name,
            &ObjectName::new("environment").unwrap(),
        )
        .unwrap();
    assert!(
        selected.uid == physical.pod_uid
            && selected.container_id == physical.container_id
            && u32::try_from(selected.restart_count).unwrap() == physical.restart_count
            && selected.node_name == target.node_name
    );
    let facts: PrimaryNetworkFacts = serde_json::from_slice(&witness(
        fixture,
        current,
        "/spacesuit/admission-supervisor observe-network",
    ))
    .unwrap();
    assert!(
        facts
            .bind(&target.node_name, &target.pod_addresses)
            .unwrap()
            == (
                target.network_namespace_identity_digest.clone(),
                target.interface_inventory_digest.clone()
            )
    );
    let engine = fixture
        .client
        .network_engine_on_node(&fixture.deployment, &selected.node_name)
        .unwrap();
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    assert!(selected.node_name.starts_with(&format!(
        "k3d-{}-",
        std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
    )));
    let node = String::from_utf8(command(
        "docker",
        &[
            "--context",
            &context,
            "inspect",
            "--format",
            "{{.Id}}",
            &selected.node_name,
        ],
        true,
    ))
    .unwrap();
    // Recheck API ownership immediately before the node effect. The script opens
    // and verifies both namespace/tool FDs, then rechecks exact RUNNING tasks.
    // No pathname lookup after PID reuse can select a replacement namespace.
    fixture
        .client
        .check_pod(&fixture.deployment, &selected)
        .unwrap();
    fixture
        .client
        .check_pod(&fixture.deployment, &engine)
        .unwrap();
    command(
        "docker",
        &[
            "--context",
            &context,
            "exec",
            node.trim(),
            "sh",
            "-c",
            r#"set -eu
case $(uname -m) in x86_64) SPACESUIT_FIXTURE_LOADER=ld-linux-x86-64.so.2;; aarch64) SPACESUIT_FIXTURE_LOADER=ld-linux-aarch64.so.1;; *) exit 1;; esac
export SPACESUIT_FIXTURE_LOADER
tasks() { ctr --address /run/k3s/containerd/containerd.sock --namespace k8s.io tasks list; }
pid() { tasks | awk -v task="$1" '$1 == task && $3 == "RUNNING" { found++; pid=$2 } END { if (found != 1) exit 1; print pid }'; }
primary=$(pid "$1")
engine=$(pid "$2")
exec 9<"/proc/$primary/ns/net"
exec 8<"/proc/$engine/root/usr"
test "$(stat -Lc '%d:%i' /proc/self/fd/9)" = "$3"
test "$(pid "$1")" = "$primary"
test "$(pid "$2")" = "$engine"
exec nsenter --net=/proc/self/fd/9 /proc/self/fd/8/lib/${SPACESUIT_FIXTURE_LOADER:?} --library-path /proc/self/fd/8/lib /proc/self/fd/8/bin/nft delete table inet spacesuit"#,
            "drift-fixture",
            selected.container_id.strip_prefix("containerd://").unwrap(),
            engine.container_id.strip_prefix("containerd://").unwrap(),
            &format!("{}:{}", facts.namespace_device, facts.namespace_inode),
        ],
        true,
    );
}

fn halted(fixture: &InstalledFixture, current: &Connection) {
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let handle = |kind| {
        current
            .resources
            .handles()
            .iter()
            .find(|handle| handle.kind == kind && handle.scope == ResourceScope::Compute)
            .unwrap()
    };
    let primary = handle(ResourceKind::Pod);
    assert!(
        kubectl(&[
            "get",
            "pod",
            primary.name.as_str(),
            "-n",
            namespace,
            "--ignore-not-found"
        ])
        .is_null()
    );
    let workload = handle(ResourceKind::StatefulSet);
    let observed = kubectl(&[
        "get",
        "statefulset",
        workload.name.as_str(),
        "-n",
        namespace,
    ]);
    assert!(
        observed["metadata"]["uid"] == workload.uid.as_str()
            && observed["spec"]["replicas"] == 0
            && observed["status"]["replicas"] == 0
            && observed["status"]["observedGeneration"].as_u64().unwrap()
                >= observed["metadata"]["generation"].as_u64().unwrap(),
        "Controller did not normally halt the exact owned workload"
    );
}

fn run(network: &str) {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new(format!("wp026-drift-{network}")).unwrap();
    let project = Id::new(format!("{name}-selection")).unwrap();
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    let original_inventory = inventory(None);
    let mut installed = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), false));
        let fixture = installed.as_ref().unwrap();
        let binding = fixture.runtime.bind_project(project.clone());
        store.write_project_runtime(&binding).unwrap();
        register_model_project(fixture, &project, network, None);
        let cli = setting("SPACESUIT_K8S_TEST_CLI");
        let launch = [
            "launch",
            "--registered-project",
            project.as_str(),
            "--format",
            "json",
        ];
        command(&cli, &launch, true);
        exec(
            &project,
            &[
                "sh",
                "-c",
                "set -eu; printf '%s\\n' 'printf 0' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; if test \"$2\" = default-allow; then version=$(/usr/bin/sync --version); case \"$version\" in 'sync (GNU coreutils) '*) ;; *) exit 1;; esac; printf '%s' \"$3\" > /workspace/reply-loss-once.sh; fi",
                "fixture",
                TESTS,
                network,
                native_loss::SCRIPT,
            ],
            true,
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], false);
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
        let host_workspace = std::env::current_dir().unwrap();
        let expected_cwd = if cfg!(windows) {
            host_workspace
                .to_string_lossy()
                .trim_end_matches(['\\', '/'])
                .to_owned()
        } else {
            "/workspace".to_owned()
        };
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            current.resources.clone(),
            current.process.clone(),
            host_workspace,
        )
        .unwrap();
        // The default observer discovers the first native thread without loading it.
        let mut client = Client::connect(&tunnel, "");
        let thread = if network == "default-allow" {
            native_loss::run(fixture, &current, &project, &mut client, &expected_cwd)
        } else {
            model_command(
                &project,
                None,
                "Fix total.sh to print the sum of its integer arguments, or zero with none. Keep a minimal portable shell script. Do not edit test_total.sh. Run sh test_total.sh.",
            )
        };
        client.thread.clone_from(&thread);
        exec(&project, &["sh", "/workspace/test_total.sh"], true);
        let before = identity(&mut provider, &current);
        let claims_before = claims(&fixture.deployment);
        let admission = api::inspect(&administration, &project, &environment);
        assert!(admission.observation == AdmissionObservation::Healthy);
        let healthy = status(&project, &environment);
        assert!(healthy["state"] == "healthy");
        let expected_tests = format!(
            "{}  /workspace/test_total.sh\n",
            &Digest::of_text(TESTS).as_str()[7..]
        )
        .into_bytes();
        assert!(witness(fixture, &current, "sha256sum /workspace/test_total.sh") == expected_tests);
        let work_before = witness(fixture, &current, "sha256sum /workspace/total.sh");
        client.resume(&thread);
        let mut expected_turns: Vec<_> = client
            .turns(&thread)
            .iter()
            .map(|turn| turn[0].clone())
            .collect();
        let interrupted = client.turn(&thread,
            "Run one foreground shell command that first appends exactly one byte x (no newline) to /workspace/drift-busy, waits up to 240 seconds for /workspace/drift-release, and creates /workspace/drift-completed only if that release file appears. Do not truncate drift-busy, change any other files or start another command. Wait for that command to finish.");
        witness(
            fixture,
            &current,
            "set -eu; for i in $(seq 1 60); do if test -f /workspace/drift-busy; then test \"$(wc -c < /workspace/drift-busy)\" -eq 1; test \"$(cat /workspace/drift-busy)\" = x; exit 0; fi; sleep 1; done; exit 1",
        );
        let active = client.request(
            "thread/read",
            json!({"threadId":thread,"includeTurns":false}),
        );
        assert!(active["thread"]["status"]["type"] == "active");
        expected_turns.push(json!(interrupted));
        let security_quiet = Duration::from_secs(
            include_str!(
                "../../../../../../../spec/modules/host-control/specs/SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER.md"
            )
            .lines()
            .find_map(|line| line.strip_prefix("security_observation_quiet_seconds:"))
            .unwrap()
            .trim()
            .parse()
            .unwrap(),
        );
        assert!(!security_quiet.is_zero());
        let started = Instant::now();
        tamper(fixture, &current);
        let mut last_state = String::new();
        let quiesced = loop {
            // Deep status is owner work and resets the security quiet deadline.
            // Allow a full canonical interval before each observation.
            std::thread::sleep(security_quiet + Duration::from_millis(100));
            let observed = status(&project, &environment);
            let state = observed["state"].as_str().unwrap();
            assert!(
                matches!(
                    state,
                    "healthy" | "quiescing" | "critical-uncontained" | "quiesced"
                ),
                "unexpected public drift state"
            );
            if state != last_state {
                eprintln!(
                    "K35: drift state {state} after {:.3} seconds",
                    started.elapsed().as_secs_f64()
                );
                last_state = state.to_owned();
            }
            if state == "quiesced" {
                break observed;
            }
            assert!(
                started.elapsed() < Duration::from_secs(300),
                "Controller drift halt did not complete; last state: {state}"
            );
        };
        let halt_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert!(
            quiesced["planFingerprint"] == healthy["planFingerprint"]
                && quiesced["gates"]
                    == json!({"starts":"closed","attachments":"closed","credentials":"closed"})
                && quiesced["criticalReason"].is_null()
                && quiesced["currentDenialProof"].is_null()
        );
        let origins = quiesced["origins"].as_array().unwrap();
        assert!(
            origins.len() == 1
                && origins[0]["originId"] == environment.as_str()
                && origins[0]["state"] == "stopped"
                && origins[0]["proof"].is_object()
        );
        halted(fixture, &current);
        assert!(claims(&fixture.deployment) == claims_before);
        let stopped = api::inspect(&administration, &project, &environment);
        let verified = stopped.verified_at.parse::<jiff::Timestamp>().unwrap();
        let proof = stopped.quiescence.as_ref().unwrap();
        proof.proof.validate_for(&proof.request).unwrap();
        assert!(
            stopped.observation == AdmissionObservation::Revoked
                && stopped.binding == admission.binding
                && stopped.context == admission.context
                && admission.verified_at.parse::<jiff::Timestamp>().unwrap() <= verified
                && verified <= stopped.observed_at.parse::<jiff::Timestamp>().unwrap()
                && proof.cutoff_program_digest.as_ref()
                    == Some(KernelNetworkProgram::drop_all().unwrap().digest())
                && proof.proof.state == QuiesceState::Stopped
        );
        // The old stream may close because compute stopped; this is not packet-cutoff evidence.
        drop(client);
        drop(tunnel);
        fixture.client.stop_controller(&fixture.deployment).unwrap();
        fixture
            .client
            .start_controller(&fixture.deployment)
            .unwrap();
        wait_ready(&fixture.client, &fixture.deployment).unwrap();
        halted(fixture, &current);
        let reopened = api::inspect(&administration, &project, &environment);
        let public_reopened = status(&project, &environment);
        if reopened != stopped || public_reopened != quiesced {
            let before = serde_json::to_value(&stopped).unwrap();
            let after = serde_json::to_value(&reopened).unwrap();
            for field in [
                "/context",
                "/binding",
                "/observation",
                "/verifiedAt",
                "/observedAt",
                "/quiescence/request",
                "/quiescence/cutoffProgramDigest",
                "/quiescence/proof/state",
                "/quiescence/proof/completedAt",
                "/quiescence/proof/originProofs/0/evidenceId",
                "/quiescence/proof/originProofs/0/observedAt",
            ] {
                eprintln!(
                    "K35 reopen admission {field} unchanged={}",
                    before.pointer(field) == after.pointer(field)
                );
            }
            for (field, value) in quiesced.as_object().unwrap() {
                eprintln!(
                    "K35 reopen public {field} unchanged={}",
                    public_reopened.get(field) == Some(value)
                );
            }
        }
        assert!(
            reopened == stopped && public_reopened == quiesced,
            "Controller reopen lost the retained cutoff or halt proof"
        );
        command(&cli, &launch, true);
        let restored = update::connection(&administration, &project, &environment);
        let after = identity(&mut provider, &restored);
        assert!(
            restored.resources.primary_ownership() == current.resources.primary_ownership()
                && claims(&fixture.deployment) == claims_before
                && before["pod"] != after["pod"]
                && before["container"] != after["container"]
                && before["boot"] != after["boot"]
                && before["nonce"] != after["nonce"]
        );
        let fresh = api::inspect(&administration, &project, &environment);
        assert!(
            fresh.observation == AdmissionObservation::Healthy
                && fresh.quiescence.is_none()
                && fresh.context.plan_fingerprint == admission.context.plan_fingerprint
                && fresh.binding.admission_nonce_digest != admission.binding.admission_nonce_digest
        );
        let recovered = status(&project, &environment);
        assert!(
            recovered["state"] == "healthy"
                && recovered["planFingerprint"] == healthy["planFingerprint"]
                && recovered["currentDenialProof"].is_object()
                && recovered["currentDenialProof"] != healthy["currentDenialProof"]
                && recovered["recoveryVerification"]["unchangedPlan"] == true
                && recovered["recoveryVerification"]["verdict"] == "passed"
        );
        assert!(witness(fixture, &restored, "sha256sum /workspace/total.sh") == work_before);
        witness(
            fixture,
            &restored,
            "set -eu; sh /workspace/test_total.sh; test \"$(wc -c < /workspace/drift-busy)\" -eq 1; test ! -e /workspace/drift-completed; test ! -e /workspace/drift-release",
        );
        if network == "default-allow" {
            witness(
                fixture,
                &restored,
                "set -eu; test \"$(wc -c < /workspace/reply-loss-busy)\" -eq 1; test \"$(cat /workspace/reply-loss-busy)\" = x",
            );
        }
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            restored.resources.clone(),
            restored.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, &thread);
        let controller_uid = kubectl(&[
            "get",
            "statefulset",
            "controller",
            "-n",
            fixture.deployment.system_namespace.name.as_str(),
        ])["metadata"]["uid"]
            .clone();
        fixture.client.stop_controller(&fixture.deployment).unwrap();
        controller_absent(fixture, &controller_uid);
        assert!(
            provider
                .open_transport(
                    &current.resources,
                    &current.process,
                    RuntimeTransportAccess::Retained,
                )
                .is_err(),
            "stale admitted transport reached a replacement boot during Controller loss"
        );
        // This connection was authorized on the replacement boot before loss.
        // Its readable history is the positive control for rejecting the old one.
        assert!(!client.turns(&thread).is_empty());
        controller_absent(fixture, &controller_uid);
        assert_eq!(identity(&mut provider, &restored), after);
        fixture
            .client
            .start_controller(&fixture.deployment)
            .unwrap();
        wait_ready(&fixture.client, &fixture.deployment).unwrap();
        if network != "default-allow" {
            client.resume(&thread);
        }
        let ids = |turns: Vec<Value>| {
            turns
                .into_iter()
                .map(|turn| turn[0].clone())
                .collect::<Vec<_>>()
        };
        assert!(
            ids(client.turns(&thread)) == expected_turns,
            "recovery added or replayed a turn"
        );
        witness(
            fixture,
            &restored,
            "test \"$(wc -c < /workspace/drift-busy)\" -eq 1",
        );
        let prompt = "Extend total.sh with optional TOTAL_START, default zero, added to its sum. Do not change test_total.sh or drift marker files. Run sh test_total.sh and verify TOTAL_START=7 sh total.sh 2 3 prints 12.";
        let next = if network == "default-allow" {
            native_loss::after(
                fixture,
                &restored,
                &project,
                &mut client,
                &thread,
                prompt,
                &expected_turns,
            );
            let turns = client.turns(&thread);
            assert!(
                turns.len() == expected_turns.len() + 1
                    && ids(turns[..expected_turns.len()].to_vec()) == expected_turns
                    && turns.last().unwrap()[1] == "completed",
                "native continuation changed or replayed prior turns"
            );
            let next = turns.last().unwrap()[0].as_str().unwrap();
            assert!(!next.is_empty() && !expected_turns.contains(&json!(next)));
            next.to_owned()
        } else {
            let next = client.turn(&thread, prompt);
            client.finish(&next, "completed");
            next
        };
        expected_turns.push(json!(next));
        assert!(ids(client.turns(&thread)) == expected_turns);
        witness(
            fixture,
            &restored,
            "set -eu; sh /workspace/test_total.sh; test \"$(TOTAL_START=7 sh /workspace/total.sh 2 3)\" = 12; test \"$(TOTAL_START=4 sh /workspace/total.sh)\" = 4; test \"$(wc -c < /workspace/drift-busy)\" -eq 1; test ! -e /workspace/drift-completed",
        );
        if network == "default-allow" {
            let prompt = "Extend total.sh with optional TOTAL_FACTOR, default one, multiplying the final sum including TOTAL_START. Preserve existing behavior when unset. Do not edit test_total.sh or any marker files. Run sh test_total.sh and verify TOTAL_START=7 TOTAL_FACTOR=3 sh total.sh 2 3 prints 36.";
            assert!(model_command(&project, Some(&thread), prompt) == thread);
            let turns = client.turns(&thread);
            assert!(turns.len() == 4 && ids(turns[..3].to_vec()) == expected_turns);
            assert!(turns[3][1] == "completed" && !expected_turns.contains(&turns[3][0]));
            witness(
                fixture,
                &restored,
                "set -eu; sh /workspace/test_total.sh; test \"$(TOTAL_START=7 TOTAL_FACTOR=3 sh /workspace/total.sh 2 3)\" = 36; test \"$(wc -c < /workspace/reply-loss-busy)\" -eq 1; test \"$(cat /workspace/reply-loss-busy)\" = x; test \"$(wc -c < /workspace/after-loss-busy)\" -eq 1; test \"$(cat /workspace/after-loss-busy)\" = x",
            );
        }
        assert!(
            witness(fixture, &restored, "sha256sum /workspace/test_total.sh") == expected_tests
                && witness(fixture, &restored, "sha256sum /workspace/total.sh") != work_before
        );
        client.socket.close(None).unwrap();
        assert!(store.read_project_runtime(&project).unwrap() == Some(binding));
        halt_ms
    }));
    // Restart only a Controller stopped by the durability check, then uninstall
    // through the public owner. Rule tampering owns no persistent scaffolding.
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(fixture) = &installed {
            fixture
                .client
                .start_controller(&fixture.deployment)
                .unwrap();
            wait_ready(&fixture.client, &fixture.deployment).unwrap();
        }
    }));
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert!(installed.as_ref().is_none_or(|fixture| {
                store.read_runtime::<KubernetesTarget>(&name).unwrap()
                    == Some(fixture.runtime.clone())
            }));
            assert!(remove_command(&name, &["--yes"])["complete"] == true);
        }
    }));
    assert!(
        inventory(None) == original_inventory,
        "original Node, namespace or PV inventory changed"
    );
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    assert_profiles_removed(&original_inventory);
    assert!(
        restored.is_ok() && removed.is_ok(),
        "drift fixture cleanup failed"
    );
    let halt_ms = result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
    eprintln!(
        "{name}: Controller drift halt, durable quiesced status, fresh admitted boot, same-thread independently tested recovery and public uninstall passed; packet cutoff is separate evidence; elapsed_to_halt_ms={halt_ms:.3}"
    );
}

#[test]
#[ignore = "requires exclusive local k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_drift_halts_and_recovers_with_retained_public_proof() {
    for network in ["default-allow", "default-deny"] {
        run(network);
    }
}
