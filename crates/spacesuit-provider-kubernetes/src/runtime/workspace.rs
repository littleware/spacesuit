//! Git runs through the existing admitted primary. The Controller retains the
//! resolved plan and publish phase; staging stays on the same workspace disk.
use super::*;
use crate::resources::{WorkspacePhase, WorkspaceProgress};
use serde::Serialize;
use spacesuit_core::{
    backend::{
        ProviderDiagnostic, ProviderFailure, RuntimeTransportAccess, RuntimeWorkspaceRequest,
    },
    projections::SecretBytes,
    workspace::{
        PreparedWorkspace, RefSource, RemoteRefResolution, ResolvedWorkspaceCreation,
        WorkspaceErrorCode, WorkspaceRefKind,
        credentials::{
            WorkspaceCredential, https_authorization_header, select_workspace_credential,
        },
        git::{self, GitCommand, RemoteAcquisition},
    },
};
use zeroize::Zeroizing;

/// The same workspace data without input mounts over its children. This lets
/// acquisition publish beneath explicit projections without writing to sources.
pub(super) const WORKSPACE_STORE: &str = "/spacesuit/workspace";

fn script_argv(script: &str, args: &[&str]) -> Vec<String> {
    [
        "/bin/sh",
        "-c",
        "exec /usr/bin/env -i PATH=\"$PATH\" /bin/bash --noprofile --norc -c \"$@\"",
        "spacesuit-workspace",
        script,
        "spacesuit-workspace",
    ]
    .into_iter()
    .chain(args.iter().copied())
    .map(str::to_owned)
    .collect()
}

fn rejected(code: WorkspaceErrorCode, detail: &'static str, mutated: bool) -> ProviderFailure {
    ProviderFailure {
        diagnostic: Some(ProviderDiagnostic {
            code: code.as_str(),
            detail,
        }),
        retryable: false,
        may_have_mutated: mutated,
    }
}

pub(super) fn credentials(
    request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
) -> Result<Option<WorkspaceCredential>, ProviderFailure> {
    let mut forwarded = request.projections.forwarded_secrets.clone();
    let credential = select_workspace_credential(
        &request.workspace,
        &request.projections.files,
        &mut forwarded,
    )
    .map_err(|_| {
        rejected(
            WorkspaceErrorCode::SourceInvalid,
            "workspace source or selected credential is invalid",
            false,
        )
    })?;
    if !forwarded.is_empty() {
        return Err(rejected(
            WorkspaceErrorCode::SourceInvalid,
            "selected secret has no runtime consumer",
            false,
        ));
    }
    Ok(credential)
}

