//! TC-INT-BACKEND-KUBERNETES-001 / K20 mechanism preflight only: no product volume or durable-write claim.
//! The same ownership/copy helpers will support the actual full-storage cases.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::io::Read as _;

const XATTR: &str = "SCHILY.xattr.user.wp026-smoke";
const CONTENT: &[u8] = b"k20-canary\n";
const CLEANED: &str = "SMOKE_CLEANUP_COMPLETE";

fn canary() -> Vec<u8> {
    use tar::EntryType::{Directory, Link, Regular, Symlink};
    let mut out = tar::Builder::new(Vec::new());
    for (path, kind, mode, time, attr, target) in [
        ("canary", Directory, 0o750, 1700000000, Some("root"), None),
        (
            "canary/file",
            Regular,
            0o640,
            1700000001,
            Some("file"),
            None,
        ),
        (
            "canary/hard",
            Link,
            0o640,
            1700000001,
            None,
            Some("canary/file"),
        ),
        (
            "canary/link",
            Symlink,
            0o777,
            1700000002,
            None,
            Some("file"),
        ),
    ] {
        let body: &[u8] = if kind == Regular { CONTENT } else { b"" };
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_uid(1041);
        header.set_gid(1042);
        header.set_mode(mode);
        header.set_mtime(time);
        header.set_size(body.len() as u64);
        if let Some(value) = attr {
            out.append_pax_extensions([(XATTR, value.as_bytes())])
                .unwrap();
        }
        if let Some(target) = target {
            out.append_link(&mut header, path, target).unwrap();
        } else {
            out.append_data(&mut header, path, body).unwrap();
        }
    }
    out.into_inner().unwrap()
}

fn verify_canary(bytes: &[u8]) {
    use tar::EntryType::{Directory, Link, Regular, Symlink};
    let mut archive = tar::Archive::new(bytes);
    let mut members = BTreeMap::new();
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let kind = entry.header().entry_type();
        let raw = String::from_utf8(entry.path_bytes().into_owned()).unwrap();
        let name = raw.strip_prefix("./").unwrap_or(&raw);
        let name = if kind == Directory {
            name.trim_end_matches('/')
        } else {
            name
        }
        .to_owned();
        let (mode, time, attr) = match name.as_str() {
            "roundtrip" => {
                assert_eq!(kind, Directory);
                (0o750, 1700000000, "root")
            }
            "roundtrip/file" | "roundtrip/hard" => {
                assert!(kind == Regular || kind == Link);
                (0o640, 1700000001, "file")
            }
            "roundtrip/link" => {
                assert_eq!(kind, Symlink);
                (0o777, 1700000002, "")
            }
            _ => panic!("unexpected canary member"),
        };
        assert_eq!(entry.header().uid().unwrap(), 1041);
        assert_eq!(entry.header().gid().unwrap(), 1042);
        assert_eq!(entry.header().mode().unwrap(), mode);
        assert_eq!(entry.header().mtime().unwrap(), time);
        let mut pax = BTreeMap::new();
        if let Some(extensions) = entry.pax_extensions().unwrap() {
            for extension in extensions {
                let extension = extension.unwrap();
                assert!(
                    pax.insert(
                        extension.key().unwrap().to_owned(),
                        extension.value_bytes().to_vec()
                    )
                    .is_none()
                );
            }
        }
        if let Some(value) = pax.get("mtime") {
            let text = std::str::from_utf8(value).unwrap();
            let (seconds, fraction) = text.split_once('.').unwrap_or((text, "0"));
            assert_eq!(seconds.parse::<u64>().unwrap(), time);
            assert!(!fraction.is_empty() && fraction.bytes().all(|b| b == b'0'));
        }
        if kind == Directory || kind == Regular {
            assert_eq!(pax.get(XATTR).map(Vec::as_slice), Some(attr.as_bytes()));
        }
        let target = entry.link_name_bytes().map(|value| {
            let text = String::from_utf8(value.into_owned()).unwrap();
            if kind == Link {
                text.strip_prefix("./").unwrap_or(&text).to_owned()
            } else {
                text
            }
        });
        if kind == Symlink {
            assert_eq!(target.as_deref(), Some("file"));
        }
        let mut body = Vec::new();
        entry.read_to_end(&mut body).unwrap();
        assert_eq!(body.as_slice(), if kind == Regular { CONTENT } else { b"" });
        assert!(members.insert(name, (kind, target)).is_none());
    }
    assert_eq!(members.len(), 4);
    let (data, link) = if members["roundtrip/file"].0 == Regular {
        ("roundtrip/file", "roundtrip/hard")
    } else {
        ("roundtrip/hard", "roundtrip/file")
    };
    assert_eq!(members[data].0, Regular);
    assert_eq!(members[link].0, Link);
    assert_eq!(members[link].1.as_deref(), Some(data));
}

