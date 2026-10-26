//! K11/K23/K33 subset: strong work, next-start package activation and Pod replacement.
use super::*;
use spacesuit_core::{backend::RuntimeResources, configuration::Digest};
use spacesuit_provider_kubernetes::KubernetesRuntimeProvider;
use std::time::Instant;

const TEST_SCRIPT: &str = "set -eu\ntest \"$(sh total.sh 2 3)\" = 5\ntest \"$(sh total.sh)\" = 0\ntest \"$(sh total.sh -4 7 1)\" = 4\n";
const FIRST_ATTRIBUTION: &str = "Fixture First <first@example.invalid>";
const NEXT_ATTRIBUTION: &str = "Fixture Next <next@example.invalid>";

fn restart(project: &Id) {
    let cli = setting("SPACESUIT_K8S_TEST_CLI");
    command(
        &cli,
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
    command(
        &cli,
        &[
            "launch",
            "--registered-project",
            project.as_str(),
            "--format",
            "json",
        ],
        true,
    );
}

fn verify_requirements(fixture: &InstalledFixture, attribution: Option<&str>) -> Vec<u8> {
    // Observe the running Pod directly: public exec ensures launch and would
    // apply newly registered configuration before the next-start assertion.
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let pods = kubectl(&[
        "get",
        "pods",
        "-n",
        namespace,
        "-l",
        "spacesuit.dev/scope=compute",
    ]);
    let pods = pods["items"].as_array().unwrap();
    assert_eq!(pods.len(), 1);
    let pod = pods[0]["metadata"]["name"].as_str().unwrap();
    let uid = &pods[0]["metadata"]["uid"];
    let script = if attribution.is_some() {
        "set -eu; target=/etc/codex/requirements.toml; test -f \"$target\"; test ! -L \"$target\"; test \"$(stat -c %u:%g:%a \"$target\")\" = 0:1000:444; grep -F -- \"Co-authored-by: $1\" \"$target\" >/dev/null; ! sh -c 'printf changed >> /etc/codex/requirements.toml' 2>/dev/null; sha256sum \"$target\""
    } else {
        "test ! -e /etc/codex/requirements.toml && test ! -L /etc/codex/requirements.toml"
    };
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let output = command(
        "kubectl",
        &[
            "--context",
            &context,
            "--namespace",
            namespace,
            "exec",
            pod,
            "--container",
            "environment",
            "--",
            "/bin/sh",
            "-c",
            script,
            "verify-requirements",
            attribution.unwrap_or(""),
        ],
        true,
    );
    let after = kubectl(&["get", "pod", pod, "-n", namespace]);
    assert_eq!(&after["metadata"]["uid"], uid);
    output
}

fn verify_authority(project: &Id) {
    exec(
        project,
        &[
            "/bin/sh",
            "-c",
            "set -eu; test \"$(id -u)\" = 1000; awk '/^Cap(Inh|Prm|Eff|Bnd|Amb):/ {if ($2 != \"0000000000000000\") exit 1; caps++} /^NoNewPrivs:/ {if ($2 != 1) exit 1; nnp++} END {if (caps != 5 || nnp != 1) exit 1}' /proc/self/status; awk 'NR == 1 {if ($2 == 0) exit 1}' /proc/self/uid_map; ! sudo -n id -u >/dev/null 2>&1; ! touch /etc/strong-write-check 2>/dev/null",
        ],
        true,
    );
}

#[test]
#[ignore = "requires idle local k3d, imported pins, public CLI and explicitly selected signed-in Codex authentication"]
fn registered_strong_model_work_continues_after_next_start_update() {
    let expected_release = setting("SPACESUIT_K8S_CODEX_RELEASE");
    let expected_digest = Digest::try_from(setting("SPACESUIT_K8S_CODEX_PACKAGE_DIGEST")).unwrap();
    let fixture = installed_fixture("wp026-strong-model", false);
    let project = fixture
        .runtime
        .bind_project(Id::new("wp026-strong-selection").unwrap());
    assert!(
        fixture
            .store
            .read_project_runtime(&project.project_id)
            .unwrap()
            .is_none()
    );
    fixture.store.write_project_runtime(&project).unwrap();
    let project = &project.project_id;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let principal = format!(
            "system:serviceaccount:{}:controller",
            fixture.deployment.system_namespace.name.as_str()
        );
        let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
        for namespace in [
            &fixture.deployment.workload_namespace,
            &fixture.deployment.system_namespace,
            &fixture.deployment.network_engine.namespace,
        ] {
            command(
                "kubectl",
                &[
                    "--context",
                    &context,
                    "--as",
                    &principal,
                    "--namespace",
                    namespace.name.as_str(),
                    "get",
                    "endpointslices.discovery.k8s.io",
                    "--output",
                    "name",
                ],
                namespace == &fixture.deployment.workload_namespace,
            );
        }
        command(
            "kubectl",
            &[
                "--context",
                &context,
                "--as",
                &principal,
                "--namespace",
                fixture.deployment.workload_namespace.name.as_str(),
                "auth",
                "can-i",
                "patch",
                "endpointslices.discovery.k8s.io",
            ],
            false,
        );
        let prepared = register_model_project(&fixture, project, "default-deny", None);
        let cli = setting("SPACESUIT_K8S_TEST_CLI");
        command(
            &cli,
            &[
                "launch",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        verify_authority(project);
        verify_requirements(&fixture, None);
        exec(
            project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; printf '%s\n' 'printf \"%s\\n\" \"${1:-0}\"' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; git -C /workspace add total.sh test_total.sh; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture",
                "create-fixture",
                TEST_SCRIPT,
            ],
            true,
        );
        exec(project, &["/bin/sh", "/workspace/test_total.sh"], false);
        let tests_digest = exec(project, &["sha256sum", "/workspace/test_total.sh"], true);
        let thread = model_command(
            project,
            None,
            "Fix total.sh to print the sum of all integer arguments, or zero with no arguments. Keep it a minimal portable shell script. Do not edit test_total.sh. Run sh test_total.sh.",
        );
        exec(project, &["/bin/sh", "/workspace/test_total.sh"], true);
        assert_eq!(
            exec(project, &["sha256sum", "/workspace/test_total.sh"], true),
            tests_digest
        );
        let first_change = exec(project, &["sha256sum", "/workspace/total.sh"], true);
        eprintln!(
            "strong model: actual non-root process has zero capabilities and no escalation; public forced-bypass task made an independently verified edit"
        );

        // First configured use must validate the original image even though
        // this environment has already completed its ordinary seed.
        let retained_claims = claims(&fixture.deployment);
        register_model_project(&fixture, project, "default-deny", Some(FIRST_ATTRIBUTION));
        verify_requirements(&fixture, None);
        restart(project);
        let requirements_digest = verify_requirements(&fixture, Some(FIRST_ATTRIBUTION));
        verify_authority(project);
        assert_eq!(claims(&fixture.deployment), retained_claims);
        assert_eq!(
            exec(project, &["sha256sum", "/workspace/total.sh"], true),
            first_change
        );
        exec(project, &["/bin/sh", "/workspace/test_total.sh"], true);
        eprintln!(
            "strong requirements: first configured use on retained storage is root-owned and non-writable; prior work and claims preserved"
        );

        let administration =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                project.as_str(),
                &Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        let before = update::connection(&administration, project, &environment);
        assert!(before.resources.defers_runtime_activation());
        assert_eq!(
            spacesuit_core::codex::is_newer(&expected_release, &before.runtime.release),
            Some(true)
        );
        let before_claims = claims(&fixture.deployment);
        command(
            &cli,
            &[
                "codex",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
                "update",
            ],
            true,
        );
        exec(
            project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; for attempt in $(seq 1 180); do if test -f /opt/spacesuit/.codex-staged.tar.gz; then test \"$(sha256sum /opt/spacesuit/.codex-staged.tar.gz | cut -d' ' -f1)\" = \"$1\"; exit 0; fi; sleep 1; done; exit 1",
                "wait-for-staging",
                &expected_digest.as_str()[7..],
            ],
            true,
        );
        let ControllerAdminResponse::CodexUpdateStatus { status } = administration
            .controller_admin(&ControllerAdminRequest::CodexUpdateStatus {
                project_id: project.clone(),
                environment_id: environment.clone(),
            })
            .unwrap()
        else {
            panic!("Controller update status unavailable")
        };
        assert_eq!(status.phase, crate::CodexUpdatePhase::Deferred);
        assert_eq!(
            status.current_release.as_deref(),
            Some(before.runtime.release.as_str())
        );
        assert_eq!(
            status.available_release.as_deref(),
            Some(expected_release.as_str())
        );
        let staged = update::connection(&administration, project, &environment);
        assert_eq!(staged.process, before.process);
        assert_eq!(staged.runtime, before.runtime);
        eprintln!(
            "strong model: exact official archive staged durably; running process and release unchanged with deferred status"
        );

        let started = Instant::now();
        restart(project);
        let after = update::connection(&administration, project, &environment);
        assert_eq!(
            after.resources.primary_ownership(),
            before.resources.primary_ownership()
        );
        assert_ne!(
            after.resources.compute_instance_id(),
            before.resources.compute_instance_id()
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        assert_eq!(after.process.runtime_digest, expected_digest);
        assert_eq!(after.runtime.release, expected_release);
        verify_authority(project);
        assert_eq!(
            verify_requirements(&fixture, Some(FIRST_ATTRIBUTION)),
            requirements_digest
        );
        assert_eq!(
            exec(project, &["sha256sum", "/workspace/total.sh"], true),
            first_change
        );
        exec(project, &["/bin/sh", "/workspace/test_total.sh"], true);
        let resumed = model_command(
            project,
            Some(&thread),
            "Extend total.sh to accept an optional leading --start INTEGER pair, using that integer as the initial sum. Existing numeric arguments and empty input must still work. Keep test_total.sh unchanged. Run sh test_total.sh and check that sh total.sh --start 7 2 3 prints 12.",
        );
        assert_eq!(resumed, thread);
        assert_ne!(
            exec(project, &["sha256sum", "/workspace/total.sh"], true),
            first_change
        );
        assert_eq!(
            exec(project, &["sha256sum", "/workspace/test_total.sh"], true),
            tests_digest
        );
        exec(project, &["/bin/sh", "/workspace/test_total.sh"], true);
        exec(
            project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; test \"$(sh total.sh --start 7 2 3)\" = 12; test \"$(sh total.sh --start 4)\" = 4",
            ],
            true,
        );
        eprintln!(
            "strong model: closed next-start activation preserved claims and upstream thread; second independently verified edit passed ({:.2}s including stop and model continuation)",
            started.elapsed().as_secs_f64()
        );

        // The updated official package is already proved newer than the image package.
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let history =
            |provider: &mut KubernetesRuntimeProvider,
             current: &crate::LaunchedEnvironment<
                spacesuit_provider_kubernetes::KubernetesResourceSet,
            >| {
                let response = update::rpc(
                    provider,
                    current,
                    "thread/read",
                    json!({"threadId":thread,"includeTurns":true}),
                );
                assert_eq!(response["thread"]["id"], thread);
                let turns = response["thread"]["turns"].as_array().unwrap();
                assert!(turns.iter().all(
                    |turn| turn["id"].as_str().is_some_and(|id| !id.is_empty())
                        && turn["status"] == "completed"
                        && turn["completedAt"].as_i64().is_some()
                        && turn["error"].is_null()
                ));
                turns
                    .iter()
                    .map(|turn| turn["id"].clone())
                    .collect::<Vec<_>>()
            };
        exec(
            project,
            &[
                "sh",
                "-c",
                r#"set -eu
for root in "$HOME" /workspace; do
    for index in 1 2; do
        file="$root/.spacesuit-k11-marker-$index"
        test ! -e "$file"; test ! -L "$file"
        printf '%s:%s\n' "$root" "$index" > "$file"
        sync "$file"
    done
    sync "$root"
done"#,
            ],
            true,
        );
        let persistent = || {
            exec(
                project,
                &[
                    "sh",
                    "-c",
                    r#"set -eu
codex --version
sha256sum /opt/spacesuit/codex-package/.spacesuit-runtime.json /opt/spacesuit/codex-package/codex-package.json /opt/spacesuit/codex-package/bin/codex
sha256sum "$HOME/.spacesuit-k11-marker-1" "$HOME/.spacesuit-k11-marker-2" /workspace/.spacesuit-k11-marker-1 /workspace/.spacesuit-k11-marker-2 /workspace/total.sh /workspace/test_total.sh
sh /workspace/test_total.sh
test "$(sh /workspace/total.sh --start 7 2 3)" = 12
test "$(sh /workspace/total.sh --start 4)" = 4"#,
                ],
                true,
            )
        };
        let data_before = persistent();
        let before_replacement = update::connection(&administration, project, &environment);
        let turns_before = history(&mut provider, &before_replacement);
        assert!(turns_before.len() == 2 && turns_before[0] != turns_before[1]);
        let second_change = exec(project, &["sha256sum", "/workspace/total.sh"], true);
        let before_replacement = restart_retained_model(
            &fixture,
            project,
            &before_replacement.resources,
            Duration::from_secs(prepared.configuration.codex_update_idle_seconds()),
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        assert_eq!(before_replacement.runtime.release, expected_release);
        assert_eq!(before_replacement.process.runtime_digest, expected_digest);
        assert_eq!(persistent(), data_before);
        assert_eq!(
            verify_requirements(&fixture, Some(FIRST_ATTRIBUTION)),
            requirements_digest
        );
        verify_authority(project);
        assert_eq!(history(&mut provider, &before_replacement), turns_before);
        let replacement = pod_replacement::replace_boot(
            &fixture,
            project,
            &environment,
            &before_replacement,
            |_| {},
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        assert_eq!(replacement.runtime.release, expected_release);
        assert_eq!(replacement.process.runtime_digest, expected_digest);
        assert_eq!(persistent(), data_before);
        assert_eq!(
            verify_requirements(&fixture, Some(FIRST_ATTRIBUTION)),
            requirements_digest
        );
        verify_authority(project);
        assert_eq!(history(&mut provider, &replacement), turns_before);
        let continued = model_command(
            project,
            Some(&thread),
            "Extend total.sh to accept an optional first --double flag that doubles the final sum, including with --start. Preserve existing behavior and keep test_total.sh unchanged. Run sh test_total.sh and check sh total.sh --double --start 7 2 3 prints 24.",
        );
        assert_eq!(continued, thread);
        assert_ne!(
            exec(project, &["sha256sum", "/workspace/total.sh"], true),
            second_change
        );
        assert_eq!(
            exec(project, &["sha256sum", "/workspace/test_total.sh"], true),
            tests_digest
        );
        exec(
            project,
            &[
                "sh",
                "-c",
                r#"set -eu
sh /workspace/test_total.sh
test "$(sh /workspace/total.sh --start 7 2 3)" = 12
test "$(sh /workspace/total.sh --double 2 3)" = 10
test "$(sh /workspace/total.sh --double --start 7 2 3)" = 24
test "$(sh /workspace/total.sh --double)" = 0"#,
            ],
            true,
        );
        let turns_after = history(&mut provider, &replacement);
        assert!(
            turns_after.len() == 3
                && turns_after[..2] == turns_before
                && !turns_before.contains(&turns_after[2])
        );
        eprintln!(
            "strong K11: closed primary replacement preserved installed Codex, four fsynced markers, protected requirements and the original thread; third independently tested edit passed"
        );

        let continued_work = exec(project, &["sha256sum", "/workspace/total.sh"], true);
        register_model_project(&fixture, project, "default-deny", Some(NEXT_ATTRIBUTION));
        assert_eq!(
            verify_requirements(&fixture, Some(FIRST_ATTRIBUTION)),
            requirements_digest
        );
        restart(project);
        let changed = verify_requirements(&fixture, Some(NEXT_ATTRIBUTION));
        assert_ne!(changed, requirements_digest);
        register_model_project(&fixture, project, "default-deny", None);
        assert_eq!(
            verify_requirements(&fixture, Some(NEXT_ATTRIBUTION)),
            changed
        );
        restart(project);
        verify_requirements(&fixture, None);
        verify_authority(project);
        assert_eq!(claims(&fixture.deployment), retained_claims);
        assert_eq!(
            exec(project, &["sha256sum", "/workspace/total.sh"], true),
            continued_work
        );
        exec(project, &["/bin/sh", "/workspace/test_total.sh"], true);
        eprintln!(
            "strong requirements: changed and removed intent applied only at restart, with claims and useful work preserved"
        );
    }));
    controller_loss::require_restored(&result);
    let removed = remove_command(&fixture.runtime.name, &["--yes"]);
    assert_eq!(removed["complete"], true);
    assert!(
        load(&fixture.store, &fixture.runtime.name)
            .unwrap()
            .is_none()
    );
    assert!(
        fixture
            .store
            .read_project_runtime(project)
            .unwrap()
            .is_none()
    );
    result.expect("strong model fixture failed; owned runtime was removed");
}