impl KubernetesRuntimeProvider {
    pub(super) fn acquire_workspace(
        &self,
        effect: &RuntimeEffect<'_>,
        request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
        mut resources: KubernetesResourceSet,
        credential: Option<&WorkspaceCredential>,
    ) -> Result<KubernetesResourceSet, ProviderFailure> {
        if resources
            .workspace_progress()
            .is_some_and(|progress| progress.phase == WorkspacePhase::Ready)
        {
            return Ok(resources);
        }
        let mut progress = if let Some(progress) = resources.workspace_progress() {
            progress.clone()
        } else {
            if resources.mode() == PrivilegeMode::Strong
                || matches!(&request.workspace, PreparedWorkspace::Remote(_))
            {
                self.workspace_storage(&resources, request, "inspect", None)?;
            }
            let plan = match &request.workspace {
                PreparedWorkspace::Local(plan) => plan.clone(),
                PreparedWorkspace::Remote(intent) => {
                    let unresolved = || {
                        rejected(
                            WorkspaceErrorCode::RefNotFound,
                            "configured remote returned no exact selected commit",
                            false,
                        )
                    };
                    let resolution = if let Some(reference) = intent.requested_ref()
                        && reference.kind() == WorkspaceRefKind::Commit
                    {
                        RemoteRefResolution::new(
                            reference.clone(),
                            reference.value(),
                            RefSource::Authored,
                        )
                        .map_err(|_| unresolved())?
                    } else {
                        let output = self.workspace_git(
                            &resources,
                            GitCommand {
                                argv: git::remote_resolution_arguments(intent)
                                    .ok_or_else(unresolved)?,
                                networked: true,
                                mutates: false,
                            },
                            credential,
                        )?;
                        match intent.requested_ref() {
                            Some(reference) => {
                                git::parse_explicit_remote_resolution(&output, reference)
                            }
                            None => git::parse_default_remote_resolution(&output),
                        }
                        .ok_or_else(unresolved)?
                    };
                    intent.resolve(resolution).map_err(|_| unresolved())?
                }
            }
            .for_workspace(resources.workspace_id().as_str())
            .map_err(|_| {
                rejected(
                    WorkspaceErrorCode::SourceInvalid,
                    "workspace plan cannot bind the recorded identity",
                    false,
                )
            })?;
            let progress = WorkspaceProgress {
                plan,
                phase: WorkspacePhase::Acquiring,
            };
            resources = resources.with_workspace_progress(Some(progress.clone()))?;
            self.record_progress(effect, &resources)?;
            progress
        };
        let remote = match (progress.plan.creation(), &request.workspace) {
            (ResolvedWorkspaceCreation::LocalOnly { .. }, PreparedWorkspace::Local(plan))
                if plan
                    .for_workspace(resources.workspace_id().as_str())
                    .ok()
                    .as_ref()
                    == Some(&progress.plan) =>
            {
                None
            }
            (
                ResolvedWorkspaceCreation::Remote {
                    resolved_ref,
                    ref_source,
                    ..
                },
                PreparedWorkspace::Remote(intent),
            ) => {
                let resolution = RemoteRefResolution::new(
                    resolved_ref.selected().clone(),
                    resolved_ref.commit(),
                    *ref_source,
                )
                .map_err(|_| {
                    rejected(
                        WorkspaceErrorCode::SourceInvalid,
                        "recorded workspace resolution is invalid",
                        false,
                    )
                })?;
                if intent
                    .resolve(resolution.clone())
                    .and_then(|plan| plan.for_workspace(resources.workspace_id().as_str()))
                    .ok()
                    .as_ref()
                    != Some(&progress.plan)
                {
                    return Err(rejected(
                        WorkspaceErrorCode::SourceInvalid,
                        "recover the original workspace acquisition before changing its source",
                        false,
                    ));
                }
                Some(RemoteAcquisition {
                    repository: intent.repository().clone(),
                    resolution,
                    shallow: intent.shallow(),
                    depth: intent.depth(),
                    submodules: intent.submodules(),
                    lfs: intent.lfs(),
                })
            }
            _ => {
                return Err(rejected(
                    WorkspaceErrorCode::SourceInvalid,
                    "workspace acquisition differs from its recorded plan",
                    false,
                ));
            }
        };
        let digest = Digest::of_json(&serde_json::json!(&progress.plan)).map_err(|_| {
            rejected(
                WorkspaceErrorCode::SourceInvalid,
                "workspace plan cannot be recorded",
                false,
            )
        })?;
        if progress.phase == WorkspacePhase::Acquiring {
            let path = format!(
                "{WORKSPACE_STORE}/.spacesuit-acquire-{}/tree",
                &digest.as_str()[7..]
            );
            if resources.mode() == PrivilegeMode::Default {
                let steps = match &remote {
                    Some(remote) => {
                        git::remote_acquisition_steps(remote, &path).ok_or_else(|| {
                            rejected(
                                WorkspaceErrorCode::SourceInvalid,
                                "workspace acquisition plan is invalid",
                                false,
                            )
                        })?
                    }
                    None => vec![git::GitStep {
                        command: GitCommand {
                            argv: vec!["init".into(), "--initial-branch=main".into(), path],
                            networked: false,
                            mutates: true,
                        },
                        expected: None,
                    }],
                };
                self.workspace_batch(&resources, request, "acquire", &digest, steps, credential)?;
            } else {
                self.workspace_storage(&resources, request, "begin", Some(&digest))?;
                if let Some(remote) = &remote {
                    if !git::initialize_remote_git(remote, &path, |command| {
                        self.workspace_git(&resources, command, credential)
                    })? {
                        return Err(rejected(
                            WorkspaceErrorCode::RefNotFound,
                            "fetched workspace differs from the recorded exact commit",
                            true,
                        ));
                    }
                } else {
                    self.workspace_git(
                        &resources,
                        GitCommand {
                            argv: vec!["init".into(), "--initial-branch=main".into(), path],
                            networked: false,
                            mutates: true,
                        },
                        None,
                    )?;
                }
                self.workspace_storage(&resources, request, "sync", Some(&digest))?;
            }
            progress.phase = WorkspacePhase::Publishing;
            resources = resources.with_workspace_progress(Some(progress.clone()))?;
            self.record_progress(effect, &resources)?;
        }
        if resources.mode() == PrivilegeMode::Default {
            let steps = remote.as_ref().map_or_else(Vec::new, |remote| {
                git::remote_verification_steps(remote, WORKSPACE_STORE)
            });
            self.workspace_batch(&resources, request, "publish", &digest, steps, None)?;
        } else {
            self.workspace_storage(&resources, request, "publish", Some(&digest))?;
            if let Some(remote) = &remote
                && !git::remote_workspace_matches(remote, WORKSPACE_STORE, |command| {
                    self.workspace_git(&resources, command, None)
                })
            {
                return Err(rejected(
                    WorkspaceErrorCode::RefNotFound,
                    "published workspace differs from its recorded acquisition",
                    true,
                ));
            }
        }
        progress.phase = WorkspacePhase::Ready;
        resources = resources.with_workspace_progress(Some(progress))?;
        self.record_progress(effect, &resources)?;
        Ok(resources)
    }

