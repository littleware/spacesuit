//! Shared root-owned Codex requirement publication.
use super::*;
use crate::projections::PreparedManagedCodexRequirements;

/// The provider runs this command as root after checking current admission.
pub fn reconcile_managed_requirements(
    requirements: Option<PreparedManagedCodexRequirements>,
    execute: &mut Execute<'_>,
) -> Result<(), ProviderFailure> {
    let command = prepare(requirements)?;
    let mut result = execute(WorkloadGate::Authority, command.arguments, command.input)?;
    use zeroize::Zeroize;
    result.stdout.zeroize();
    result.stderr.zeroize();
    if result.exit_code == Some(0) {
        Ok(())
    } else {
        Err(uncertain())
    }
}

pub(super) fn prepare(
    requirements: Option<PreparedManagedCodexRequirements>,
) -> Result<PublicationCommand, ProviderFailure> {
    let suffix = random_suffix()?;
    let (action, expected, content) = match requirements {
        Some(requirements) => {
            if requirements.content_len() > 64 * 1024 {
                return Err(provider_contract());
            }
            let (digest, content) = requirements.into_parts();
            ("present", digest.as_str()[7..].to_owned(), Some(content))
        }
        None => ("absent", "-".into(), None),
    };
    let argv = strings([
        "/bin/sh",
        "-c",
        CODEX_MANAGED_REQUIREMENTS_SCRIPT,
        "spacesuit-codex-requirements-reconciler",
        action,
        &expected,
        &suffix,
        "/etc/codex/requirements.toml",
        "/var/lib/spacesuit/codex-requirements.sha256",
    ]);
    Ok(PublicationCommand {
        arguments: argv,
        input: content,
    })
}

const CODEX_MANAGED_REQUIREMENTS_SCRIPT: &str = r#"set -eu
action=$1
expected=$2
suffix=$3
target=$4
state=$5
test "$target" = /etc/codex/requirements.toml
test "$state" = /var/lib/spacesuit/codex-requirements.sha256

exists() {
    test -e "$1" || test -L "$1"
}

root_regular() {
    test -f "$1" && test ! -L "$1" && test "$(stat -c %u:%g -- "$1")" = 0:0
}

valid_digest() {
    test "${#1}" -eq 64
    case "$1" in *[!0-9a-f]*) return 1 ;; esac
}

case "$action" in
present)
    valid_digest "$expected"
    test -d /etc
    test ! -L /etc
    if exists /etc/codex; then
        test -d /etc/codex
        test ! -L /etc/codex
        test "$(stat -c %u:%g -- /etc/codex)" = 0:0
    else
        mkdir -m 0755 -- /etc/codex
    fi
    if exists /var/lib/spacesuit; then
        test -d /var/lib/spacesuit
        test ! -L /var/lib/spacesuit
        test "$(stat -c %u:%g -- /var/lib/spacesuit)" = 0:0
    else
        mkdir -m 0700 -- /var/lib/spacesuit
    fi

    target_exists=0
    state_exists=0
    exists "$target" && target_exists=1
    exists "$state" && state_exists=1
    test "$target_exists" -eq "$state_exists"
    if test "$target_exists" -eq 1; then
        root_regular "$target"
        root_regular "$state"
        stored=$(cat -- "$state")
        valid_digest "$stored"
        current=$(sha256sum -- "$target")
        current=${current%% *}
        test "$current" = "$stored"
    fi

    target_stage=/etc/codex/.requirements.toml.spacesuit-stage-$suffix
    state_stage=/var/lib/spacesuit/.codex-requirements.spacesuit-stage-$suffix
    target_backup=/etc/codex/.requirements.toml.spacesuit-backup-$suffix
    state_backup=/var/lib/spacesuit/.codex-requirements.spacesuit-backup-$suffix
    for path in "$target_stage" "$state_stage" "$target_backup" "$state_backup"; do
        ! exists "$path"
    done
    target_replaced=0
    state_replaced=0
    cleanup_present() {
        code=$?
        trap - EXIT HUP INT TERM
        rm -f -- "$target_stage" "$state_stage"
        if test "$code" -ne 0; then
            if test "$target_replaced" -eq 1; then
                if test "$target_exists" -eq 1; then
                    mv -fT -- "$target_backup" "$target" || true
                else
                    rm -f -- "$target"
                fi
            fi
            if test "$state_replaced" -eq 1; then
                if test "$state_exists" -eq 1; then
                    mv -fT -- "$state_backup" "$state" || true
                else
                    rm -f -- "$state"
                fi
            fi
        fi
        rm -f -- "$target_backup" "$state_backup"
        exit "$code"
    }
    trap cleanup_present EXIT HUP INT TERM
    if test "$target_exists" -eq 1; then
        cp --preserve=mode,ownership -- "$target" "$target_backup"
        cp --preserve=mode,ownership -- "$state" "$state_backup"
    fi
    umask 077
    cat > "$target_stage"
    test "$(wc -c < "$target_stage")" -le 65536
    stage_digest=$(sha256sum -- "$target_stage")
    stage_digest=${stage_digest%% *}
    test "$stage_digest" = "$expected"
    chown 0:0 -- "$target_stage"
    chmod 0444 -- "$target_stage"
    printf '%s\n' "$expected" > "$state_stage"
    chown 0:0 -- "$state_stage"
    chmod 0400 -- "$state_stage"
    mv -fT -- "$target_stage" "$target"
    target_replaced=1
    mv -fT -- "$state_stage" "$state"
    state_replaced=1
    ;;
absent)
    if ! exists "$state"; then
        exit 0
    fi
    root_regular "$state"
    root_regular "$target"
    stored=$(cat -- "$state")
    valid_digest "$stored"
    current=$(sha256sum -- "$target")
    current=${current%% *}
    test "$current" = "$stored"
    target_removed=/etc/codex/.requirements.toml.spacesuit-remove-$suffix
    state_removed=/var/lib/spacesuit/.codex-requirements.spacesuit-remove-$suffix
    ! exists "$target_removed"
    ! exists "$state_removed"
    mv -T -- "$target" "$target_removed"
    if ! mv -T -- "$state" "$state_removed"; then
        mv -T -- "$target_removed" "$target" || true
        exit 1
    fi
    rm -f -- "$target_removed" "$state_removed"
    ;;
*)
    exit 64
    ;;
esac
"#;
