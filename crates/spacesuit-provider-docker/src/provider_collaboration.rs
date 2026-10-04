//! Verified fixed payload deployment inside existing owned containers.
//! Implements WP-022 / TC-SEC-RADIO-005; no room or provider policy.
use super::*;
use spacesuit_collaboration_protocol::{
    self as wire,
    payload::{Architecture, Bundle, COMMAND_NAME, Descriptor, SKILL_NAME, WORKER_NAME},
};

// All directories and file names come from this closed implementation. The
// archive contains only regular files generated from a completely verified
// bundle. No supplied archive, path or shell fragment crosses this boundary.
const DEPLOY: &str = r#"set -eu
umask 077
root=$1
release=$2
role=$3
operation=$4
shift 4
uid=$(id -u)
case "$role:$root" in
hub:/var/lib/spacesuit/state/collaboration) test "$uid" = 10001; mode=700;;
agent:/opt/spacesuit/collaboration) test "$uid" = 0; mode=755;;
*) exit 70;;
esac
case "$release" in *[!0-9a-f]*|'') exit 70;; esac
test "${#release}" = 64
parent=${root%/*}
ancestor=$parent
while test "$ancestor" != /; do
  test -d "$ancestor"
  test ! -L "$ancestor"
  owner=$(stat -c %u -- "$ancestor")
  test "$owner" = 0 || test "$owner" = "$uid"
  permissions=$(stat -c %a -- "$ancestor")
  test "$((0$permissions & 0022))" = 0
  ancestor=${ancestor%/*}; test -n "$ancestor" || ancestor=/
done
ownership=$parent/.collaboration-owner
if test -e "$ownership" || test -L "$ownership"; then
  test -f "$ownership"
  test ! -L "$ownership"
  test "$(stat -c %u -- "$ownership")" = "$uid"
  test "$(stat -c %h -- "$ownership")" = 1
  test "$(stat -c %a -- "$ownership")" = 600
  test "$(cat -- "$ownership")" = spacesuit-collaboration-v1
else
  # The adjacent ownership journal survives interruption before the directory
  # marker exists and after it is removed. Never adopt an unowned destination.
  test ! -e "$root"
  test ! -L "$root"
  test "$operation" = install || exit 0
  (set -C; printf '%s\n' spacesuit-collaboration-v1 > "$ownership")
fi
if test ! -e "$root"; then
  if test "$operation" = remove; then rm -- "$ownership"; exit 0; fi
  mkdir -m "$mode" -- "$root"
fi
test -d "$root"
test ! -L "$root"
test "$(stat -c %u -- "$root")" = "$uid"
test "$(stat -c %a -- "$root")" = "$mode"
if test ! -e "$root/.owner" && test ! -L "$root/.owner"; then
  test "$(find "$root" -mindepth 1 -maxdepth 1 | wc -l)" = 0
  printf '%s\n' spacesuit-collaboration-v1 > "$root/.owner"
fi
test -f "$root/.owner"
test ! -L "$root/.owner"
test "$(stat -c %h -- "$root/.owner")" = 1
test "$(stat -c %u -- "$root/.owner")" = "$uid"
test "$(cat -- "$root/.owner")" = spacesuit-collaboration-v1
check_file() {
  file=$1; expected=$2; bytes=$3; perms=$4
  test -f "$file"
  test ! -L "$file"
  test "$(stat -c %h -- "$file")" = 1
  test "$(stat -c %u -- "$file")" = "$uid"
  test "$(stat -c %s -- "$file")" = "$bytes"
  test "$(stat -c %a -- "$file")" = "$perms"
  actual=$(sha256sum -- "$file"); actual=${actual%% *}
  test "$actual" = "$expected"
}
check_generation() {
  directory=$1
  test -d "$directory"
  test ! -L "$directory"
  test "$(stat -c %u -- "$directory")" = "$uid"
  test -f "$directory/.inventory"
  test ! -L "$directory/.inventory"
  test "$(stat -c %u -- "$directory/.inventory")" = "$uid"
  test "$(stat -c %h -- "$directory/.inventory")" = 1
  test "$(stat -c %s -- "$directory/.inventory")" -le 1024
  count=0
  while read -r name hash bytes perms; do
    case "$role:$name" in hub:spacesuit-collaboration-worker|agent:spacesuit-collaborate|agent:SKILL.md|*:descriptor.json) :;; *) exit 70;; esac
    case "$hash" in *[!0-9a-f]*|'') exit 70;; esac
    test "${#hash}" = 64
    case "$bytes:$perms" in *[!0-9:]*|'') exit 70;; esac
    check_file "$directory/$name" "$hash" "$bytes" "$perms"
    count=$((count + 1))
  done < "$directory/.inventory"
  test "$count" -ge 2
  test "$count" -le 3
  actual=$(find "$directory" -mindepth 1 -maxdepth 1 | wc -l)
  test "$actual" -eq "$((count + 1))"
}
remove_generation() {
  # The inventory is retained until all files have gone, so interrupted
  # removal is idempotent and still rejects unrelated directory entries.
  directory=$1
  test -d "$directory"
  test ! -L "$directory"
  test "$(stat -c %u -- "$directory")" = "$uid"
  if test ! -e "$directory/.inventory" && test ! -L "$directory/.inventory"; then
    test "$(find "$directory" -mindepth 1 -maxdepth 1 | wc -l)" = 0
    rmdir -- "$directory"
    return
  fi
  test -f "$directory/.inventory"
  test ! -L "$directory/.inventory"
  test "$(stat -c %u -- "$directory/.inventory")" = "$uid"
  test "$(stat -c %h -- "$directory/.inventory")" = 1
  test "$(stat -c %s -- "$directory/.inventory")" -le 1024
  for file in "$directory"/* "$directory"/.[!.]*; do
    test -e "$file" || test -L "$file" || continue
    case "${file##*/}" in .inventory) continue;; esac
    found=false
    while read -r name hash bytes perms; do
      case "$role:$name" in hub:spacesuit-collaboration-worker|agent:spacesuit-collaborate|agent:SKILL.md|*:descriptor.json) :;; *) exit 70;; esac
      if test "${file##*/}" = "$name"; then check_file "$file" "$hash" "$bytes" "$perms"; found=true; fi
    done < "$directory/.inventory"
    test "$found" = true
  done
  while read -r name hash bytes perms; do test ! -e "$1/$name" || rm -- "$1/$name"; done < "$1/.inventory"
  rm -- "$1/.inventory"
  rmdir -- "$1"
}
active=
if test -e "$root/.active"; then
  test -f "$root/.active"
  test ! -L "$root/.active"
  test "$(stat -c %u -- "$root/.active")" = "$uid"
  test "$(stat -c %h -- "$root/.active")" = 1
  test "$(stat -c %s -- "$root/.active")" -le 65
  active=$(cat -- "$root/.active")
  case "$active" in *[!0-9a-f]*|'') exit 70;; esac
  test "${#active}" = 64