    fn workspace_git(
        &self,
        resources: &KubernetesResourceSet,
        command: GitCommand,
        credential: Option<&WorkspaceCredential>,
    ) -> Result<Vec<u8>, ProviderFailure> {
        let bytes = prepare_git_input(&command, credential, None)?;
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        let result = self.captured(
            &selected,
            &script_argv(GIT_SCRIPT, &[]),
            bytes,
            64 * 1024,
            Duration::from_secs(300),
        )?;
        if result.exit_code != Some(0) {
            return Err(rejected(
                WorkspaceErrorCode::RefNotFound,
                "configured workspace Git command failed",
                command.mutates,
            ));
        }
        Ok(result.stdout)
    }

    fn workspace_batch(
        &self,
        resources: &KubernetesResourceSet,
        request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
        action: &str,
        digest: &Digest,
        steps: Vec<git::GitStep>,
        credential: Option<&WorkspaceCredential>,
    ) -> Result<(), ProviderFailure> {
        // Each Git command previously had 300 seconds; acquisition also runs
        // the existing begin/sync storage commands, publication one command.
        let storage_seconds = if action == "acquire" { 120 } else { 60 };
        let timeout = Duration::from_secs(300 * steps.len() as u64 + storage_seconds);
        let targets = request
            .projections
            .mounts
            .iter()
            .filter_map(|mount| mount.target_path().strip_prefix("/workspace/"))
            .collect::<Vec<_>>();
        let mut input = Zeroizing::new(b"{\"targets\":".to_vec());
        serde_json::to_writer(&mut *input, &targets).map_err(|_| {
            rejected(
                WorkspaceErrorCode::SourceInvalid,
                "workspace projection targets are invalid",
                false,
            )
        })?;
        input.extend_from_slice(b",\"steps\":[");
        for (index, step) in steps.into_iter().enumerate() {
            if index > 0 {
                input.push(b',');
            }
            input.extend_from_slice(&prepare_git_input(
                &step.command,
                credential,
                step.expected.as_ref(),
            )?);
        }
        input.extend_from_slice(b"]}");
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        let result = self.captured(
            &selected,
            &script_argv(
                WORKSPACE_BATCH_SCRIPT,
                &[
                    action,
                    WORKSPACE_STORE,
                    &digest.as_str()[7..],
                    STORAGE_SCRIPT,
                    GIT_SCRIPT,
                ],
            ),
            input,
            1024,
            timeout,
        )?;
        match result.exit_code {
            Some(0) => Ok(()),
            Some(73) => Err(rejected(
                WorkspaceErrorCode::TargetOccupied,
                "workspace target is occupied",
                true,
            )),
            Some(75) => Err(rejected(
                WorkspaceErrorCode::RefNotFound,
                "workspace differs from its recorded acquisition",
                true,
            )),
            _ => Err(rejected(
                WorkspaceErrorCode::StorageUnavailable,
                "workspace batch did not complete safely",
                true,
            )),
        }
    }

