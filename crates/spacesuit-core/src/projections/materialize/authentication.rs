//! Dedicated Codex authentication targets share one publisher on both backends.
use super::*;
use crate::projections::{AuthenticationMaterialization, AuthenticationSnapshot, RefreshDecision};

const AUTHENTICATION_COMPARE_SCRIPT: &str = r#"set -eu
target=$1
shift
for ancestor do
    test ! -L "$ancestor"
    if ! test -e "$ancestor"; then
        cat > /dev/null
        printf 'different\n'
        exit 0
    fi
    test -d "$ancestor"
done
test ! -L "$target"
if ! test -e "$target"; then
    cat > /dev/null
    printf 'different\n'
    exit 0
fi
test -f "$target"
test "$(stat -c %u:%a -- "$target")" = "$(id -u):600"
before=$(stat -c '%d:%i:%s:%y:%z:%f:%u:%g' -- "$target")
result=0
cmp -s -- "$target" - || result=$?
cat > /dev/null
test "$result" -le 1
test "$before" = "$(stat -c '%d:%i:%s:%y:%z:%f:%u:%g' -- "$target")"
for ancestor do
    test ! -L "$ancestor"
    test -d "$ancestor"
done
if test "$result" -eq 0; then
    printf 'same\n'
else
    printf 'different\n'
fi
"#;
const AUTHENTICATION_PUBLISH_SCRIPT: &str = r#"set -eu
target=$1
staging=$2
parent=$3
shift 3
IFS= read -r expected
cleanup() { rm -f -- "$staging"; }
trap cleanup EXIT HUP INT TERM
for ancestor do
    test ! -L "$ancestor"
done
mkdir -p -- "$parent"
for ancestor do
    test ! -L "$ancestor"
    test -d "$ancestor"
done
chmod 0700 -- "$parent"
umask 077
dd "of=$staging" bs=65536 status=none conv=fsync,excl oflag=nofollow
test ! -L "$staging"
test -f "$staging"
chmod 0600 -- "$staging"
actual=$(sha256sum -- "$staging")
actual=${actual%% *}
test "$actual" = "$expected"
test "$(stat -c %a -- "$staging")" = 600
mv --force --no-target-directory -- "$staging" "$target"
trap - EXIT HUP INT TERM
"#;

const AUTHENTICATION_PRESENT_SCRIPT: &str = "test ! -L \"$1\" && test ! -L \"$2\" && test -f \"$1\" && test -s \"$1\" && test \"$(stat -c %u:%a -- \"$1\")\" = \"$(id -u):600\"";

pub fn authentication_matches(
    runtime_user: &Id,
    snapshot: &AuthenticationSnapshot,
    execute: &mut Execute<'_>,
) -> Result<bool, ProviderFailure> {
    let parent = format!("/home/{}/.codex", runtime_user.as_str());
    let target = format!("{parent}/auth.json");
    if snapshot.target_path() != target {
        return Err(provider_contract());
    }
    let mut arguments = strings([
        "/bin/sh",
        "-c",
        AUTHENTICATION_COMPARE_SCRIPT,
        "spacesuit-authentication-compare",
        target.as_str(),
    ]);
    arguments.extend(absolute_path_ancestors(&parent).ok_or_else(provider_contract)?);
    let secret = snapshot
        .try_clone_content()
        .map_err(|_| provider_contract())?;
    let outcome = execute(WorkloadGate::AttachOrExec, arguments, Some(secret))?;
    match (
        outcome.exit_code,
        outcome.stdout.as_slice(),
        outcome.stderr.is_empty(),
    ) {
        (Some(0), b"same\n", true) => Ok(true),
        (Some(0), b"different\n", true) => Ok(false),
        _ => Err(provider_contract()),
    }
}

pub fn has_authentication(
    runtime_user: &Id,
    execute: &mut Execute<'_>,
) -> Result<bool, ProviderFailure> {
    let parent = format!("/home/{}/.codex", runtime_user.as_str());
    let target = format!("{parent}/auth.json");
    let outcome = execute(
        WorkloadGate::AttachOrExec,
        strings([
            "/bin/sh",
            "-c",
            AUTHENTICATION_PRESENT_SCRIPT,
            "spacesuit-authentication-present",
            target.as_str(),
            parent.as_str(),
        ]),
        None,
    )?;
    match outcome.exit_code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(uncertain()),
    }
}