fi
if test -e "$root/.active-new" || test -L "$root/.active-new"; then
  test -f "$root/.active-new"
  test ! -L "$root/.active-new"
  test "$(stat -c %u -- "$root/.active-new")" = "$uid"
  test "$(stat -c %h -- "$root/.active-new")" = 1
  test "$(stat -c %s -- "$root/.active-new")" -le 65
  rm -- "$root/.active-new"
fi
for entry in "$root"/* "$root"/.[!.]*; do
  test -e "$entry" || test -L "$entry" || continue
  name=${entry##*/}
  case "$name" in .owner|.active) continue;; esac
  case "$name" in *[!0-9a-f]*|'') exit 70;; esac
  test "${#name}" = 64
  if test "$operation" = remove || { test "$name" != "$active" && test "$name" != "$release"; }; then
    remove_generation "$entry"
  fi
done
if test "$operation" = remove; then
  test ! -e "$root/.active" || rm -- "$root/.active"
  rm -- "$root/.owner"
  rmdir -- "$root"
  rm -- "$ownership"
  exit 0
fi
test "$operation" = install
directory=$root/$release
# This inventory comes only from the verified release bundle. It also
# identifies each possible partial file after an interrupted tar extraction.
inventory=$(while test "$#" -gt 0; do
  printf '%s %s %s %s\n' "$1" "$2" "$3" "$4"; shift 4
done)
if test -e "$directory"; then
  test -d "$directory"
  test ! -L "$directory"
  test "$(stat -c %u -- "$directory")" = "$uid"
  if test "$active" = "$release"; then
    check_generation "$directory"
    test "$(cat -- "$directory/.inventory")" = "$inventory"
  else
    for file in "$directory"/* "$directory"/.[!.]*; do
      test -e "$file" || test -L "$file" || continue
      test -f "$file"
      test ! -L "$file"
      test "$(stat -c %u -- "$file")" = "$uid"
      test "$(stat -c %h -- "$file")" = 1
      case "$role:${file##*/}" in
        hub:spacesuit-collaboration-worker) maximum=16777216;;
        agent:spacesuit-collaborate) maximum=2097152;;
        agent:SKILL.md) maximum=32768;;
        *:descriptor.json) maximum=4096;;
        *:.inventory) maximum=1024;;
        *) exit 70;;
      esac
      test "$(stat -c %s -- "$file")" -le "$maximum"
      rm -- "$file"
    done
    rmdir -- "$directory"
  fi