    fn workspace_storage(
        &self,
        resources: &KubernetesResourceSet,
        request: &RuntimeWorkspaceRequest<KubernetesResourceSet>,
        action: &str,
        digest: Option<&Digest>,
    ) -> Result<(), ProviderFailure> {
        let targets = request
            .projections
            .mounts
            .iter()
            .filter_map(|mount| mount.target_path().strip_prefix("/workspace/"))
            .collect::<Vec<_>>();
        let input = Zeroizing::new(serde_json::to_vec(&targets).map_err(|_| {
            rejected(
                WorkspaceErrorCode::SourceInvalid,
                "workspace projection targets are invalid",
                false,
            )
        })?);
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        let result = self.captured(
            &selected,
            &script_argv(
                STORAGE_SCRIPT,
                &[
                    action,
                    WORKSPACE_STORE,
                    digest.map_or("", |digest| &digest.as_str()[7..]),
                ],
            ),
            input,
            1024,
            Duration::from_secs(60),
        )?;
        if result.exit_code == Some(0) {
            return Ok(());
        }
        Err(rejected(
            if result.exit_code == Some(73) {
                WorkspaceErrorCode::TargetOccupied
            } else {
                WorkspaceErrorCode::StorageUnavailable
            },
            match action {
                "inspect" => "workspace target inspection failed",
                "begin" => "owned workspace staging could not be prepared",
                "sync" => "workspace acquisition could not be flushed to storage",
                _ => "workspace publication could not be completed safely",
            },
            action != "inspect",
        ))
    }
}

fn prepare_git_input(
    command: &GitCommand,
    credential: Option<&WorkspaceCredential>,
    expected: Option<&git::GitExpectedOutput>,
) -> Result<Zeroizing<Vec<u8>>, ProviderFailure> {
    let credential = credential.filter(|_| command.networked);
    let header = match credential {
        Some(WorkspaceCredential::Https { token, .. }) => Some(
            https_authorization_header(token.try_clone().map_err(|_| {
                rejected(
                    WorkspaceErrorCode::SourceInvalid,
                    "selected Git credential is unavailable",
                    false,
                )
            })?)
            .map_err(|_| {
                rejected(
                    WorkspaceErrorCode::SourceInvalid,
                    "selected Git credential is invalid",
                    false,
                )
            })?,
        ),
        _ => None,
    };
    let (host, key, known_hosts) = match credential {
        Some(WorkspaceCredential::Https { authority, .. }) => {
            (Some(authority.as_str()), None, None)
        }
        Some(WorkspaceCredential::Ssh {
            host,
            key,
            known_hosts,
            ..
        }) => (
            Some(host.as_str()),
            Some(SecretInput(key)),
            Some(SecretInput(known_hosts)),
        ),
        None => (None, None, None),
    };
    let input = GitInput {
        argv: &command.argv,
        mutates: command.mutates,
        host,
        header: header.as_ref().map(SecretInput),
        key,
        known_hosts,
        expected,
    };
    let mut bytes = Zeroizing::new(Vec::new());
    serde_json::to_writer(&mut *bytes, &input).map_err(|_| {
        rejected(
            WorkspaceErrorCode::SourceInvalid,
            "Git command cannot be prepared",
            false,
        )
    })?;
    Ok(bytes)
}

struct SecretInput<'a>(&'a SecretBytes);
impl Serialize for SecretInput<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.expose(|value| serializer.serialize_bytes(value))
    }
}
#[derive(Serialize)]
struct GitInput<'a> {
    argv: &'a [String],
    mutates: bool,
    host: Option<&'a str>,
    header: Option<SecretInput<'a>>,
    key: Option<SecretInput<'a>>,
    known_hosts: Option<SecretInput<'a>>,
    expected: Option<&'a git::GitExpectedOutput>,
}

