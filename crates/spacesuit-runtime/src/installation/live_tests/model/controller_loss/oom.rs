//! TC-INT-BACKEND-KUBERNETES-001 / K20: actual group OOM at the canonical 4 GiB limit.
//! Independent kernel evidence precedes automatic fresh-boot and same-thread recovery.
use super::*;
use spacesuit_core::{backend::RuntimeTransportAccess, host_control::AdmissionGateState};

// Runs outside the pressured cgroup. Open descriptors bind the exact observed
// groups; notification avoids a fork/sleep race with container cleanup. A removed
// or unreadable counter is a failure, never replacement evidence.
const OBSERVE: &str = r#"set -eu
stage=identity
trap 'code=$?; if test "$code" -ne 0; then printf "OOM observer prerequisite: %s; exit=%s\n" "$stage" "$code" >&2; fi' EXIT
cid=$1; marker=$2; uid=$3; watch=$4
tasks() { ctr --address /run/k3s/containerd/containerd.sock -n k8s.io tasks list; }
pid=$(tasks | awk -v id="$cid" '$1==id && $3=="RUNNING" {n++; p=$2} END {if(n!=1)exit 1; print p}')
exec 3</
exec 4<"/proc/$pid"
exec 5<"/proc/$pid/root"
start=$(sed 's/^.*) //' /proc/self/fd/4/stat | awk '{print $20}')
cg=$(awk -F: '$1=="0" {print $3}' /proc/self/fd/4/cgroup)
case "$cg" in /kubepods/*) ;; *) exit 1;; esac
cg="/sys/fs/cgroup$cg"; pod=$(dirname "$cg")
case "$(basename "$pod")" in "pod$uid") ;; *) exit 1;; esac
exec 9<"$cg"; exec 8<"$cg/memory.events.local"; exec 7<"$pod/memory.events.local"
exec 6<"$cg/memory.swap.current"
limit=4294967296
stage=container-limit
test "$(cat "$cg/memory.max")" = "$limit"
stage=pod-limit
test "$(cat "$pod/memory.max")" = "$limit"
stage=group-kill
test "$(cat "$cg/memory.oom.group")" = 1
stage=swap-limit
test "$(cat "$cg/memory.swap.max")" = 0
stage=swap-use
test "$(cat /proc/self/fd/6)" = 0
current=$(cat "$cg/memory.current"); need=$((limit-current+536870912))
node_limit=$(cat /sys/fs/cgroup/memory.max); node_used=$(cat /sys/fs/cgroup/memory.current)
if test "$node_limit" != max && test "$((node_limit-node_used))" -lt "$need"; then
    stage=pod-cache-preparation
    file_before=$(awk '$1=="file" {print $2}' "$pod/memory.stat")
    # Reclaim only the identified fixture Pod's caches; no global cache control
    # or limit change. EAGAIN means partial reclaim, so actual headroom below
    # remains authoritative. Reuse fixture Python outside the pressured group.
    timeout -k 2 8 chroot /proc/self/fd/5 /usr/bin/python3 -I -c '
import errno, os, sys
fd = os.open(sys.argv[1].lstrip("/"), os.O_WRONLY, dir_fd=3)
try:
    os.write(fd, b"2147483648 swappiness=0")
except OSError as error:
    if error.errno != errno.EAGAIN:
        raise
finally:
    os.close(fd)
' "$pod/memory.reclaim"
    printf 'OOM fixture cache preparation: pod_file_before=%s pod_file_after=%s node_used_before=%s node_used_after=%s\n' "$file_before" "$(awk '$1=="file" {print $2}' "$pod/memory.stat")" "$node_used" "$(cat /sys/fs/cgroup/memory.current)" >&2
    test "$(cat /proc/self/fd/6)" = 0
    current=$(cat "$cg/memory.current"); need=$((limit-current+536870912))
fi
available=$(awk '/^MemAvailable:/ {print $2}' /proc/meminfo)
stage="host-headroom available=$((available*1024)) need=$need"
test "$((available*1024))" -ge "$need"
ancestors=''; path=$(dirname "$pod")
while :; do
    max=$(cat "$path/memory.max"); used=$(cat "$path/memory.current")
    stage="ancestor-headroom maximum=$max used=$used need=$need"
    test "$max" = max || test "$((max-used))" -ge "$need"
    events=$(awk '$1=="oom" || $1=="oom_kill" {printf "%s,", $2}' "$path/memory.events.local")
    ancestors="$ancestors $path:$events"
    test "$path" != /sys/fs/cgroup || break
    path=$(dirname "$path")
done
stage=counter-and-identity-recheck
read_events() { awk '$1=="max"{m=$2} $1=="oom"{o=$2} $1=="oom_kill"{k=$2} $1=="oom_group_kill"{g=$2} END{print m+0,o+0,k+0,g+0}' "$1"; }
leaf=$(read_events /proc/self/fd/8); parent=$(read_events /proc/self/fd/7)
tasks | awk -v id="$cid" -v p="$pid" '$1==id && $2==p && $3=="RUNNING"{n++} END{exit n!=1}'
test "$(sed 's/^.*) //' /proc/self/fd/4/stat | awk '{print $20}')" = "$start"
stage=kernel-watch
# Reuse fixture Python through its pinned root, without entering its cgroup or
# PID namespace. FD 3 retains the node filesystem for the marker and ancestors.
chroot /proc/self/fd/5 /usr/bin/python3 -I -c "$watch" "$leaf" "$parent" "$current" "$ancestors" "$marker" "$cg" "$start""#;

const WATCH: &str = r#"import json, os, select, signal, stat, sys, time
def read(fd):
    os.lseek(fd, 0, os.SEEK_SET)
    value = os.read(fd, 4096)
    assert value.endswith(b'\n') and len(value) < 4096
    return value.decode()
def events(fd):
    return {key: int(value) for key, value in (line.split() for line in read(fd).splitlines())}
def counters(fd):
    value = events(fd)
    return [value[key] for key in ('max', 'oom', 'oom_kill', 'oom_group_kill')]
def node_file(path):
    return os.open(path.lstrip('/'), os.O_RDONLY, dir_fd=3)
leaf = list(map(int, sys.argv[1].split()))
parent = list(map(int, sys.argv[2].split()))
current = int(sys.argv[3])
marker = sys.argv[5].lstrip('/')
group = sys.argv[6].removeprefix('/sys/fs/cgroup')
observer_group = read(node_file('/proc/self/cgroup')).strip().removeprefix('0::')
assert observer_group != group and not observer_group.startswith(group + '/')
assert read(os.open('stat', os.O_RDONLY, dir_fd=4)).rsplit(')', 1)[1].split()[19] == sys.argv[7]
ancestors = []
for entry in sys.argv[4].split():
    path, expected = entry.split(':')
    ancestors.append((node_file(path + '/memory.events.local'), list(map(int, expected.rstrip(',').split(',')))))
poll = select.poll()
for fd in (8, 7):
    poll.register(fd, select.POLLPRI | select.POLLERR)
assert counters(8) == leaf and counters(7) == parent
owned = None
try:
    fd = os.open(marker, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=3)
    owned = os.fstat(fd)
    value = (str(os.fstat(9).st_ino) + '\n').encode()
    assert os.write(fd, value) == len(value)
    os.fsync(fd)
    os.close(fd)
    deadline = time.monotonic() + 60
    signal.alarm(65)
    while True:
        after, upper = counters(8), counters(7)
        if after[2] > leaf[2] and (after[3] > leaf[3] or upper[3] > parent[3]):
            assert (after[0] > leaf[0] and after[1] > leaf[1]) or (upper[0] > parent[0] and upper[1] > parent[1])
            assert int(read(6)) == 0
            for fd, expected in ancestors:
                value = events(fd)
                assert [value['oom'], value['oom_kill']] == expected
            print(json.dumps({'limit': 4294967296, 'currentBefore': current, 'before': leaf, 'after': after, 'podBefore': parent, 'podAfter': upper}), flush=True)
            break
        remaining = deadline - time.monotonic()
        assert remaining > 0, 'exact-cgroup OOM notification timed out'
        poll.poll(max(1, int(remaining * 1000)))
finally:
    if owned is not None:
        value = os.stat(marker, dir_fd=3, follow_symlinks=False)
        assert stat.S_ISREG(value.st_mode) and (value.st_dev, value.st_ino) == (owned.st_dev, owned.st_ino)
        os.unlink(marker, dir_fd=3)
"#;

const ALLOCATE: &str = r#"import os, pathlib, signal, sys
signal.alarm(45)
with open('/workspace/oom-attempt', 'ab') as marker:
    marker.write(b'x')
    marker.flush()
    os.fsync(marker.fileno())
directory = os.open('/workspace', os.O_RDONLY | os.O_DIRECTORY)
os.fsync(directory)
os.close(directory)
root = pathlib.Path('/sys/fs/cgroup')
assert root.stat().st_ino == int(sys.argv[1])
assert (root / 'memory.max').read_text().strip() == '4294967296'
blocks = []
for _ in range(257):
    block = bytearray(16 * 1024 * 1024)
    block[::4096] = b'x' * (len(block) // 4096)
    blocks.append(block)
raise RuntimeError('canonical memory limit did not cause OOM')
"#;

#[test]
#[ignore = "requires exclusive local k3d, imported pins, public CLI and selected signed-in Codex authentication"]
fn registered_group_oom_recovers_automatically_with_retained_work() {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-oom").unwrap();
    let project = Id::new("wp026-oom-selection").unwrap();
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    let original = inventory(None);
    let mut cleanup_marker = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), false);
        store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        register_model_project(&fixture, &project, "default-allow", None);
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
        exec(
            &project,
            &[
                "sh",
                "-c",
                "set -eu; sudo apk add --no-cache python3; test ! -e /workspace/oom-attempt; printf '%s\\n' 'printf 0' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; printf retained > /workspace/oom-retained; sync /workspace/oom-retained",
                "fixture",
                TESTS,
            ],
            true,
        );
        let thread = model_command(
            &project,
            None,
            "Fix total.sh to print the sum of its integer arguments, or zero with none. Use a minimal portable shell script. Do not edit test_total.sh. Run sh test_total.sh.",
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], true);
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
        let old = current.resources.physical().unwrap();
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let before = identity(&mut provider, &current);
        let old_claims = claims(&fixture.deployment);
        let admission = api::inspect(&administration, &project, &environment);
        assert!(admission.observation == AdmissionObservation::Healthy);
        let manifest = "set -eu; sync /workspace/total.sh /workspace/test_total.sh; sha256sum /workspace/total.sh /workspace/test_total.sh /workspace/oom-retained";
        let markers = witness(&fixture, &current, manifest);
        let tests_digest = format!(
            "{}  /workspace/test_total.sh\n",
            &Digest::of_text(TESTS).as_str()[7..]
        )
        .into_bytes();
        assert!(witness(&fixture, &current, "sha256sum /workspace/test_total.sh") == tests_digest);
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            current.resources.clone(),
            current.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, &thread);
        client.resume(&thread);
        let turns = client.turns(&thread);
        drop(client);
        drop(tunnel);
        let handle = current
            .resources
            .handles()
            .iter()
            .find(|h| h.kind == ResourceKind::Pod && h.scope == ResourceScope::Compute)
            .unwrap();
        let selected = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.workload_namespace,
                &handle.name,
                &ObjectName::new("environment").unwrap(),
            )
            .unwrap();
        assert!(
            selected.uid == old.pod_uid
                && selected.container_id == old.container_id
                && u32::try_from(selected.restart_count).unwrap() == old.restart_count
        );
        assert!(selected.node_name.starts_with(&format!(
            "k3d-{}-agent-",
            std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
        )));
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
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
        .unwrap()
        .trim()
        .to_owned();
        let node_uid = node_observation(&selected.node_name)["metadata"]["uid"]
            .as_str()
            .filter(|uid| !uid.is_empty())
            .expect("the OOM worker must have an observed Node identity")
            .to_owned();
        let cid = selected.container_id.strip_prefix("containerd://").unwrap();
        let marker = format!("/tmp/spacesuit-k20-oom-{cid}");
        fixture
            .client
            .check_pod(&fixture.deployment, &selected)
            .unwrap();
        let evidence = std::thread::scope(|scope| {
            let observer = scope.spawn(|| {
                let observed = fixture_command(
                    "docker",
                    &[
                        "--context",
                        &context,
                        "exec",
                        &node,
                        "timeout",
                        "-k",
                        "5",
                        "70",
                        "sh",
                        "-c",
                        OBSERVE,
                        "oom-observer",
                        cid,
                        &marker,
                        old.pod_uid.as_str(),
                        WATCH,
                    ],
                )
                .run_supervised_secret(
                    zeroize::Zeroizing::default(),
                    SupervisionLimits::new(16384, 16384, Duration::from_secs(90)).unwrap(),
                    CancellationToken::default(),
                )
                .unwrap();
                if observed.termination != SupervisedTermination::Natural
                    || observed.process != (NativeProcessTermination::Exit { exit_code: 0 })
                {
                    eprintln!(
                        "OOM observer failed: {}",
                        String::from_utf8_lossy(&observed.stderr)
                    );
                }
                observed
            });
            let armed = String::from_utf8(command(
                "docker",
                &[
                    "--context",
                    &context,
                    "exec",
                    &node,
                    "sh",
                    "-c",
                    r#"set -eu
for i in $(seq 1 100); do
    value=$(cat "$1" 2>/dev/null || true)
    case "$value" in ''|*[!0-9]*) ;; *) printf '%s\n' "$value"; stat -c '%d:%i' "$1"; exit 0;; esac
    sleep 0.1
done
exit 1"#,
                    "oom-ready",
                    &marker,
                ],
                true,
            ))
            .unwrap();
            let mut armed = armed.lines();
            let inode = armed.next().unwrap();
            cleanup_marker = Some((
                context.clone(),
                node.clone(),
                marker.clone(),
                armed.next().unwrap().to_owned(),
            ));
            assert!(armed.next().is_none());
            let fault = fixture_command(
                &cli,
                &[
                    "exec",
                    "--registered-project",
                    project.as_str(),
                    "--timeout-seconds",
                    "60",
                    "--maximum-buffered-bytes",
                    "16384",
                    "--maximum-retained-bytes",
                    "16384",
                    "--format",
                    "json",
                    "--",
                    "python3",
                    "-c",
                    ALLOCATE,
                    inode,
                ],
            )
            .run_supervised_secret(
                zeroize::Zeroizing::default(),
                SupervisionLimits::new(32768, 32768, Duration::from_secs(90)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap();
            let observed = observer.join().unwrap();
            assert!(
                observed.termination == SupervisedTermination::Natural
                    && observed.process == (NativeProcessTermination::Exit { exit_code: 0 }),
                "exact-cgroup OOM evidence was not captured"
            );
            assert!(
                fault.termination == SupervisedTermination::Natural
                    && fault.process == (NativeProcessTermination::Exit { exit_code: 2 }),
                "OOM execution did not expose bounded failure"
            );
            command(
                "docker",
                &[
                    "--context",
                    &context,
                    "exec",
                    &node,
                    "test",
                    "!",
                    "-e",
                    &marker,
                ],
                true,
            );
            serde_json::from_slice::<Value>(&observed.stdout).unwrap()
        });
        assert!(node_observation(&selected.node_name)["metadata"]["uid"] == node_uid);
        // Observation only: no launch/exec/reconnect may rescue the killed boot.
        let recovery_quiet = Duration::from_secs(
            include_str!(
                "../../../../../../../spec/modules/host-control/specs/SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER.md"
            )
            .lines()
            .find_map(|line| line.strip_prefix("retained_service_detection_quiet_seconds:"))
            .unwrap()
            .trim()
            .parse()
            .unwrap(),
        );
        assert!(!recovery_quiet.is_zero());
        let deadline = Instant::now() + Duration::from_secs(300);
        let restored = loop {
            // Owner requests reset service detection's quiet interval.
            std::thread::sleep(recovery_quiet + Duration::from_millis(100));
            assert!(
                Instant::now() < deadline,
                "automatic OOM recovery did not complete"
            );
            if let Ok(ControllerAdminResponse::EnvironmentConnection { connection }) =
                administration.controller_admin(&ControllerAdminRequest::EnvironmentConnection {
                    project_id: project.clone(),
                    environment_id: environment.clone(),
                })
                && connection
                    .resources
                    .physical()
                    .is_some_and(|p| p.container_id != old.container_id && p.primary.complete)
                && connection
                    .resources
                    .admission_snapshot()
                    .is_some_and(|a| a.observation == AdmissionObservation::Healthy)
            {
                break *connection;
            }
        };
        let after = identity(&mut provider, &restored);
        assert!(
            before["container"] != after["container"]
                && before["boot"] != after["boot"]
                && before["nonce"] != after["nonce"]
                && before["supervisor"] != after["supervisor"]
                && current.resources.primary_ownership() == restored.resources.primary_ownership()
                && current.runtime == restored.runtime
                && claims(&fixture.deployment) == old_claims
        );
        assert!(
            provider
                .open_transport(
                    &current.resources,
                    &current.process,
                    RuntimeTransportAccess::Retained
                )
                .is_err()
        );
        let fresh = api::inspect(&administration, &project, &environment);
        assert!(
            fresh.observation == AdmissionObservation::Healthy
                && fresh.binding.gate_state == AdmissionGateState::Open
                && fresh.context.plan_fingerprint == admission.context.plan_fingerprint
                && fresh.binding.admission_nonce_digest != admission.binding.admission_nonce_digest
                && fresh.context.primary_container_identity_digest
                    != admission.context.primary_container_identity_digest
                && fresh.context.verification_id != admission.context.verification_id
        );
        assert!(witness(&fixture, &restored, manifest) == markers);
        witness(
            &fixture,
            &restored,
            "set -eu; test \"$(cat /workspace/oom-attempt)\" = x; test \"$(wc -c < /workspace/oom-attempt)\" -eq 1; sh /workspace/test_total.sh",
        );
        let tunnel = crate::RemoteTunnel::start(
            provider,
            restored.resources.clone(),
            restored.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, &thread);
        client.resume(&thread);
        assert!(
            client.turns(&thread) == turns,
            "OOM recovery changed or replayed prior upstream turns"
        );
        let turn = client.turn(&thread, "Extend total.sh with optional TOTAL_START, defaulting to zero, added to the sum. Do not edit test_total.sh. Run it and verify TOTAL_START=7 sh total.sh 2 3 prints 12.");
        client.finish(&turn, "completed");
        let mut expected_turns = turns;
        expected_turns.push(json!([turn, "completed"]));
        assert!(client.turns(&thread) == expected_turns);
        witness(
            &fixture,
            &restored,
            "set -eu; sh /workspace/test_total.sh; test \"$(TOTAL_START=7 sh /workspace/total.sh 2 3)\" = 12; test \"$(TOTAL_START=4 sh /workspace/total.sh)\" = 4; test \"$(wc -c < /workspace/oom-attempt)\" -eq 1",
        );
        assert!(witness(&fixture, &restored, "sha256sum /workspace/test_total.sh") == tests_digest);
        assert!(
            identity(
                &mut KubernetesRuntimeProvider::new(
                    fixture.client.clone(),
                    fixture.deployment.clone()
                )
                .unwrap(),
                &restored
            ) == after
        );
        eprintln!(
            "K20 actual group OOM: kernel_counters={evidence}; automatic fresh admitted boot, retained files and same-thread useful work passed"
        );
    }));
    let marker_removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Scope joins the bounded observer even on panic. Remove only its exact
        // owned file if Docker interruption prevented the observer's trap.
        if let Some((context, node, marker, owned)) = &cleanup_marker {
            command(
                "docker",
                &[
                    "--context",
                    context,
                    "exec",
                    node,
                    "sh",
                    "-c",
                    r#"set -eu
if test -e "$1" || test -L "$1"; then
    test ! -L "$1"; test -f "$1"; test "$(stat -c '%d:%i' "$1")" = "$2"; rm -- "$1"
fi
test ! -e "$1"; test ! -L "$1""#,
                    "oom-cleanup",
                    marker,
                    owned,
                ],
                true,
            );
        }
    }));
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert!(remove_command(&name, &["--yes"])["complete"] == true);
        }
    }));
    assert!(
        inventory(None) == original
            && load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    assert_profiles_removed(&original);
    assert!(
        marker_removed.is_ok() && removed.is_ok(),
        "OOM fixture cleanup failed"
    );
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
}