fi
if test ! -e "$directory"; then
  mkdir -m 700 -- "$directory"
  printf '%s\n' "$inventory" > "$directory/.inventory"
  tar --extract --no-same-owner --no-same-permissions --file - --directory "$directory"
  while read -r name hash bytes perms; do
    chmod "$perms" -- "$directory/$name"
    check_file "$directory/$name" "$hash" "$bytes" "$perms"
  done < "$directory/.inventory"
  chmod "$mode" -- "$directory"
  check_generation "$directory"
else
  # Drain the fixed archive so the Docker exec writer can finish normally.
  cat > /dev/null
fi
# A descriptor is activated only after the complete generation verifies.
test ! -e "$root/.active-new"
test ! -L "$root/.active-new"
printf '%s\n' "$release" > "$root/.active-new"
mv -T -- "$root/.active-new" "$root/.active"
"#;

const SKILL: &str = r#"set -eu
umask 077
home=$1
operation=$2
expected=$3
uid=$(id -u)
test -d "$home"
test ! -L "$home"
ancestor=$home
while test "$ancestor" != /; do
  test -d "$ancestor"
  test ! -L "$ancestor"
  owner=$(stat -c %u -- "$ancestor")
  test "$owner" = 0 || test "$owner" = "$uid"
  permissions=$(stat -c %a -- "$ancestor")
  test "$((0$permissions & 0022))" = 0
  ancestor=${ancestor%/*}; test -n "$ancestor" || ancestor=/
done
test "$(stat -c %u -- "$home")" = "$(id -u)"
skills=$home/skills
test ! -L "$skills"
if test ! -e "$skills"; then test "$operation" = install || exit 0; mkdir -m 700 -- "$skills"; fi
test -d "$skills"
directory=$skills/spacesuit-collaboration
test ! -L "$directory"
if test ! -e "$directory"; then test "$operation" = install || exit 0; mkdir -m 700 -- "$directory"; fi
test -d "$directory"
test "$(stat -c %u -- "$directory")" = "$(id -u)"
for file in "$directory"/* "$directory"/.[!.]*; do
  test -e "$file" || test -L "$file" || continue
  case "${file##*/}" in SKILL.md|.owner|.owner-new|.new) :;; *) exit 70;; esac
  test -f "$file"
  test ! -L "$file"
  test "$(stat -c %u -- "$file")" = "$(id -u)"
  test "$(stat -c %h -- "$file")" = 1
  test "$(stat -c %s -- "$file")" -le 40960