const GIT_SCRIPT: &str = r#"
set -euo pipefail
umask 077
task_tmp=$(mktemp -d /tmp/spacesuit-git-XXXXXXXX)
trap 'rm -rf -- "$task_tmp"' EXIT
trap 'exit 130' HUP INT TERM
input=$(cat)
readarray -d '' -t arguments < <(printf '%s' "$input" | jq -j '.argv[] | ., "\u0000"')
export HOME="$task_tmp" GIT_TERMINAL_PROMPT=0 GIT_LFS_SKIP_SMUDGE=1
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
if printf '%s' "$input" | jq -e '.header != null' >/dev/null; then
    host=$(printf '%s' "$input" | jq -er '.host')
    export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0="http.https://$host/.extraHeader"
    GIT_CONFIG_VALUE_0=$(printf '%s' "$input" | jq -r '.header | implode')
    export GIT_CONFIG_VALUE_0
fi
decode_bytes() {
    local byte octal
    while IFS= read -r byte; do
        printf -v octal '%03o' "$byte"
        printf '%b' "\\$octal"
    done < <(printf '%s' "$input" | jq -r "$1[]")
}
if printf '%s' "$input" | jq -e '.key != null' >/dev/null; then
    host=$(printf '%s' "$input" | jq -er '.host')
    decode_bytes .key > "$task_tmp/identity"
    decode_bytes .known_hosts > "$task_tmp/known_hosts"
    printf 'Host %s\n  IdentityFile %s/identity\nHost *\n  IdentityFile none\n  IdentitiesOnly yes\n  IdentityAgent none\n  BatchMode yes\n  UserKnownHostsFile %s/known_hosts\n  GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking yes\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n  UpdateHostKeys no\n' "$host" "$task_tmp" "$task_tmp" > "$task_tmp/config"
    chmod 0400 "$task_tmp/identity" "$task_tmp/known_hosts" "$task_tmp/config"
    export GIT_SSH_COMMAND="ssh -F $task_tmp/config"
fi
cd "$task_tmp"
command=(timeout --signal=TERM --kill-after=5 270 git -c credential.helper= -c core.askPass= -c core.hooksPath=/dev/null -c http.followRedirects=false "${arguments[@]}")
if printf '%s' "$input" | jq -e '.mutates' >/dev/null; then
    "${command[@]}" </dev/null >/dev/null 2>/dev/null
elif printf '%s' "$input" | jq -e '.expected != null' >/dev/null; then
    "${command[@]}" </dev/null 2>/dev/null | head -c 65537 > "$task_tmp/output"
    test "$(stat -c %s -- "$task_tmp/output")" -le 65536
    printf '%s' "$input" | jq -e --rawfile actual "$task_tmp/output" '
        def trim: gsub("^[\u0009-\u000d ]+|[\u0009-\u000d ]+$"; "");
        if .expected.kind == "exact" then ($actual | trim) == .expected.value
        elif .expected.kind == "clean-submodules" then
            all($actual | split("\n")[]; (trim | test("^[-+U]") | not))
        else false end' >/dev/null
else
    "${command[@]}" </dev/null 2>/dev/null
fi
"#;

const WORKSPACE_BATCH_SCRIPT: &str = r#"set -euo pipefail
umask 077
action=$1
root=$2
key=$3
storage_script=$4
git_script=$5
batch=$(mktemp -d /tmp/spacesuit-workspace-XXXXXXXX)
trap 'rm -rf -- "$batch"' EXIT
trap 'exit 130' HUP INT TERM
input=$(cat)
printf '%s' "$input" | jq -c '.targets' > "$batch/targets"
storage() { /bin/bash --noprofile --norc -c "$storage_script" spacesuit-workspace "$1" "$root" "$key" < "$batch/targets"; }
case "$action" in
    acquire) storage begin ;;
    publish) storage publish ;;
    *) exit 73 ;;
