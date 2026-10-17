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
            "test ! -L \"$1\" && test ! -L \"$2\" && test -f \"$1\" && test -s \"$1\" && test \"$(stat -c %u:%a -- \"$1\")\" = \"$(id -u):600\"",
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
    let Some(parent) = target_path.rsplit_once('/').map(|(parent, _)| parent) else {
        return Err(provider_contract());
    };
    let staging = format!("{target_path}.spacesuit-staging-{}", random_suffix()?);

    let mut arguments = strings([
        "/bin/sh",
        "-c",
        AUTHENTICATION_PUBLISH_SCRIPT,
        "spacesuit-authentication-publisher",
        target_path.as_str(),
        staging.as_str(),
        parent,
    ]);
    arguments.extend(absolute_path_ancestors(parent).ok_or_else(provider_contract)?);
    // Exec argv may be retained by the API audit trail. Keep even the transient
    // integrity digest in the private stream with the bytes it authenticates.
    let mut input = Zeroizing::new(Vec::with_capacity(secret.len() + 65));
    input.extend_from_slice(&integrity_digest.as_str().as_bytes()[7..]);
    input.push(b'\n');
    secret.expose(|bytes| input.extend_from_slice(bytes));
    successful(
        execute,
        WorkloadGate::Credentials,
        arguments,
        SecretBytes::from_zeroizing(input),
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
