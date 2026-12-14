use serde_json::{Value, json};
use spacesuit_core::{
    backend::{
        CapturedExecRequest, ProviderOperation, RuntimeEffect, RuntimeProvider, RuntimeResources,
    },
    codex::AppServerProcess,
    configuration::ResolvedPlan,
    host_control::{HostControlError, Id},
    projections::{ProjectionMount, materialize::auth_view::DIRECTORY},
};

// Read only Codex's selection metadata inside the environment. A file can be
// replaced or rewritten while jq reads it. Discard either observation on drift.
const READ_SELECTION: &str = r#"
set -eu
PATH=/usr/bin:/bin
export PATH
file=$1
test ! -L "${file%/*}" || exit 1
if test -n "$2"; then
    test -L "$file" && test "$(readlink "$file")" = "$2/auth.json" && test -d "$2" && test ! -L "$2" || exit 1
    file="$2/auth.json"
    if test ! -e "$file" && test ! -L "$file"; then printf 'null\n'; exit 0; fi
fi
test -f "$file" && test ! -L "$file" || exit 1
before=$(stat -c '%d:%i:%s:%y:%z' "$file")
size=$(stat -c %s "$file")
test "$size" -gt 0 && test "$size" -le 16777216 || exit 1
selection=$(/usr/bin/jq -ce '
  select((.auth_mode // "chatgpt") == "chatgpt")
  | [.tokens.login_owner_id, .tokens.account_id]
  | select(all(.[]; type == "string" and length > 0 and length <= 512))
' "$file" 2>/dev/null)
test "$before" = "$(stat -c '%d:%i:%s:%y:%z' "$file")" || exit 1
printf '%s\n' "$selection"
"#;

pub(crate) fn view(mounts: &[ProjectionMount]) -> Option<&ProjectionMount> {
    mounts.iter().find(|m| m.follows_auth_symlink())
}

/// Run after admission and before Codex starts. Only a fixed, runtime-owned
/// link is eligible for subsequent observations.
pub(crate) fn install_link<R: RuntimeResources>(
    provider: &mut dyn RuntimeProvider<ResourceSet = R>,
    resources: &R,
    plan: &ResolvedPlan,
    operation: &Id,
) -> Result<(), HostControlError> {
    const INSTALL: &str = r#"
set -eu
PATH=/usr/bin:/bin
export PATH
file=$1
target=$2/auth.json
dir=${file%/*}
test -d "$dir" && test ! -L "$dir" && test -d "$2" && test ! -L "$2" || exit 1
if test -L "$file"; then test "$(readlink "$file")" = "$target"; exit; fi
test ! -e "$file" || test -f "$file" || exit 1
tmp=$(mktemp -d "$dir/.spacesuit-auth-link.XXXXXXXX")
trap 'rm -f "$tmp/link"; rmdir "$tmp"' EXIT
ln -s "$target" "$tmp/link"
mv -fT "$tmp/link" "$file"
"#;
    let invalid = || {
        HostControlError::backend_rejected(
            "the private read-only Codex credential could not be attached",
        )
    };
    let file = format!("/home/{}/.codex/auth.json", resources.runtime_user());
    let request = CapturedExecRequest::new(
        resources.clone(),
        vec![
            "/bin/sh".into(),
            "-c".into(),
            INSTALL.into(),
            "spacesuit".into(),
            file,
            DIRECTORY.into(),
        ],
    )
    .map_err(|_| invalid())?;
    let effect =
        RuntimeEffect::new(operation, "attach-live-auth-file", plan).map_err(|_| invalid())?;
    let target = provider.target();
    let response = provider.exec(&effect, request).map_err(|_| invalid())?;
    let result = crate::runtime_control::accept_effect_result(
        &effect,
        &target,
        resources,
        ProviderOperation::Transport,
        response,
    )
    .map_err(|_| invalid())?;
    if result.exit_code == Some(0) {
        Ok(())
    } else {
        Err(invalid())
    }
}

/// Only equality leaves this observation. Neither source bytes nor account
/// identifiers are recorded in the Controller journal, logs or receipts.
pub(crate) fn matches<R: RuntimeResources>(
    provider: &mut dyn RuntimeProvider<ResourceSet = R>,
    resources: &R,
    process: &AppServerProcess,
    plan: &ResolvedPlan,
    target: &R::Target,
    operation: &Id,
    published: bool,
) -> Option<bool> {
    let file = format!(
        "/home/{}/.codex/auth.json",
        resources.runtime_user().as_str()
    );
    let request = CapturedExecRequest::new(
        resources.clone(),
        vec![
            "/bin/sh".into(),
            "-c".into(),
            READ_SELECTION.into(),
            "spacesuit".into(),
            file,
            if published {
                DIRECTORY.into()
            } else {
                String::new()
            },
        ],
    )
    .ok()?;
    let effect = RuntimeEffect::new(operation, "observe-live-auth", plan).ok()?;
    let response = provider.exec(&effect, request).ok()?;
    let result = crate::runtime_control::accept_effect_result(
        &effect,
        target,
        resources,
        ProviderOperation::Transport,
        response,
    )
    .ok()?;
    if result.exit_code != Some(0) || result.stdout.len() > 8192 {
        return None;
    }
    let selected: Option<[String; 2]> = serde_json::from_slice(&result.stdout).ok()?;
    let sessions = crate::app_server_session(provider, resources, process, |request| {
        request(
            "accountSession/list",
            &json!({"refreshWorkspaceMetadata":false}),
        )
    })
    .ok()?;
    match selected {
        Some(selected) => serving_matches(&selected, &sessions),
        None if published => Some(
            sessions.get("activeSessionId")?.is_null()
                && sessions
                    .get("sessions")?
                    .as_array()?
                    .iter()
                    .all(|s| s["isActive"] == false),
        ),
        None => None,
    }
}

fn serving_matches(selected: &[String; 2], sessions: &Value) -> Option<bool> {
    if sessions.get("activeSessionId")?.is_null()
        && sessions
            .get("sessions")?
            .as_array()?
            .iter()
            .all(|s| s["isActive"] == false)
    {
        return Some(false);
    }
    let active = sessions.get("activeSessionId")?.as_str()?;
    let mut entries = sessions
        .get("sessions")?
        .as_array()?
        .iter()
        .filter(|entry| entry["isActive"] == true);
    let entry = entries.next()?;
    let workspace = entry["selectedWorkspaceAccountId"].as_str()?;
    if entries.next().is_some()
        || entry["sessionId"].as_str()? != active
        || [active, workspace, &selected[0], &selected[1]]
            .iter()
            .any(|id| id.is_empty() || id.len() > 512 || id.chars().any(char::is_control))
    {
        return None;
    }
    Some(selected[0] == active && selected[1] == workspace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_and_unambiguous_login_and_workspace_changes_require_activation() {
        let mut sessions = json!({"activeSessionId":"a","sessions":[
            {"isActive":true,"sessionId":"a","selectedWorkspaceAccountId":"w"}]});
        let selected = ["a".into(), "w".into()];
        assert_eq!(serving_matches(&selected, &sessions), Some(true));
        assert_eq!(
            serving_matches(&["b".into(), "w".into()], &sessions),
            Some(false)
        );
        assert_eq!(
            serving_matches(&["a".into(), "x".into()], &sessions),
            Some(false)
        );
        sessions["sessions"][0]["selectedWorkspaceAccountId"] = Value::Null;
        assert_eq!(serving_matches(&selected, &sessions), None);
        let duplicate = json!({"isActive":true,"sessionId":"a","selectedWorkspaceAccountId":"w"});
        sessions["sessions"] = json!([duplicate.clone(), duplicate]);
        assert_eq!(serving_matches(&selected, &sessions), None);
    }
}