esac
printf '%s' "$input" | jq -c '.steps[]' > "$batch/steps"
while IFS= read -r step; do
    # Do not invoke Git inside an if/! condition: it would disable errexit
    # inside the existing command's subshell and could hide failed checks.
    printf '%s' "$step" | /bin/bash --noprofile --norc -c "$git_script" spacesuit-workspace-git || exit 75
done < "$batch/steps"
if [ "$action" = acquire ]; then storage sync; fi
"#;

const STORAGE_SCRIPT: &str = r#"
set -Eeuo pipefail
trap 'exit 74' ERR
shopt -s dotglob nullglob
action=$1
root=$2
key=$3
stage=$root/.spacesuit-acquire-$key
tree=$stage/tree
readarray -d '' -t targets < <(jq -j '.[] | ., "\u0000"')
directory() { [[ -d "$1" && ! -L "$1" ]] || exit 73; }
absent() { [[ ! -e "$1" && ! -L "$1" ]]; }
selected() {
    local target
    for target in "${targets[@]}"; do
        if [[ "$1" == "$target" ]]; then return 0; fi
    done
    return 1
}
parent() {
    local target
    for target in "${targets[@]}"; do
        if [[ "$target" == "$1" || "$target" == "$1/"* ]]; then return 0; fi
    done
    return 1
}
scaffold() {
    local path=$1 relative=$2 child
    if [[ -d "$path" && ! -L "$path" ]] && parent "$relative"; then
        for child in "$path"/*; do scaffold "$child" "$relative/${child##*/}"; done
    elif [[ -f "$path" && ! -L "$path" && ! -s "$path" ]] && selected "$relative"; then
        :
    else
        exit 73
    fi
}
owner() {
    directory "$stage"
    [[ -f "$stage/owner" && ! -L "$stage/owner" ]] || exit 73
    [[ $(stat -c %s -- "$stage/owner") == 64 && $(cat -- "$stage/owner") == "$key" ]] || exit 73
}
move_new() {
    mv --no-clobber --no-target-directory -- "$1" "$2"
    absent "$1" || exit 73
}
publish() {
    local source=$1 target=$2 child
    if absent "$target"; then
        move_new "$source" "$target"
    elif [[ -d "$source" && ! -L "$source" && -d "$target" && ! -L "$target" ]]; then
        for child in "$source"/*; do publish "$child" "$target/${child##*/}"; done
        rmdir -- "$source"
    elif [[ -f "$target" && ! -L "$target" && ! -s "$target" ]] && selected "${target#"$root"/}"; then
        mv --no-target-directory -- "$source" "$target"
    else
        exit 73
    fi
}
directory "$root"
case "$action" in
    inspect)
        for path in "$root"/*; do scaffold "$path" "${path##*/}"; done
        ;;
    begin)
        for path in "$root"/*; do
            if [[ "$path" != "$stage" ]]; then scaffold "$path" "${path##*/}"; fi
        done
        if absent "$stage"; then mkdir -m 0700 -- "$stage"; fi
        directory "$stage"
        entries=("$stage"/*)
        if [[ ${#entries[@]} == 0 ]]; then
            (set -o noclobber; printf '%s' "$key" > "$stage/owner")
            sync -f "$stage"
        fi
        owner
        if ! absent "$tree"; then directory "$tree"; rm -rf -- "$tree"; fi
        sync -f "$root"
        ;;
    sync)
        owner
        directory "$tree/.git"
        sync -f "$root"
        ;;
    publish)
        if absent "$root/.git"; then
            owner
            directory "$tree/.git"
            for path in "$tree"/*; do
                if [[ ${path##*/} != .git ]]; then publish "$path" "$root/${path##*/}"; fi
            done
            move_new "$tree/.git" "$root/.git"
            sync -f "$root"
        else
            directory "$root/.git"
        fi
        if ! absent "$stage"; then
            directory "$stage"
            if ! absent "$tree"; then rmdir -- "$tree"; fi
            if ! absent "$stage/owner"; then owner; rm -- "$stage/owner"; fi
            rmdir -- "$stage"
        fi
        sync -f "$root"
        ;;
    *) exit 73 ;;
esac
"#;

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;
