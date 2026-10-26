//! K19: kubelet rotates the actual projected token and the same Controller uses it.
use super::*;
use base64::Engine;
use spacesuit_core::{configuration::Digest, host_control::AdmissionObservation};
use spacesuit_provider_kubernetes::{KubernetesRuntimeProvider, ObjectName, PodSelection};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

fn bounded(program: &str, arguments: &[&str]) -> Zeroizing<Vec<u8>> {
    let output = fixture_command(program, arguments)
        .run_supervised_secret(
            Zeroizing::default(),
            SupervisionLimits::new(32 * 1024, 32 * 1024, Duration::from_secs(10)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    assert!(
        output.termination == SupervisedTermination::Natural
            && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
        "K19 bounded credential observation failed; private output omitted"
    );
    Zeroizing::new(output.stdout)
}

fn projected_token(
    fixture: &InstalledFixture,
    selected: &PodSelection,
) -> (Zeroizing<String>, String) {
    fixture
        .client
        .check_pod(&fixture.deployment, selected)
        .unwrap();
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    assert!(
        selected
            .node_name
            .starts_with(&format!("k3d-{}-", setting("SPACESUIT_K8S_TEST_CLUSTER")))
    );
    let node = bounded(
        "docker",
        &[
            "--context",
            &context,
            "inspect",
            "--format",
            "{{.Id}}",
            &selected.node_name,
        ],
    );
    let node = std::str::from_utf8(&node).unwrap().trim();
    assert!(node.len() == 64 && node.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let output = bounded(
        "docker",
        &[
            "--context",
            &context,
            "exec",
            node,
            "sh",
            "-c",
            r#"set -eu
task() { ctr --address /run/k3s/containerd/containerd.sock --namespace k8s.io tasks list | awk -v id="$1" '$1 == id && $3 == "RUNNING" { print $2; found++ } END { if (found != 1) exit 1 }'; }
pid=$(task "$1")
start=$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')
exec 9<"/proc/$pid/root"
root=$(stat -Lc '%d:%i' /proc/self/fd/9)
mountns=$(stat -Lc '%d:%i' "/proc/$pid/ns/mnt")
test "$(task "$1")" = "$pid"
test "$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')" = "$start"
test "$(stat -Lc '%d:%i' "/proc/$pid/root")" = "$root"
base=/proc/self/fd/9
test -d "$base/var" && test ! -L "$base/var"
if test -L "$base/var/run"; then
    case "$(readlink "$base/var/run")" in /run|../run) base="$base/run";; *) exit 1;; esac
else
    base="$base/var/run"
fi
test -d "$base" && test ! -L "$base"
for part in secrets kubernetes.io serviceaccount; do
    base="$base/$part"
    test -d "$base" && test ! -L "$base"
done
test "$(readlink "$base/token")" = ..data/token
data=$(readlink "$base/..data")
case "$data" in ''|.|..|*/*) exit 1;; esac
test -d "$base/$data" && test ! -L "$base/$data"
test -f "$base/$data/token" && test ! -L "$base/$data/token"
exec 8<"$base/$data/token"
printf '%s:%s:%s:%s\n' "$pid" "$start" "$root" "$mountns"
cat <&8
test "$(task "$1")" = "$pid"
test "$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')" = "$start"
test "$(stat -Lc '%d:%i' "/proc/$pid/root")" = "$root"
test "$(stat -Lc '%d:%i' "/proc/$pid/ns/mnt")" = "$mountns"
"#,
            "projected-token",
            selected.container_id.strip_prefix("containerd://").unwrap(),
        ],
    );
    fixture
        .client
        .check_pod(&fixture.deployment, selected)
        .unwrap();
    let (identity, token) = std::str::from_utf8(&output)
        .unwrap()
        .split_once('\n')
        .unwrap();
    (
        Zeroizing::new(token.trim().to_owned()),
        format!("{node}:{identity}"),
    )
}

fn token_claims(token: &str, selected: &PodSelection) -> (u64, u64) {
    let payload = Zeroizing::new(
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(token.split('.').nth(1).unwrap())
            .unwrap(),
    );
    let claims: Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(claims["kubernetes.io"]["pod"]["uid"], selected.uid.as_str());
    assert_eq!(
        claims["kubernetes.io"]["serviceaccount"]["name"],
        "controller"
    );
    assert_eq!(
        claims["kubernetes.io"]["namespace"],
        selected.namespace.name.as_str()
    );
    (
        claims["iat"].as_u64().unwrap(),
        claims["exp"].as_u64().unwrap(),
    )
}

fn token_api(fixture: &InstalledFixture) -> (ureq::Agent, String) {
    let bytes = bounded(
        "kubectl",
        &[
            "--kubeconfig",
            &setting("SPACESUIT_K8S_TEST_KUBECONFIG"),
            "--context",
            &setting("SPACESUIT_K8S_TEST_CONTEXT"),
            "config",
            "view",
            "--minify",
            "--raw",
            "-o",
            "jsonpath={.clusters[0].cluster.server}{\"\\n\"}{.clusters[0].cluster.certificate-authority-data}",
        ],
    );
    let text = std::str::from_utf8(&bytes).unwrap();
    let (server, certificate) = text.split_once('\n').unwrap();
    assert!(
        server.starts_with("https://127.0.0.1:"),
        "K19 requires the selected local reference API"
    );
    let certificate = base64::engine::general_purpose::STANDARD
        .decode(certificate.trim())
        .unwrap();
    let root = ureq::tls::Certificate::from_pem(&certificate).unwrap();
    let agent = ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::new_with_certs(&[root]))
                .build(),
        )
        .build()
        .into();
    (
        agent,
        format!(
            "{server}/api/v1/namespaces/{}/pods?limit=1",
            fixture.deployment.workload_namespace.name.as_str()
        ),
    )
}

fn api_status(agent: &ureq::Agent, url: &str, token: &str) -> u16 {
    let authorization = Zeroizing::new(format!("Bearer {token}"));
    agent
        .get(url)
        .header("authorization", authorization.as_str())
        .call()
        .unwrap_or_else(|_| panic!("K19 authenticated API observation failed"))
        .status()
        .as_u16()
}

fn replace_template(fixture: &InstalledFixture, current: &Value, next: &Value) {
    assert_eq!(current["spec"]["replicas"], 0);
    let patch = json!([
        {"op":"test","path":"/metadata/uid","value":current["metadata"]["uid"]},
        {"op":"test","path":"/metadata/resourceVersion","value":current["metadata"]["resourceVersion"]},
        {"op":"test","path":"/spec/replicas","value":0},
        {"op":"test","path":"/spec/template","value":current["spec"]["template"]},
        {"op":"replace","path":"/spec/template","value":next}
    ]).to_string();
    let changed = kubectl(&[
        "patch",
        "statefulset",
        "controller",
        "-n",
        fixture.deployment.system_namespace.name.as_str(),
        "--type=json",
        "-p",
        &patch,
    ]);
    assert_eq!(changed["metadata"]["uid"], current["metadata"]["uid"]);
    assert_eq!(changed["spec"]["template"], *next);
}

#[test]
#[ignore = "requires owned k3d reference cell, imported pins, selected authentication, and a bounded 12-minute token rotation wait"]
fn controller_uses_refreshed_projection_after_original_token_expires() {
    let name = Id::new("wp026-k19-token-rotation").unwrap();
    let project = Id::new("wp026-k19-token-selection").unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let mut installed = None;
    let mut templates = None;
    let mut controller_may_be_stopped = false;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), false));
        let fixture = installed.as_ref().unwrap();
        store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        register_model_project(fixture, &project, "default-deny", None);
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.as_str(),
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
                "set -eu; printf '%s\\n' 42 > /workspace/token-value; test \"$(cat /workspace/token-value)\" = 42",
            ],
            true,
        );
        controller_may_be_stopped = true;
        fixture.client.stop_controller(&fixture.deployment).unwrap();
        let current = kubectl(&[
            "get",
            "statefulset",
            "controller",
            "-n",
            fixture.deployment.system_namespace.name.as_str(),
        ]);
        let before = current["spec"]["template"].clone();
        let mut next = before.clone();
        assert_eq!(next["spec"]["automountServiceAccountToken"], true);
        let volumes = next["spec"]["volumes"].as_array_mut().unwrap();
        assert!(
            !volumes
                .iter()
                .any(|volume| volume["name"] == "k19-token" || volume.get("projected").is_some())
        );
        volumes.push(json!({"name":"k19-token","projected":{"defaultMode":420,"sources":[
            {"serviceAccountToken":{"path":"token","expirationSeconds":600}},
            {"configMap":{"name":"kube-root-ca.crt","items":[{"key":"ca.crt","path":"ca.crt"}]}},
            {"downwardAPI":{"items":[{"path":"namespace","fieldRef":{"apiVersion":"v1","fieldPath":"metadata.namespace"}}]}}
        ]}}));
        let containers = next["spec"]["containers"].as_array_mut().unwrap();
        assert_eq!(containers.len(), 1);
        assert_eq!(containers[0]["name"], "controller");
        let mounts = containers[0]["volumeMounts"].as_array_mut().unwrap();
        assert!(
            !mounts
                .iter()
                .any(|mount| mount["mountPath"] == "/var/run/secrets/kubernetes.io/serviceaccount")
        );
        mounts.push(json!({"name":"k19-token","mountPath":"/var/run/secrets/kubernetes.io/serviceaccount","readOnly":true}));
        templates = Some((current["metadata"]["uid"].clone(), before, next.clone()));
        replace_template(fixture, &current, &next);
        fixture
            .client
            .start_controller(&fixture.deployment)
            .unwrap();
        wait_ready(&fixture.client, &fixture.deployment).unwrap();
        let selected = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("controller-0").unwrap(),
                &ObjectName::new("controller").unwrap(),
            )
            .unwrap();
        let (old, process) = projected_token(fixture, &selected);
        let (issued, expires) = token_claims(&old, &selected);
        assert_eq!(
            expires.checked_sub(issued),
            Some(600),
            "K19 token expiry was extended"
        );
        let old_digest = Digest::of_text(&old);
        let (agent, url) = token_api(fixture);
        assert_eq!(api_status(&agent, &url, &old), 200);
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
        let connection = update::connection(&administration, &project, &environment);
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let identity = controller_loss::identity(&mut provider, &connection);
        let prior_claims = claims(&fixture.deployment);
        let deadline = Instant::now() + Duration::from_secs(720);
        loop {
            assert!(
                Instant::now() < deadline,
                "K19 projected token did not rotate and expire within 12 minutes"
            );
            let (token, current_process) = projected_token(fixture, &selected);
            assert_eq!(
                current_process, process,
                "K19 token rotation restarted Controller process"
            );
            let (next_issued, next_expires) = token_claims(&token, &selected);
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            if Digest::of_text(&token) != old_digest
                && now > expires
                && api_status(&agent, &url, &old) == 401
            {
                assert!(next_issued > issued && next_expires > expires);
                assert_eq!(api_status(&agent, &url, &token), 200);
                break;
            }
            std::thread::sleep(Duration::from_secs(15));
        }
        let ControllerAdminResponse::EnvironmentInspection {
            admission: Some(admission),
            ..
        } = administration
            .controller_admin(&ControllerAdminRequest::InspectEnvironment {
                project_id: project.clone(),
                environment_id: environment.clone(),
            })
            .unwrap()
        else {
            panic!("K19 refreshed Controller could not inspect the live environment");
        };
        assert_eq!(admission.observation, AdmissionObservation::Healthy);
        fixture
            .client
            .check_pod(&fixture.deployment, &selected)
            .unwrap();
        assert_eq!(projected_token(fixture, &selected).1, process);
        assert_eq!(
            controller_loss::identity(&mut provider, &connection),
            identity
        );
        assert_eq!(claims(&fixture.deployment), prior_claims);
        exec(
            &project,
            &[
                "sh",
                "-c",
                "set -eu; test \"$(cat /workspace/token-value)\" = 42; printf '%s\\n' 43 > /workspace/token-value; test \"$(cat /workspace/token-value)\" = 43",
            ],
            true,
        );
        eprintln!(
            "K19: actual projected token rotated; expired original returned 401; same Controller performed fresh healthy provider inspection and retained useful work"
        );
    }));
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(fixture) = installed.as_ref().filter(|_| controller_may_be_stopped) {
            if let Some((uid, before, after)) = &templates {
                fixture.client.stop_controller(&fixture.deployment).unwrap();
                let current = kubectl(&[
                    "get",
                    "statefulset",
                    "controller",
                    "-n",
                    fixture.deployment.system_namespace.name.as_str(),
                ]);
                assert_eq!(current["metadata"]["uid"], *uid);
                if current["spec"]["template"] == *after {
                    replace_template(fixture, &current, before);
                } else {
                    assert_eq!(
                        current["spec"]["template"], *before,
                        "K19 foreign Controller template change retained"
                    );
                }
            }
            fixture
                .client
                .start_controller(&fixture.deployment)
                .unwrap();
            wait_ready(&fixture.client, &fixture.deployment).unwrap();
        }
    }));
    assert!(
        restored.is_ok(),
        "K19 projection restoration failed; installation retained"
    );
    if load(&store, &name).unwrap().is_some() {
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    }
    assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    assert_profiles_removed(&original);
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
}