done
if test -e "$directory/.owner-new"; then
  next=$(cat -- "$directory/.owner-new")
  case "$next" in *[!0-9a-f]*|'') exit 70;; esac
  test "${#next}" = 64
  if test -e "$directory/SKILL.md"; then
    actual=$(sha256sum -- "$directory/SKILL.md"); actual=${actual%% *}
    if test "$actual" = "$next"; then
      mv -T -- "$directory/.owner-new" "$directory/.owner"
    else
      test -e "$directory/.owner"
      test "$actual" = "$(cat -- "$directory/.owner")"
      rm -- "$directory/.owner-new"
    fi
  else
    test ! -e "$directory/.owner"
    rm -- "$directory/.owner-new"
  fi
  test ! -e "$directory/.new" || rm -- "$directory/.new"
fi
if test -e "$directory/.owner"; then
  test -f "$directory/.owner"
  test ! -L "$directory/.owner"
  old=$(cat -- "$directory/.owner")
  case "$old" in *[!0-9a-f]*|'') exit 70;; esac
  test "${#old}" = 64
  if test ! -e "$directory/SKILL.md" && test ! -L "$directory/SKILL.md"; then
    test "$(find "$directory" -mindepth 1 -maxdepth 1 | wc -l)" = 1
    rm -- "$directory/.owner"
  else
  test -f "$directory/SKILL.md"
  test ! -L "$directory/SKILL.md"
  actual=$(sha256sum -- "$directory/SKILL.md"); actual=${actual%% *}
  test "$actual" = "$old"
  test "$(find "$directory" -mindepth 1 -maxdepth 1 | wc -l)" = 2
  fi
else
  test "$(find "$directory" -mindepth 1 -maxdepth 1 | wc -l)" = 0
fi
if test "$operation" = remove; then
  test ! -e "$directory/SKILL.md" || rm -- "$directory/SKILL.md"
  test ! -e "$directory/.owner" || rm -- "$directory/.owner"
  rmdir -- "$directory"
  exit 0
fi
test "$operation" = install
test ! -e "$directory/.new"
test ! -L "$directory/.new"
printf '%s\n' "$expected" > "$directory/.owner-new"
cat > "$directory/.new"
actual=$(sha256sum -- "$directory/.new"); actual=${actual%% *}
test "$actual" = "$expected"
chmod 444 -- "$directory/.new"
mv -T -- "$directory/.new" "$directory/SKILL.md"
mv -T -- "$directory/.owner-new" "$directory/.owner"
"#;