pub fn publish_authentication(
    ownership: &OwnershipProof,
    runtime_user: &Id,
    snapshot: AuthenticationSnapshot,
    execute: &mut Execute<'_>,
) -> Result<AuthenticationMaterialization, ProviderFailure> {
    let expected_target = format!("/home/{}/.codex/auth.json", runtime_user.as_str());
    let (
        projection_id,
        plan_fingerprint,
        target_claim_id_digest,
        target_path,
        source_version,
        prior_source_version,
        integrity_digest,
        secret,
    ) = snapshot.into_parts();
    if target_path != expected_target || secret.is_empty() {
        return Err(provider_contract());
    }
    let command = prepare_publication(&target_path, &integrity_digest, secret)?;
    successful(
        execute,
        WorkloadGate::Credentials,
        command.arguments,
        command.input.ok_or_else(provider_contract)?,
    )?;

    let target_id = derived_id(
        "auth-target",
        &json!({
            "containerId": ownership.resource_id,
            "targetPath": target_path,
        }),
    )?;
    let ownership_id = derived_id("ownership", ownership)?;
    let opaque_handle = OpaqueHandle::from_binding(&json!({
        "projectionId": projection_id,
        "planFingerprint": plan_fingerprint,
        "containerIdDigest": Digest::of_text(ownership.resource_id.as_str()),
        "targetClaimIdDigest": target_claim_id_digest,
        "sourceVersion": source_version,
    }))
    .map_err(|_| uncertain())?;
    let receipt_id = derived_id(
        "auth-receipt",
        &json!({
            "projectionId": projection_id,
            "targetId": target_id,
            "resultRef": opaque_handle,
            "sourceVersion": source_version,
        }),
    )?;
    let receipt = MaterializationReceipt::new(
        receipt_id,
        projection_id.clone(),
        target_id,
        opaque_handle,
        Timestamp::now().to_string(),
        ownership_id,
    );
    Ok(AuthenticationMaterialization {
        decision: RefreshDecision::synchronized(
            projection_id,
            source_version,
            prior_source_version,
        ),
        receipt,
    })
}

fn prepare_publication(
    target: &str,
    digest: &Digest,
    secret: SecretBytes,
) -> Result<PublicationCommand, ProviderFailure> {
    let parent = target
        .rsplit_once('/')
        .map(|(parent, _)| parent)
        .ok_or_else(provider_contract)?;
    let staging = format!("{target}.spacesuit-staging-{}", random_suffix()?);
    let mut arguments = strings([
        "/bin/sh",
        "-c",
        AUTHENTICATION_PUBLISH_SCRIPT,
        "spacesuit-authentication-publisher",
        target,
        &staging,
        parent,
    ]);
    arguments.extend(absolute_path_ancestors(parent).ok_or_else(provider_contract)?);
    // Keep the transient integrity digest with its bytes in the private stream.
    let mut input = Zeroizing::new(Vec::with_capacity(secret.len() + 65));
    input.extend_from_slice(&digest.as_str().as_bytes()[7..]);
    input.push(b'\n');
    secret.expose(|bytes| input.extend_from_slice(bytes));
    Ok(PublicationCommand {
        arguments,
        input: Some(SecretBytes::from_zeroizing(input)),
    })
}

pub(super) fn prepare_initial(
    runtime_user: &Id,
    snapshot: AuthenticationSnapshot,
    source_changed: bool,
) -> Result<PublicationCommand, ProviderFailure> {
    let (_, _, _, target, _, _, digest, secret) = snapshot.into_parts();
    if target != format!("/home/{runtime_user}/.codex/auth.json") || secret.is_empty() {
        return Err(provider_contract());
    }
    let publication = prepare_publication(&target, &digest, secret)?;
    let script = format!(
        r#"set -euo pipefail
umask 077
packet=$(mktemp /tmp/spacesuit-auth-XXXXXXXX)
trap 'rm -f -- "$packet"' EXIT
trap 'exit 130' HUP INT TERM
cat > "$packet"
present() (
{AUTHENTICATION_PRESENT_SCRIPT}
)
compare() (
{AUTHENTICATION_COMPARE_SCRIPT}
)
publish() (
{AUTHENTICATION_PUBLISH_SCRIPT}
)
changed=$1
shift
if [ "$changed" = no ] && present "$1" "$3"; then exit 0; fi
comparison=$(tail -c +66 -- "$packet" | compare "$1" "${{@:4}}")
case "$comparison" in
    same) ;;
    different) publish "$@" < "$packet" ;;
    *) exit 1 ;;
esac
"#
    );
    let mut arguments = strings([
        "/bin/bash",
        "--noprofile",
        "--norc",
        "-c",
        &script,
        "spacesuit-initial-authentication",
        if source_changed { "yes" } else { "no" },
    ]);
    arguments.extend(publication.arguments.into_iter().skip(4));
    Ok(PublicationCommand {
        arguments,
        input: publication.input,
    })
}
