//! TC-CON-BACKEND-KUBERNETES-001 / K11: actual offline filesystem replacement.
use super::SEED_SCRIPT;
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
#[ignore = "requires explicit Docker context and the built Spacesuit base image"]
fn offline_image_refresh_preserves_data_and_recovers_interrupted_filesystem_steps() {
    for (mode, storage) in [("default", "container"), ("strong", "volume")] {
        assert_eq!(
            run_fixture(mode, storage, HARNESS),
            "refresh and recovery passed\n"
        );
    }
}

#[test]
#[ignore = "requires explicit Docker context and the built Spacesuit base image"]
fn offline_storage_transfer_preserves_data_and_recovers_each_direction() {
    for mode in ["default", "strong"] {
        assert_eq!(
            run_fixture(mode, "container", TRANSFER_HARNESS),
            "storage transfer passed\n"
        );
    }
}

fn run_fixture(mode: &str, storage: &str, harness: &str) -> String {
    let context = std::env::var("SPACESUIT_WP026_DOCKER_CONTEXT").unwrap();
    let image = std::env::var("SPACESUIT_WP026_BASE_IMAGE").unwrap();
    let script = format!(
        "set -eu\ncat > /run/seed.sh <<'SPACESUIT_SEED_SCRIPT'\n{SEED_SCRIPT}\nSPACESUIT_SEED_SCRIPT\n{harness}"
    );
    let mut child = Command::new("docker")
        .args([
            "--context",
            &context,
            "run",
            "--rm",
            "--network",
            "none",
            "--read-only",
            "--user",
            "0:0",
            "--interactive",
            "--tmpfs",
            "/seed:size=2g",
            "--tmpfs",
            "/run:exec,size=8m",
            "--tmpfs",
            "/spacesuit/seed:size=32m",
            "--entrypoint",
            "/bin/sh",
            &image,
            "-s",
            "--",
            mode,
            storage,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{mode}/{storage}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

const HARNESS: &str = r#"
mode=$1
storage=$2
if test "$storage" = volume; then
    mkdir /spacesuit/seed/workspace /spacesuit/seed/codex-home
    workspace=/spacesuit/seed/workspace/data
    codex=/spacesuit/seed/codex-home/data
    failures=copy
    previous=volume
else
    workspace=/seed/data/workspace
    codex=/seed/data/home/developer/.codex
    failures='park copy restore'
    previous=environment
fi
/bin/sh /run/seed.sh initial developer "$mode" initial no image image
git -C "$workspace" init -q
printf 'acknowledged workspace\000\377\n' > "$workspace/sentinel"
printf 'acknowledged Codex state\000\377\n' > "$codex/sentinel"
chown 1000:1000 "$workspace/sentinel" "$codex/sentinel"
chmod 0640 "$workspace/sentinel" "$codex/sentinel"
sha256sum "$workspace/sentinel" "$workspace/.git/HEAD" "$codex/sentinel" "$codex/spacesuit-ssh/host_key" > /run/expected
stat -c '%i %a %u:%g' "$workspace" "$workspace/sentinel" "$workspace/.git" "$codex" "$codex/sentinel" > /run/metadata
sync -f /seed
sync -f /spacesuit/seed
verify() {
    sha256sum -c /run/expected >/dev/null
    stat -c '%i %a %u:%g' "$workspace" "$workspace/sentinel" "$workspace/.git" "$codex" "$codex/sentinel" > /run/actual
    cmp /run/metadata /run/actual
    test ! -e /seed/.replacement
    if test "$mode" = default; then cmp /etc/os-release /seed/data/etc/os-release; fi
}
mkdir /run/fault-bin
cat > /run/fault-bin/cp <<'COPY'
#!/bin/sh
set -eu
/usr/bin/cp "$@"
if test -f /run/fail-at && test "$(cat /run/fail-at)" = copy; then
    rm /run/fail-at
    exit 73
fi
COPY
cat > /run/fault-bin/mv <<'MOVE'
#!/bin/sh
set -eu
/usr/bin/mv "$@"
if test -f /run/fail-at && test "$1" = --; then
    failure=$(cat /run/fail-at)
    if { test "$failure" = park && test "$2" = /seed/data/workspace; } ||
       { test "$failure" = restore && test "$2" = /seed/.replacement/workspace; }; then
        rm /run/fail-at
        exit 73
    fi
fi
MOVE
chmod 0755 /run/fault-bin/cp /run/fault-bin/mv
export PATH=/run/fault-bin:$PATH
current=initial
for failure in $failures; do
    touch /seed/data/opt/removed-by-refresh
    printf '%s' "$failure" > /run/fail-at
    if /bin/sh /run/seed.sh "$failure" developer "$mode" "$failure" yes "$previous" "$previous"; then
        printf 'expected interruption at %s\n' "$failure" >&2
        exit 1
    fi
    test ! -f /run/fail-at
    test "$(cat /seed/.image)" = "$current"
    test "$(cat /seed/.replacement/operation)" = "$failure"
    /bin/sh /run/seed.sh "$failure" developer "$mode" "$failure" yes "$previous" "$previous"
    verify
    test ! -f /seed/data/opt/removed-by-refresh
    test "$(cat /seed/.image)" = "$failure"
    test "$(cat /seed/.image-operation)" = "$failure"
    current=$failure
done
# A lost completion reply must not reset changes made after the successful seed.
touch /seed/data/opt/kept-after-completion
/bin/sh /run/seed.sh "$current" developer "$mode" "$current" yes "$previous" "$previous"
test -f /seed/data/opt/kept-after-completion
verify
# Mode changes use the same image and keep both acknowledged data scopes.
for transition in first return; do
    if test "$mode" = strong; then mode=default; else mode=strong; fi
    operation=mode-$transition
    printf copy > /run/fail-at
    if /bin/sh /run/seed.sh "$current" developer "$mode" "$operation" yes "$previous" "$previous"; then
        printf 'expected mode-change interruption\n' >&2
        exit 1
    fi
    test ! -f /run/fail-at
    /bin/sh /run/seed.sh "$current" developer "$mode" "$operation" yes "$previous" "$previous"
    verify
    if test "$mode" = strong; then
        test "$(cat /seed/.layout.json)" = '["home","opt","workspace"]'
        test ! -d /seed/data/etc
    else
        test -d /seed/data/etc
    fi
    touch /seed/data/opt/kept-after-mode-change
    /bin/sh /run/seed.sh "$current" developer "$mode" "$operation" yes "$previous" "$previous"
    test -f /seed/data/opt/kept-after-mode-change
    verify
done
printf 'refresh and recovery passed\n'
"#;

const TRANSFER_HARNESS: &str = r#"
mode=$1
workspace=/seed/data/workspace
codex=/seed/data/home/developer/.codex
/bin/sh /run/seed.sh initial developer "$mode" initial no image image
git -C "$workspace" init -q
printf 'acknowledged workspace\000\377\n' > "$workspace/sentinel"
printf 'acknowledged Codex state\000\377\n' > "$codex/sentinel"
chown 1000:1000 "$workspace/sentinel" "$codex/sentinel"
chmod 0640 "$workspace/sentinel" "$codex/sentinel"
snapshot() {
    (cd "$workspace"; sha256sum sentinel .git/HEAD; stat -c '%a %u:%g' . sentinel .git)
    (cd "$codex"; sha256sum sentinel spacesuit-ssh/host_key; stat -c '%a %u:%g' . sentinel spacesuit-ssh/host_key)
}
snapshot > /run/expected
touch /seed/data/opt/spacesuit/preserved-tool
verify() {
    snapshot > /run/actual
    cmp /run/expected /run/actual
    test ! -e /seed/.replacement
}
mkdir /run/fault-bin
cat > /run/fault-bin/cp <<'COPY'
#!/bin/sh
set -eu
/usr/bin/cp "$@"
if test -f /run/fail-at && test "$(cat /run/fail-at)" = copy; then
    printf 'incomplete copy' > "$4/sentinel"
    rm /run/fail-at
    exit 73
fi
COPY
cat > /run/fault-bin/mv <<'MOVE'
#!/bin/sh
set -eu
/usr/bin/mv "$@"
if test -f /run/fail-at && test "$1" = --; then
    failure=$(cat /run/fail-at)
    if { test "$failure" = park && test "$2" = /seed/data/workspace; } ||
       { test "$failure" = publish && test "$2" = /spacesuit/seed/workspace/data.pending; } ||
       { test "$failure" = restore && test "$2" = /seed/.replacement/codex-home; }; then
        rm /run/fail-at
        exit 73
    fi
fi
MOVE
chmod 0755 /run/fault-bin/cp /run/fault-bin/mv
export PATH=/run/fault-bin:$PATH
interrupt() {
    failure=$1
    shift
    printf '%s' "$failure" > /run/fail-at
    if /bin/sh /run/seed.sh "$@"; then
        printf 'expected storage interruption at %s\n' "$failure" >&2
        exit 1
    fi
    test ! -f /run/fail-at
}
# Embedded workspace to a volume: interruption before, during and after copying.
mkdir /spacesuit/seed/workspace
for failure in park copy publish; do
    interrupt "$failure" initial developer "$mode" workspace-volume no environment environment
done
/bin/sh /run/seed.sh initial developer "$mode" workspace-volume no environment environment
workspace=/spacesuit/seed/workspace/data
verify
test ! -e /seed/data/workspace
mkdir /spacesuit/seed/codex-home
/bin/sh /run/seed.sh initial developer "$mode" codex-volume no volume environment
codex=/spacesuit/seed/codex-home/data
verify
test ! -e /seed/data/home/developer/.codex
# Old volumes remain intact until the Controller commits the durable successor.
mv /spacesuit/seed/workspace /spacesuit/seed/previous-workspace
interrupt copy initial developer "$mode" workspace-embedded no volume volume
/bin/sh /run/seed.sh initial developer "$mode" workspace-embedded no volume volume
workspace=/seed/data/workspace
verify
cmp "$workspace/sentinel" /spacesuit/seed/previous-workspace/data/sentinel
printf 'acknowledged after transfer\n' >> "$workspace/sentinel"
snapshot > /run/expected
/bin/sh /run/seed.sh initial developer "$mode" workspace-embedded no volume volume
verify
rm -rf -- /spacesuit/seed/previous-workspace
mv /spacesuit/seed/codex-home /spacesuit/seed/previous-codex-home
interrupt restore initial developer "$mode" codex-embedded no environment volume
/bin/sh /run/seed.sh initial developer "$mode" codex-embedded no environment volume
codex=/seed/data/home/developer/.codex
verify
cmp "$codex/sentinel" /spacesuit/seed/previous-codex-home/data/sentinel
test -f /seed/data/opt/spacesuit/preserved-tool
rm -rf -- /spacesuit/seed/previous-codex-home
# A simultaneous image refresh protects embedded data before transferring it.
mkdir /spacesuit/seed/workspace
/bin/sh /run/seed.sh successor developer "$mode" image-and-storage yes environment environment
workspace=/spacesuit/seed/workspace/data
verify
test ! -f /seed/data/opt/spacesuit/preserved-tool
printf 'storage transfer passed\n'
"#;