// GNU timeout creates/signals a process group; BusyBox timeout only signals its
// direct child. Timeout still leaves cleanup unproven, including after SIGKILL.
const LAUNCHER: &str = r#"set -eu
exec 8<"/proc/$2/root/usr"
ctr --address /run/k3s/containerd/containerd.sock -n k8s.io tasks list | awk -v c="$1" -v p="$2" '$1==c && $2==p && $3=="RUNNING" {ok=1} END {exit !ok}'
exec /proc/self/fd/8/lib/ld-linux-x86-64.so.2 --library-path /proc/self/fd/8/lib /proc/self/fd/8/bin/timeout --signal=TERM --kill-after=10s 120s /bin/sh -s -- "$1" "$2"
"#;

// Only the generated guard directory is touched. In particular, no product PV,
// shared storage path or existing mount is filled, overmounted or copied here.
const FILESYSTEM: &str = r#"set -eu
export LC_ALL=C
cid=$1; pid=$2
exec 8<"/proc/$pid/root/usr"
ctr --address /run/k3s/containerd/containerd.sock -n k8s.io tasks list | awk -v c="$cid" -v p="$pid" '$1==c && $2==p && $3=="RUNNING" {ok=1} END {exit !ok}'
gnu() { tool=$1; shift; /proc/self/fd/8/lib/ld-linux-x86-64.so.2 --library-path /proc/self/fd/8/lib "/proc/self/fd/8/bin/$tool" "$@"; }
for tool in cp tar sync; do gnu "$tool" --version >/dev/null; done
[ "$(df -Pk /run | awk 'END {print $4}')" -ge 131072 ]
umask 077
guard=$(mktemp -d /run/wp026-enospc-smoke.XXXXXX)
gkey=$(stat -c '%d:%i' "$guard")
printf 'SMOKE_OWNED_GUARD %s %s\n' "$guard" "$gkey" >&2
image=$guard/image; mnt=$guard/mnt; candidate=; attached=0; ikey=; dev=
retain() { printf 'SMOKE_RETAINED %s %s\n' "$guard" "$candidate" >&2; exit 90; }
backing() { cat "/sys/block/${candidate##*/}/loop/backing_file" 2>/dev/null; }
image_same() { [ -f "$image" ] && [ ! -L "$image" ] && [ "$(stat -c '%d:%i' "$image")" = "$ikey" ] && [ "$(stat -c '%h' "$image")" = 1 ]; }
loop_same() { [ "$attached" = 1 ] && image_same && [ "$(backing)" = "$image" ]; }
mount_count() { awk -v g="$guard" '$5==g || index($5,g"/")==1 {n++} END {print n+0}' /proc/self/mountinfo; }
mount_same() { awk -v m="$mnt" -v d="$dev" '$5==m {n++; for(i=7;i<=NF;i++) if($i=="-" && $3==d && $(i+1)=="ext4") ok++} END {exit !(n==1 && ok==1)}' /proc/self/mountinfo; }
cleanup() {
  result=$?; trap - EXIT HUP INT TERM; set +e
  [ -d "$guard" ] && [ ! -L "$guard" ] && [ "$(stat -c '%d:%i' "$guard")" = "$gkey" ] || retain
  mounts=$(mount_count)
  if [ "$mounts" != 0 ]; then
    [ "$mounts" = 1 ] && loop_same && mount_same || retain
    umount "$mnt" || retain
    [ "$(mount_count)" = 0 ] || retain
  fi
  if [ "$attached" = 1 ]; then
    loop_same || retain
    losetup -d "$candidate" || retain
    backing_path=/sys/block/${candidate##*/}/loop/backing_file
    if [ -e "$backing_path" ]; then observed=$(cat "$backing_path") || retain; [ -z "$observed" ] || retain; fi
  elif [ -n "$candidate" ] && [ "$(backing)" = "$image" ]; then
    retain
  fi
  if [ -e "$image" ] || [ -L "$image" ]; then image_same || retain; rm -- "$image" || retain; fi
  for tree in canary roundtrip; do
    for name in file hard link; do rm -f -- "$guard/$tree/$name" || retain; done
    if [ -d "$guard/$tree" ]; then rmdir "$guard/$tree" || retain; fi
  done
  rm -f -- "$guard/fill.err" "$guard/deny.err" || retain
  if [ -d "$mnt" ]; then rmdir "$mnt" || retain; fi
  rmdir "$guard" || retain
  printf 'SMOKE_CLEANUP_COMPLETE\n' >&2
  exit "$result"
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
mkdir "$mnt"
(set -C; : >"$image")
ikey=$(stat -c '%d:%i' "$image")
printf 'SMOKE_OWNED_IMAGE %s %s\n' "$image" "$ikey" >&2
dd if=/dev/zero of="$image" bs=1048576 count=64 2>/dev/null
[ "$(stat -c '%s' "$image")" = 67108864 ]
mke2fs -F -b 4096 -I 256 -m 0 "$image" >/dev/null
gnu sync "$image"
candidate=$(losetup -f)
case "${candidate#/dev/loop}" in ''|*[!0-9]*) exit 2;; esac
[ -b "$candidate" ]
printf 'SMOKE_LOOP_CANDIDATE %s\n' "$candidate" >&2
losetup "$candidate" "$image"
attached=1
loop_same
dev=$(cat "/sys/class/block/${candidate##*/}/dev")
mount -t ext4 "$candidate" "$mnt"
[ "$(mount_count)" = 1 ]; mount_same
printf '%s' '@PAX@' | base64 -d | gnu tar --extract --file=- --directory="$guard" --numeric-owner --same-owner --same-permissions --xattrs --xattrs-include='*'
gnu cp -dR --preserve=mode,ownership,timestamps,links,xattr "$guard/canary" "$mnt/canary"
gnu sync -f "$mnt"
write_failed=0
if ! dd if=/dev/zero of="$mnt/fill" bs=1048576 count=64 2>"$guard/fill.err"; then write_failed=1; fi
if ! gnu sync "$mnt/fill" 2>>"$guard/fill.err"; then write_failed=1; fi
[ "$write_failed" = 1 ]
grep -q 'No space left on device' "$guard/fill.err"
[ "$(df -Pk "$mnt" | awk 'END {print $4}')" = 0 ]
if dd if=/dev/zero of="$mnt/denied" bs=1 count=1 2>"$guard/deny.err"; then exit 3; fi
grep -q 'No space left on device' "$guard/deny.err"
rm -f -- "$mnt/fill" "$mnt/denied"
printf 'recovered\n' >"$mnt/recovered"
gnu sync "$mnt/recovered" "$mnt"
[ "$(cat "$mnt/recovered")" = recovered ]
gnu cp -dR --preserve=mode,ownership,timestamps,links,xattr "$mnt/canary" "$guard/roundtrip"
gnu tar --create --format=pax --file=- --directory="$guard" --numeric-owner --xattrs --xattrs-include='*' roundtrip
"#;

fn filesystem_preflight(fixture: &InstalledFixture, current: &Connection, cleaned: &mut bool) {
    let physical = current.resources.physical().unwrap();
    let pod = current
        .resources
        .handles()
        .iter()
        .find(|item| item.kind == ResourceKind::Pod && item.scope == ResourceScope::Compute)
        .unwrap();
    let selected = fixture
        .client
        .select_pod(
            &fixture.deployment,
            &fixture.deployment.workload_namespace,
            &pod.name,
            &ObjectName::new("environment").unwrap(),
        )
        .unwrap();
    assert!(
        selected.node_name == physical.network.binding.target.node_name
            && selected.uid == physical.pod_uid
            && selected.container_id == physical.container_id
            && u32::try_from(selected.restart_count).unwrap() == physical.restart_count
    );
    fixture
        .client
        .check_pod(&fixture.deployment, &selected)
        .unwrap();
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    let inspected: Value = serde_json::from_slice(&command(
        "docker",
        &["--context", &context, "inspect", &selected.node_name],
        true,
    ))
    .unwrap();
    assert!(inspected.as_array().unwrap().len() == 1);
    let node = &inspected[0];
    assert!(
        node["Config"]["Labels"]["k3d.cluster"] == "spacesuit-wp026-impl"
            && node["HostConfig"]["Privileged"] == true
            && node["HostConfig"]["PidMode"] == ""
            && node["State"]["Running"] == true
    );
    let node_id = node["Id"].as_str().unwrap();
    let container = selected.container_id.strip_prefix("containerd://").unwrap();
    let tasks = String::from_utf8(command(
        "docker",
        &[
            "--context",
            &context,
            "exec",
            node_id,
            "ctr",
            "--address",
            "/run/k3s/containerd/containerd.sock",
            "-n",
            "k8s.io",
            "tasks",
            "list",
        ],
        true,
    ))
    .unwrap();
    let pid = tasks
        .lines()
        .find_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            (fields.first() == Some(&container)).then(|| {
                assert!(fields.len() == 3 && fields[2] == "RUNNING");
                fields[1].parse::<u32>().unwrap().to_string()
            })
        })
        .expect("exact baseline task is running");
    let script = FILESYSTEM.replace("@PAX@", &STANDARD.encode(canary()));
    *cleaned = false;
    let outcome = fixture_command(
        "docker",
        &[
            "--context",
            &context,
            "exec",
            "-i",
            node_id,
            "sh",
            "-c",
            LAUNCHER,
            "storage-preflight",
            container,
            &pid,
        ],
    )
    .run_supervised_secret(
        zeroize::Zeroizing::new(script.into_bytes()),
        SupervisionLimits::new(64 * 1024, 16 * 1024, Duration::from_secs(160)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap();
    *cleaned = outcome.termination == SupervisedTermination::Natural
        && outcome
            .stderr
            .split(|byte| *byte == b'\n')
            .any(|line| line == CLEANED.as_bytes());
    if !*cleaned {
        eprintln!(
            "storage preflight retained on node {node_id}, primary {container}: {}",
            String::from_utf8_lossy(&outcome.stderr)
        );
    }
    assert!(
        *cleaned,
        "filesystem cleanup unproven; installation retained"
    );
    assert!(
        outcome.process == (NativeProcessTermination::Exit { exit_code: 0 }),
        "bounded filesystem preflight failed; owned filesystem removed"
    );
    verify_canary(&outcome.stdout);
}

#[test]
#[ignore = "mechanism preflight only; requires idle owned k3d, imported pins and public CLI"]
fn bounded_full_storage_mechanism_preflight() {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-full-storage").unwrap();
    let project = Id::new("wp026-full-storage-selection").unwrap();
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
            && store.read_project_runtime(&project).unwrap().is_none()
    );
    let original = inventory(None);
    let nodes = node_observations(&[])["items"].as_array().unwrap().clone();
    assert!(
        nodes.len() == 3
            && nodes.iter().all(|node| node["metadata"]["name"]
                .as_str()
                .unwrap()
                .starts_with("k3d-spacesuit-wp026-impl-")
                && node["spec"]["unschedulable"] != true)
    );
    assert_profiles_removed(&original);
    let mut installed = None;
    let mut cordoned = Vec::new();
    let mut cleaned = true;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), false));
        let fixture = installed.as_ref().unwrap();
        let controller = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("controller-0").unwrap(),
                &ObjectName::new("controller").unwrap(),
            )
            .unwrap();
        assert!(
            controller
                .node_name
                .starts_with("k3d-spacesuit-wp026-impl-server-")
        );
        store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version":"1", "project":{"name":project}, "runtime":name,
            "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"deny","private":{"enabled":false}}},
            "network":{"mode":"default-allow"}, "agents":{"codex":{"auto_update":false}}
        })).unwrap()).unwrap();
        register_model_configuration(fixture, configuration, &std::env::current_dir().unwrap());
        for node in nodes
            .iter()
            .filter(|node| node["metadata"]["name"] != controller.node_name)
        {
            assert!(
                node["metadata"]["name"]
                    .as_str()
                    .unwrap()
                    .starts_with("k3d-spacesuit-wp026-impl-agent-")
            );
            cordoned.push(node.clone());
            worker::schedulable(node, true);
        }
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
        let node_name = &current
            .resources
            .physical()
            .unwrap()
            .network
            .binding
            .target
            .node_name;
        assert!(node_name == &controller.node_name);
        let original_node = nodes
            .iter()
            .find(|node| node["metadata"]["name"] == *node_name)
            .unwrap();
        assert!(node_observation(node_name)["metadata"]["uid"] == original_node["metadata"]["uid"]);
        for node in &cordoned {
            worker::schedulable(node, false);
        }
        cordoned.clear();
        filesystem_preflight(fixture, &current, &mut cleaned);
    }));
    let cleanup = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let restored = cordoned
            .iter()
            .map(|node| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    worker::schedulable(node, false)
                }))
                .is_ok()
            })
            .fold(true, |all, current| all & current);
        assert!(
            restored && cleaned,
            "full-storage fixture retained because cleanup is uncertain"
        );
        if load(&store, &name).unwrap().is_some() {
            assert!(remove_command(&name, &["--yes"])["complete"] == true);
        }
        assert!(inventory(None) == original);
        for node in &nodes {
            let observed = node_observation(node["metadata"]["name"].as_str().unwrap());
            assert!(
                observed["metadata"]["uid"] == node["metadata"]["uid"]
                    && observed["spec"] == node["spec"]
            );
        }
        assert!(
            load(&store, &name).unwrap().is_none()
                && store
                    .read_runtime::<KubernetesTarget>(&name)
                    .unwrap()
                    .is_none()
                && store.read_project_runtime(&project).unwrap().is_none()
        );
        assert_profiles_removed(&original);
    }));
    cleanup.expect("full-storage preflight cleanup failed; owned fixture retained");
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
    eprintln!(
        "storage mechanism only: 64Mi ext4, metadata/xattrs, ENOSPC, checked recovery write and cleanup passed; full environment/Controller/Hub durability remains unqualified"
    );
}