impl DockerFoundationProvider {
    pub(crate) fn collaboration_hub(
        &mut self,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError> {
        if !matches!(
            action,
            "set-collaboration-payload"
                | "configure-collaboration"
                | "register-collaboration-environment"
                | "get-collaboration"
        ) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let hub = self
            .observe_container(RADIO_HUB_CONTAINER)
            .map_err(|_| HostControlError::backend_failure(true))?
            .ok_or_else(|| HostControlError::backend_failure(true))?;
        if !radio_hub_container_is_verified(&hub, true) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let bytes = serde_json::to_vec(&body)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if bytes.len() > 16 * 1024 {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let response = crate::radio_system::hub_admin_for_context(
            self.execution_context.as_str(),
            [action],
            Zeroizing::new(bytes),
        )?;
        let response: serde_json::Value = serde_json::from_slice(&response)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if response.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
            return Err(HostControlError::backend_rejected(
                "collaboration Hub registration is unavailable",
            ));
        }
        response
            .get("result")
            .cloned()
            .ok_or_else(HostControlError::provider_contract_mismatch)
    }
    pub(crate) fn collaboration_payload(
        &mut self,
        resources: Option<&DockerResourceSet>,
        bundle: &Bundle,
        configuration: &wire::Configuration,
        generation: u64,
    ) -> Result<Descriptor, ProviderFailure> {
        bundle
            .validate_contents()
            .map_err(|_| provider_contract())?;
        let (container, user, role, root) = if let Some(recorded) = resources {
            let observed = self
                .observe_recorded(recorded)
                .map_err(observation_failure)?;
            if !workspace_lifecycle_matches(&observed, true) {
                return Err(provider_contract());
            }
            (
                recorded.container_name.clone(),
                "root",
                "agent",
                wire::AGENT_ROOT.to_owned(),
            )
        } else {
            let hub = self
                .observe_container(RADIO_HUB_CONTAINER)
                .map_err(observation_failure)?
                .ok_or_else(provider_contract)?;
            if !radio_hub_container_is_verified(&hub, true) {
                return Err(provider_contract());
            }
            (
                RADIO_HUB_CONTAINER.to_owned(),
                "10001:10001",
                "hub",
                format!("{RADIO_HUB_STATE_DIRECTORY}/collaboration"),
            )
        };
        let observed = self.successful_docker(
            strings([
                "container",
                "exec",
                "--user",
                user,
                &container,
                "uname",
                "-m",
            ]),
            false,
        )?;
        let architecture = match observed.stdout.as_slice() {
            b"x86_64\n" => Architecture::X86_64,
            b"aarch64\n" => Architecture::Aarch64,
            _ => return Err(provider_contract()),
        };
        let descriptor = bundle
            .descriptor(architecture)
            .map_err(|_| provider_contract())?;
        let selected = if resources.is_some() {
            vec![COMMAND_NAME, SKILL_NAME]
        } else {
            vec![WORKER_NAME]
        };
        let mut files = Vec::new();
        for name in selected {
            let artifact = descriptor
                .target
                .artifact(name)
                .map_err(|_| provider_contract())?;
            files.push((
                name,
                artifact.mode,
                bundle
                    .file(architecture, name)
                    .map_err(|_| provider_contract())?,
            ));
        }
        files.push((
            "descriptor.json",
            if role == "hub" { 0o400 } else { 0o444 },
            wire::canonical(&descriptor).map_err(|_| provider_contract())?,
        ));
        let mut archive = tar::Builder::new(Vec::new());
        let mut arguments = strings([
            "container",
            "exec",
            "--interactive",
            "--user",
            user,
            &container,
            "/bin/sh",
            "-c",
            DEPLOY,
            "spacesuit-collaboration-deploy",
            &root,
            &descriptor.release,
            role,
            if configuration.enabled {
                "install"
            } else {
                "remove"
            },
        ]);
        for (name, mode, bytes) in files {
            if configuration.enabled {
                let mut header = tar::Header::new_gnu();
                header.set_entry_type(tar::EntryType::Regular);
                header.set_size(bytes.len() as u64);
                header.set_mode(mode);
                header.set_uid(0);
                header.set_gid(0);
                header.set_mtime(0);
                header.set_cksum();
                archive
                    .append_data(&mut header, name, Cursor::new(&bytes))
                    .map_err(|_| provider_contract())?;
            }
            arguments.extend([
                name.to_owned(),
                wire::digest(&bytes),
                bytes.len().to_string(),
                format!("{mode:o}"),
            ]);
        }
        let bytes = if configuration.enabled {
            archive.into_inner().map_err(|_| provider_contract())?
        } else {
            Vec::new()
        };
        self.successful_docker_with_input(arguments, bytes, true)?;
        if let Some(resources) = resources {
            let template = String::from_utf8(
                bundle
                    .file(architecture, SKILL_NAME)
                    .map_err(|_| provider_contract())?,
            )
            .map_err(|_| provider_contract())?;
            let skill = format!(
                "{}\n\n## Project instructions\n\n{}\n",
                template
                    .replace("{{COMMAND}}", &descriptor.command_path())
                    .replace("{{GENERATION}}", &generation.to_string()),
                configuration.instructions
            );
            if skill.len() > 40 * 1024 {
                return Err(provider_contract());
            }
            self.successful_docker_with_input(
                strings([
                    "container",
                    "exec",
                    "--interactive",
                    "--user",
                    resources.runtime_user.as_str(),
                    &container,
                    "/bin/sh",
                    "-c",
                    SKILL,
                    "spacesuit-collaboration-skill",
                    &codex_home_path(&resources.runtime_user),
                    if configuration.enabled {
                        "install"
                    } else {
                        "remove"
                    },
                    &wire::digest(skill.as_bytes()),
                ]),
                if configuration.enabled {
                    skill.into_bytes()
                } else {
                    Vec::new()
                },
                true,
            )?;
        }
        Ok(descriptor)
    }
}
