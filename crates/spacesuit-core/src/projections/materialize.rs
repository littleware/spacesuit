//! Shared file and context publication; providers supply authenticated exec.
//! IFC-PROJECTIONS-MATERIALIZATION-001 / TC-CON-PROJECTIONS-001.
//! Callers bind exact ownership and current admission before invoking effects.
//! Content travels only in the protected input stream, never argv.
use super::{
    ContextInjectionFile, MaterializationReceipt, OpaqueHandle, PERSONAL_CODEX_INSTRUCTION_FILES,
    ProjectionFile, ProjectionFileRecord, SecretBytes,
};
use crate::{
    backend::{CapturedExecResult, ProviderFailure},
    configuration::Digest,
    host_control::{Id, OwnershipProof, WorkloadGate},
};
use jiff::Timestamp;
use serde::Serialize;
use serde_json::json;
use std::{
    collections::BTreeSet,
    io::{self, Cursor, Write},
};
use zeroize::Zeroizing;

pub mod auth_view;
mod authentication;
pub use authentication::{authentication_matches, has_authentication, publish_authentication};
mod requirements;
pub use requirements::reconcile_managed_requirements;
mod launch;
pub mod live;
pub use launch::{LaunchInputs, publish_launch_inputs};

const WORKSPACE_PATH: &str = "/workspace";
const CONTEXT_INJECTOR_PATH: &str = "/usr/local/bin/spacesuit-context-injector";
const MAX_PROJECTION_BATCH_FILES: usize = 128;
const MAX_PROJECTION_BATCH_CONTENT_BYTES: usize = 8 * 1024 * 1024;

type Execute<'a> = dyn FnMut(
        WorkloadGate,
        Vec<String>,
        Option<SecretBytes>,
    ) -> Result<CapturedExecResult, ProviderFailure>
    + 'a;

fn successful(
    execute: &mut Execute<'_>,
    gate: WorkloadGate,
    arguments: Vec<String>,
    content: SecretBytes,
) -> Result<Vec<u8>, ProviderFailure> {
    let result = execute(gate, arguments, Some(content))?;
    if result.exit_code == Some(0) {
        Ok(result.stdout)
    } else {
        Err(uncertain())
    }
}

const PROJECTION_PUBLISH_SCRIPT: &str = r#"set -eu
target=$1
staging=$2
parent=$3
mode=$4
expected=$5
shift 5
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
umask 077
dd "of=$staging" bs=65536 status=none conv=fsync,excl oflag=nofollow
test ! -L "$staging"
test -f "$staging"
chmod "$mode" "$staging"
actual=$(sha256sum -- "$staging")
actual=${actual%% *}
test "$actual" = "$expected"
test "$(stat -c %a -- "$staging")" = "$mode"
mv --force --no-target-directory -- "$staging" "$target"
trap - EXIT HUP INT TERM
"#;

const PROJECTION_BATCH_PUBLISH_SCRIPT: &str = r#"set -eu
batch=$1
count=$2
suffix=$3
shift 3
current_staging=
cleanup() {
    if [ -n "$current_staging" ]; then
        rm -f -- "$current_staging"
    fi
    rm -rf -- "$batch"
}
trap cleanup EXIT HUP INT TERM
mkdir --mode=0700 -- "$batch"
tar --extract --file - --directory "$batch" --no-same-owner --no-same-permissions
test "$(find "$batch" -mindepth 1 -maxdepth 1 | wc -l)" -eq "$count"
index=0
while [ "$index" -lt "$count" ]; do
    target=$1
    mode=$2
    expected=$3
    shift 3
    source=$batch/$index
    test ! -L "$source"
    test -f "$source"
    actual=$(sha256sum -- "$source")
    actual=${actual%% *}
    test "$actual" = "$expected"
    parent=${target%/*}
    if [ -z "$parent" ]; then parent=/; fi
    ancestor=$parent
    while [ "$ancestor" != / ]; do
        test ! -L "$ancestor"
        ancestor=${ancestor%/*}
        if [ -z "$ancestor" ]; then ancestor=/; fi
    done
    mkdir -p -- "$parent"
    ancestor=$parent
    while [ "$ancestor" != / ]; do
        test ! -L "$ancestor"
        test -d "$ancestor"
        ancestor=${ancestor%/*}
        if [ -z "$ancestor" ]; then ancestor=/; fi
    done
    current_staging=$target.spacesuit-staging-$suffix
    umask 077
    dd "if=$source" "of=$current_staging" bs=65536 status=none conv=fsync,excl oflag=nofollow
    test ! -L "$current_staging"
    test -f "$current_staging"
    chmod "$mode" "$current_staging"
    actual=$(sha256sum -- "$current_staging")
    actual=${actual%% *}
    test "$actual" = "$expected"
    test "$(stat -c %a -- "$current_staging")" = "$mode"
    mv --force --no-target-directory -- "$current_staging" "$target"
    current_staging=
    index=$((index + 1))
done
test "$#" -eq 0
rm -rf -- "$batch"
trap - EXIT HUP INT TERM
"#;

struct SensitiveArchive(Zeroizing<Vec<u8>>);

impl SensitiveArchive {
    fn with_capacity(capacity: usize) -> Self {
        Self(Zeroizing::new(Vec::with_capacity(capacity)))
    }

    fn into_inner(self) -> Zeroizing<Vec<u8>> {
        self.0
    }
}

impl Write for SensitiveArchive {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

struct PublishedProjection {
    projection_id: Id,
    target_claim_id_digest: Digest,
    target_path: String,
    source_version: crate::projections::SourceVersion,
}

struct PendingContextPublication {
    projection_id: Id,
    source_identity: Digest,
    source_version: crate::projections::SourceVersion,
}

struct ContextAssignment {
    source_identity: Digest,
    target: String,
}

struct PublicationCommand {
    arguments: Vec<String>,
    input: Option<SecretBytes>,
}

struct PreparedFilePublication {
    command: PublicationCommand,
    published: Vec<PublishedProjection>,
}

impl PreparedFilePublication {
    fn publish(
        self,
        ownership: &OwnershipProof,
        execute: &mut Execute<'_>,
    ) -> Result<Vec<MaterializationReceipt>, ProviderFailure> {
        let result = execute(
            WorkloadGate::Projections,
            self.command.arguments,
            self.command.input,
        )?;
        if result.exit_code != Some(0) {
            return Err(uncertain());
        }
        self.published
            .into_iter()
            .map(|publication| projection_receipt(ownership, publication))
            .collect::<Result<_, _>>()
            .map_err(|_| uncertain())
    }
}

pub fn publish_files(
    ownership: &OwnershipProof,
    files: Vec<ProjectionFile>,
    execute: &mut Execute<'_>,
) -> Result<Vec<MaterializationReceipt>, ProviderFailure> {
    let mut receipts = Vec::new();
    prepare_files(files, |publication| {
        receipts.extend(publication.publish(ownership, execute)?);
        Ok(())
    })
    .map_err(|error| after_publication(error, !receipts.is_empty()))?;
    Ok(receipts)
}

fn prepare_files(
    files: Vec<ProjectionFile>,
    mut visit: impl FnMut(PreparedFilePublication) -> Result<(), ProviderFailure>,
) -> Result<(), ProviderFailure> {
    let mut batch = Vec::new();
    let mut batch_content_bytes = 0usize;
    for file in files {
        let content_len = file.content_len();
        if content_len > MAX_PROJECTION_BATCH_CONTENT_BYTES {
            if !batch.is_empty() {
                visit(prepare_batch(std::mem::take(&mut batch))?)?;
                batch_content_bytes = 0;
            }
            visit(prepare_file(file)?)?;
            continue;
        }
        if batch.len() == MAX_PROJECTION_BATCH_FILES
            || batch_content_bytes.saturating_add(content_len) > MAX_PROJECTION_BATCH_CONTENT_BYTES
        {
            visit(prepare_batch(std::mem::take(&mut batch))?)?;
            batch_content_bytes = 0;
        }
        batch_content_bytes += content_len;
        batch.push(file);
    }
    if !batch.is_empty() {
        visit(prepare_batch(batch)?)?;
    }
    Ok(())
}

pub fn reconcile_files(
    ownership: &OwnershipProof,
    runtime_user: &str,
    prior: &[ProjectionFileRecord],
    files: Vec<ProjectionFile>,
    execute: &mut Execute<'_>,
) -> Result<Vec<ProjectionFileRecord>, ProviderFailure> {
    let (current, removed, checks) = prepare_reconciliation(runtime_user, prior, &files)?;
    for arguments in checks {
        let result = execute(WorkloadGate::AttachOrExec, arguments, None)?;
        if result.exit_code != Some(0) {
            return Err(provider_contract());
        }
    }
    let published = !files.is_empty();
    publish_files(ownership, files, execute)?;
    if !removed.is_empty() {
        check_targets(&removed, true, true, None, &[], execute)
            .map_err(|error| after_publication(error, published))?;
    }
    Ok(current)
}

type Reconciliation = (
    Vec<ProjectionFileRecord>,
    Vec<ProjectionFileRecord>,
    Vec<Vec<String>>,
);

fn prepare_reconciliation(
    runtime_user: &str,
    prior: &[ProjectionFileRecord],
    files: &[ProjectionFile],
) -> Result<Reconciliation, ProviderFailure> {
    let current: Vec<_> = files.iter().map(ProjectionFileRecord::from).collect();
    let mut checks = Vec::new();
    if files.iter().any(|file| {
        PERSONAL_CODEX_INSTRUCTION_FILES
            .iter()
            .any(|(id, _)| *id == file.projection_id().as_str())
    }) {
        let mut owned = Vec::new();
        let mut absent = Vec::new();
        // Check both names so an unowned override cannot shadow personal guidance.
        for (_, filename) in PERSONAL_CODEX_INSTRUCTION_FILES {
            let target = format!("/home/{runtime_user}/.codex/{filename}");
            if let Some(record) = prior.iter().find(|record| record.target_path == target) {
                owned.push(record.clone());
            } else {
                absent.push(target);
            }
        }
        checks.push(check_target_arguments(&owned, true, false, None, &absent)?);
    }
    let removed: Vec<_> = prior
        .iter()
        .filter(|prior| {
            !current
                .iter()
                .any(|file| file.target_path == prior.target_path)
        })
        .cloned()
        .collect();
    if !removed.is_empty() {
        checks.push(check_target_arguments(&removed, true, false, None, &[])?);
    }
    Ok((current, removed, checks))
}

pub fn check_targets(
    files: &[ProjectionFileRecord],
    allow_missing: bool,
    remove: bool,
    mutable_content_target: Option<&str>,
    require_absent: &[String],
    execute: &mut Execute<'_>,
) -> Result<bool, ProviderFailure> {
    if files.is_empty() && require_absent.is_empty() {
        return Ok(true);
    }
    let arguments = check_target_arguments(
        files,
        allow_missing,
        remove,
        mutable_content_target,
        require_absent,
    )?;
    let result = execute(WorkloadGate::AttachOrExec, arguments, None)?;
    match result.exit_code {
        Some(0) => Ok(true),
        Some(1) if !allow_missing => Ok(false),
        _ => Err(if remove {
            uncertain()
        } else {
            provider_contract()
        }),
    }
}

fn check_target_arguments(
    files: &[ProjectionFileRecord],
    allow_missing: bool,
    remove: bool,
    mutable_content_target: Option<&str>,
    require_absent: &[String],
) -> Result<Vec<String>, ProviderFailure> {
    let script = r#"set -eu
allow_missing=$1
remove=$2
mutable_content_target=$3
absent_count=$4
shift 4
while test "$absent_count" -gt 0; do
    test ! -e "$1" && test ! -L "$1" || exit 2
    shift
    absent_count=$((absent_count - 1))
done
while test "$#" -gt 0; do
target=$1
expected=$2
mode=$3
shift 3
parent=${target%/*}
while test -n "$parent"; do
    test ! -L "$parent" || exit 2
    parent=${parent%/*}
done
if test ! -e "$target" && test ! -L "$target"; then
    test "$allow_missing" = yes && continue
    exit 1
fi
test -f "$target" && test ! -L "$target" || exit 2
test "$(stat -c %u -- "$target")" = "$(id -u)" || exit 2
if test "$target" != "$mutable_content_target"; then
    actual=$(sha256sum -- "$target")
    actual=${actual%% *}
    test "$actual" = "$expected" || exit 1
fi
test "$(stat -c %a -- "$target")" = "$mode" || exit 1
if test "$remove" = yes; then rm -- "$target"; fi
done
"#;
    let mut arguments = strings([
        "/bin/sh",
        "-c",
        script,
        "spacesuit-projection-reconcile",
        if allow_missing { "yes" } else { "no" },
        if remove { "yes" } else { "no" },
        mutable_content_target.unwrap_or(""),
    ]);
    arguments.push(require_absent.len().to_string());
    arguments.extend_from_slice(require_absent);
    for file in files {
        if !safe_absolute_container_path(&file.target_path) || file.permissions > 0o777 {
            return Err(provider_contract());
        }
        arguments.extend([
            file.target_path.clone(),
            file.integrity_digest.as_str()[7..].to_owned(),
            format!("{:o}", file.permissions),
        ]);
    }
    Ok(arguments)
}

pub fn publish_context(
    ownership: &OwnershipProof,
    workspace_id: &Id,
    files: Vec<ContextInjectionFile>,
    execute: &mut Execute<'_>,
) -> Result<Vec<MaterializationReceipt>, ProviderFailure> {
    let (command, pending) = prepare_context(files)?;
    let output = successful(
        execute,
        WorkloadGate::Projections,
        command.arguments,
        command.input.ok_or_else(provider_contract)?,
    )?;
    finish_context(ownership, workspace_id, pending, &output)
}

fn prepare_context(
    files: Vec<ContextInjectionFile>,
) -> Result<(PublicationCommand, Vec<PendingContextPublication>), ProviderFailure> {
    if files.len() > 64
        || files
            .iter()
            .map(ContextInjectionFile::content_len)
            .sum::<usize>()
            > 32 * 1024 * 1024
    {
        return Err(provider_contract());
    }

    let mut input = Zeroizing::new(Vec::new());
    input.extend_from_slice(b"SPCTX01\0");
    append_context_u32(&mut input, files.len())?;
    let mut pending = Vec::with_capacity(files.len());
    for file in files {
        let (
            projection_id,
            source_identity,
            preferred_name,
            source_version,
            integrity_digest,
            content,
        ) = file.into_parts();
        let key = source_identity
            .as_str()
            .strip_prefix("sha256:")
            .filter(|value| valid_lower_hex(value, 64))
            .ok_or_else(provider_contract)?;
        if !safe_context_preferred_name(&preferred_name)
            || !integrity_digest
                .as_str()
                .strip_prefix("sha256:")
                .is_some_and(|value| valid_lower_hex(value, 64))
        {
            return Err(provider_contract());
        }
        append_context_text(&mut input, key)?;
        append_context_text(&mut input, &preferred_name)?;
        append_context_u32(&mut input, content.len())?;
        content.expose(|bytes| input.extend_from_slice(bytes));
        pending.push(PendingContextPublication {
            projection_id,
            source_identity,
            source_version,
        });
    }

    let arguments = strings([CONTEXT_INJECTOR_PATH, WORKSPACE_PATH]);
    let secret = SecretBytes::new_zeroizing(input).map_err(|_| provider_contract())?;
    Ok((
        PublicationCommand {
            arguments,
            input: Some(secret),
        },
        pending,
    ))
}

fn finish_context(
    ownership: &OwnershipProof,
    workspace_id: &Id,
    pending: Vec<PendingContextPublication>,
    output: &[u8],
) -> Result<Vec<MaterializationReceipt>, ProviderFailure> {
    let assigned = parse_context_assignments(output, pending.len()).map_err(|_| uncertain())?;
    pending
        .into_iter()
        .zip(assigned)
        .map(|(publication, assignment)| {
            if publication.source_identity != assignment.source_identity {
                return Err(provider_contract());
            }
            projection_receipt(
                ownership,
                PublishedProjection {
                    projection_id: publication.projection_id,
                    target_claim_id_digest: Digest::of_text(&format!(
                        "context-injection:{}:{}",
                        workspace_id, assignment.source_identity
                    )),
                    target_path: format!("{WORKSPACE_PATH}/{}", assignment.target),
                    source_version: publication.source_version,
                },
            )
        })
        .collect::<Result<_, _>>()
        .map_err(|_| uncertain())
}

fn prepare_batch(files: Vec<ProjectionFile>) -> Result<PreparedFilePublication, ProviderFailure> {
    if files.is_empty()
        || files.len() > MAX_PROJECTION_BATCH_FILES
        || files.iter().map(ProjectionFile::content_len).sum::<usize>()
            > MAX_PROJECTION_BATCH_CONTENT_BYTES
    {
        return Err(provider_contract());
    }

    let content_bytes = files.iter().map(ProjectionFile::content_len).sum::<usize>();
    let archive_capacity =
        content_bytes.saturating_add(files.len().saturating_add(2).saturating_mul(1024));
    let archive = SensitiveArchive::with_capacity(archive_capacity);
    let mut builder = tar::Builder::new(archive);
    builder.mode(tar::HeaderMode::Deterministic);
    let mut published = Vec::with_capacity(files.len());
    let mut publish_arguments = Vec::with_capacity(files.len() * 3);

    for (index, file) in files.into_iter().enumerate() {
        let (
            projection_id,
            target_claim_id_digest,
            target_path,
            permissions,
            source_version,
            integrity_digest,
            content,
        ) = file.into_parts();
        if !safe_absolute_container_path(&target_path) || permissions > 0o777 {
            return Err(provider_contract());
        }
        let expected_digest = integrity_digest
            .as_str()
            .strip_prefix("sha256:")
            .ok_or_else(provider_contract)?;
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o600);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_cksum();
        content
            .expose(|bytes| builder.append_data(&mut header, index.to_string(), Cursor::new(bytes)))
            .map_err(|_| provider_contract())?;
        publish_arguments.extend([
            target_path.clone(),
            format!("{permissions:o}"),
            expected_digest.to_owned(),
        ]);
        published.push(PublishedProjection {
            projection_id,
            target_claim_id_digest,
            target_path,
            source_version,
        });
    }
    builder.finish().map_err(|_| provider_contract())?;
    let archive = builder.into_inner().map_err(|_| provider_contract())?;
    let secret =
        SecretBytes::new_zeroizing(archive.into_inner()).map_err(|_| provider_contract())?;
    let suffix = random_suffix()?;
    let batch_path = format!("/tmp/spacesuit-projections-{suffix}");
    let count = published.len().to_string();
    let mut arguments = strings([
        "/bin/sh",
        "-c",
        PROJECTION_BATCH_PUBLISH_SCRIPT,
        "spacesuit-projection-batch-publisher",
        batch_path.as_str(),
        count.as_str(),
        suffix.as_str(),
    ]);
    arguments.extend(publish_arguments);
    Ok(PreparedFilePublication {
        command: PublicationCommand {
            arguments,
            input: Some(secret),
        },
        published,
    })
}

pub fn publish_file(
    ownership: &OwnershipProof,
    file: ProjectionFile,
    execute: &mut Execute<'_>,
) -> Result<MaterializationReceipt, ProviderFailure> {
    prepare_file(file)?
        .publish(ownership, execute)?
        .pop()
        .ok_or_else(uncertain)
}

fn prepare_file(file: ProjectionFile) -> Result<PreparedFilePublication, ProviderFailure> {
    let (
        projection_id,
        target_claim_id_digest,
        target_path,
        permissions,
        source_version,
        integrity_digest,
        content,
    ) = file.into_parts();
    if !safe_absolute_container_path(&target_path) || permissions > 0o777 {
        return Err(provider_contract());
    }
    let parent = target_path
        .rsplit_once('/')
        .map(|(parent, _)| parent)
        .filter(|parent| !parent.is_empty())
        .ok_or_else(provider_contract)?;
    let staging = format!("{target_path}.spacesuit-staging-{}", random_suffix()?);
    let ancestors = absolute_path_ancestors(parent).ok_or_else(provider_contract)?;
    let expected_digest = integrity_digest
        .as_str()
        .strip_prefix("sha256:")
        .ok_or_else(provider_contract)?;
    let mode = format!("{permissions:o}");
    let mut arguments = strings([
        "/bin/sh",
        "-c",
        PROJECTION_PUBLISH_SCRIPT,
        "spacesuit-projection-publisher",
        target_path.as_str(),
        staging.as_str(),
        parent,
        mode.as_str(),
        expected_digest,
    ]);
    arguments.extend(ancestors);
    Ok(PreparedFilePublication {
        command: PublicationCommand {
            arguments,
            input: Some(content),
        },
        published: vec![PublishedProjection {
            projection_id,
            target_claim_id_digest,
            target_path,
            source_version,
        }],
    })
}

fn projection_receipt(
    ownership: &OwnershipProof,
    published: PublishedProjection,
) -> Result<MaterializationReceipt, ProviderFailure> {
    let PublishedProjection {
        projection_id,
        target_claim_id_digest,
        target_path,
        source_version,
    } = published;
    let target_id = derived_id(
        "projection-target",
        &json!({
            "containerId": ownership.resource_id,
            "targetPath": target_path,
        }),
    )?;
    let result_ref = OpaqueHandle::from_binding(&json!({
        "projectionId": projection_id,
        "targetClaimIdDigest": target_claim_id_digest,
        "sourceVersion": source_version,
        "containerIdDigest": Digest::of_text(ownership.resource_id.as_str()),
    }))
    .map_err(|_| provider_contract())?;
    let receipt_id = derived_id(
        "projection-receipt",
        &json!({
            "projectionId": projection_id,
            "targetId": target_id,
            "resultRef": result_ref,
            "sourceVersion": source_version,
        }),
    )?;
    Ok(MaterializationReceipt::new(
        receipt_id,
        projection_id,
        target_id,
        result_ref,
        Timestamp::now().to_string(),
        derived_id("ownership", ownership)?,
    ))
}

pub fn safe_absolute_container_path(path: &str) -> bool {
    path.starts_with('/')
        && path != "/"
        && !path.ends_with('/')
        && path.len() <= 4096
        && !path.chars().any(char::is_control)
        && !path
            .split('/')
            .any(|component| component == "." || component == "..")
}

pub fn absolute_path_ancestors(path: &str) -> Option<Vec<String>> {
    if !safe_absolute_container_path(path) {
        return None;
    }
    let mut current = String::new();
    let mut ancestors = Vec::new();
    for component in path.split('/').filter(|component| !component.is_empty()) {
        current.push('/');
        current.push_str(component);
        ancestors.push(current.clone());
    }
    Some(ancestors)
}

fn append_context_u32(output: &mut Vec<u8>, value: usize) -> Result<(), ProviderFailure> {
    let value = u32::try_from(value).map_err(|_| provider_contract())?;
    output.extend_from_slice(&value.to_be_bytes());
    Ok(())
}

fn append_context_text(output: &mut Vec<u8>, value: &str) -> Result<(), ProviderFailure> {
    append_context_u32(output, value.len())?;
    output.extend_from_slice(value.as_bytes());
    Ok(())
}

fn parse_context_assignments(
    bytes: &[u8],
    expected: usize,
) -> Result<Vec<ContextAssignment>, ProviderFailure> {
    if expected == 0 {
        return if bytes.trim_ascii().is_empty() {
            Ok(Vec::new())
        } else {
            Err(provider_contract())
        };
    }
    let text = std::str::from_utf8(bytes).map_err(|_| provider_contract())?;
    let mut assignments = Vec::with_capacity(expected);
    let mut keys = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for line in text.lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        if fields.len() != 3
            || !valid_lower_hex(fields[0], 64)
            || !safe_context_preferred_name(fields[1])
            || !(valid_lower_hex(fields[2], 40) || valid_lower_hex(fields[2], 64))
            || !keys.insert(fields[0])
            || !targets.insert(fields[1])
        {
            return Err(provider_contract());
        }
        assignments.push(ContextAssignment {
            source_identity: Digest::try_from(format!("sha256:{}", fields[0]))
                .map_err(|_| provider_contract())?,
            target: fields[1].to_owned(),
        });
    }
    if assignments.len() == expected {
        Ok(assignments)
    } else {
        Err(provider_contract())
    }
}

fn safe_context_preferred_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 240
        && !value.starts_with('.')
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn strings<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    values.into_iter().map(str::to_owned).collect()
}

fn random_suffix() -> Result<String, ProviderFailure> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| provider_contract())?;
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    Ok(encoded)
}

fn derived_id(prefix: &str, binding: &impl Serialize) -> Result<Id, ProviderFailure> {
    let digest = Digest::of_json(&json!({"binding": binding})).map_err(|_| provider_contract())?;
    Id::new(format!("{prefix}-{}", &digest.as_str()[7..39])).map_err(|_| provider_contract())
}

fn provider_contract() -> ProviderFailure {
    ProviderFailure {
        diagnostic: None,
        retryable: false,
        may_have_mutated: false,
    }
}

fn after_publication(mut error: ProviderFailure, published: bool) -> ProviderFailure {
    error.may_have_mutated |= published;
    error
}

fn uncertain() -> ProviderFailure {
    ProviderFailure {
        diagnostic: None,
        retryable: false,
        may_have_mutated: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projections::SourceVersion;
    use std::io::Read;

    pub(super) fn ownership() -> OwnershipProof {
        OwnershipProof {
            owner_id: Id::new("project-1").unwrap(),
            resource_id: Id::new("primary-1").unwrap(),
            provider_id: Id::new("provider-1").unwrap(),
            creation_nonce: Id::new("creation-1").unwrap(),
            receipt_digest: Digest::of_text("owned primary"),
        }
    }

    pub(super) fn file(index: usize, bytes: Vec<u8>) -> ProjectionFile {
        ProjectionFile {
            projection_id: Id::new(format!("file-{index}")).unwrap(),
            target_claim_id_digest: Digest::of_text(&format!("claim-{index}")),
            target_path: format!("/workspace/input-{index}"),
            permissions: 0o640,
            source_version: SourceVersion::parse(format!("auth-source-{index:032x}")).unwrap(),
            integrity_digest: Digest::of_bytes(&bytes),
            content: SecretBytes::new(bytes).unwrap(),
        }
    }

    pub(super) fn result(code: Option<i32>, stdout: &[u8]) -> CapturedExecResult {
        CapturedExecResult {
            exit_code: code,
            stdout: stdout.to_vec(),
            stderr: Vec::new(),
            stdout_digest: Digest::of_bytes(stdout),
            stderr_digest: Digest::of_bytes(b""),
        }
    }

    #[test]
    fn publication_streams_binary_content_and_returns_only_bound_receipts() {
        let inputs = [
            b"private-publication-sentinel\0\xff".to_vec(),
            vec![0, 255, 10, 13],
        ];
        let files = inputs
            .iter()
            .enumerate()
            .map(|(index, bytes)| file(index, bytes.clone()))
            .collect();
        let mut calls = 0;
        let receipts = publish_files(&ownership(), files, &mut |gate, argv, input| {
            calls += 1;
            assert_eq!(gate, WorkloadGate::Projections);
            assert_eq!(&argv[..2], ["/bin/sh", "-c"]);
            assert!(
                !argv
                    .iter()
                    .any(|value| value.contains("private-publication-sentinel"))
            );
            input.unwrap().expose(|bytes| {
                let mut archive = tar::Archive::new(bytes);
                let mut count = 0;
                for (index, entry) in archive.entries().unwrap().enumerate() {
                    let mut entry = entry.unwrap();
                    count += 1;
                    assert_eq!(
                        entry.path().unwrap().as_ref(),
                        std::path::Path::new(&index.to_string())
                    );
                    assert!(entry.header().entry_type().is_file());
                    assert_eq!(entry.header().mode().unwrap(), 0o600);
                    let mut bytes = Vec::new();
                    entry.read_to_end(&mut bytes).unwrap();
                    assert_eq!(bytes, inputs[index]);
                }
                assert_eq!(count, inputs.len());
            });
            Ok(result(Some(0), b""))
        })
        .unwrap();
        assert_eq!(calls, 1);
        let receipts = serde_json::to_value(receipts).unwrap();
        assert_eq!(receipts[0]["projectionId"], "file-0");
        assert_eq!(receipts[1]["projectionId"], "file-1");
        assert_eq!(receipts[0]["secretFree"], true);
        assert!(
            !receipts
                .to_string()
                .contains("private-publication-sentinel")
        );
        assert!(!receipts.to_string().contains("/workspace/input"));
    }

    #[test]
    fn batches_obey_file_and_byte_limits_without_reordering() {
        let mut sizes = Vec::new();
        let files = (0..=MAX_PROJECTION_BATCH_FILES)
            .map(|index| file(index, vec![1]))
            .collect();
        let receipts = publish_files(&ownership(), files, &mut |_, argv, _| {
            sizes.push(argv[5].parse::<usize>().unwrap());
            Ok(result(Some(0), b""))
        })
        .unwrap();
        assert_eq!(sizes, [MAX_PROJECTION_BATCH_FILES, 1]);
        assert_eq!(receipts.len(), MAX_PROJECTION_BATCH_FILES + 1);

        let limits = [
            MAX_PROJECTION_BATCH_CONTENT_BYTES - 1,
            2,
            MAX_PROJECTION_BATCH_CONTENT_BYTES + 1,
            1,
        ];
        let files = limits
            .iter()
            .enumerate()
            .map(|(index, size)| file(index, vec![1; *size]))
            .collect();
        let mut transported = Vec::new();
        publish_files(&ownership(), files, &mut |_, argv, input| {
            input.unwrap().expose(|bytes| {
                if argv[3] == "spacesuit-projection-publisher" {
                    transported.push(bytes.len());
                } else {
                    for entry in tar::Archive::new(bytes).entries().unwrap() {
                        transported.push(entry.unwrap().header().size().unwrap() as usize);
                    }
                }
            });
            Ok(result(Some(0), b""))
        })
        .unwrap();
        assert_eq!(transported, limits);
    }

    #[test]
    fn reconciliation_checks_prior_content_before_writing_and_removes_it_last() {
        let previous = ProjectionFileRecord::from(&file(0, vec![1]));
        for failure_at in [None, Some(0), Some(1), Some(2)] {
            let mut calls = Vec::new();
            let observed = reconcile_files(
                &ownership(),
                "developer",
                std::slice::from_ref(&previous),
                vec![file(1, vec![2])],
                &mut |gate, argv, input| {
                    let index = calls.len();
                    calls.push((gate, argv[3].clone(), input.is_some()));
                    if failure_at == Some(index) {
                        if index == 1 {
                            return Ok(result(None, b""));
                        }
                        return Err(provider_contract());
                    }
                    if index != 1 {
                        assert_eq!(argv[4], "yes");
                        assert_eq!(argv[5], if index == 0 { "no" } else { "yes" });
                        assert_eq!(gate, WorkloadGate::AttachOrExec);
                    }
                    Ok(result(Some(0), b""))
                },
            );
            match failure_at {
                None => {
                    assert_eq!(
                        observed.unwrap(),
                        [ProjectionFileRecord::from(&file(1, vec![2]))]
                    );
                    assert_eq!(calls.len(), 3);
                }
                Some(index) => {
                    assert_eq!(calls.len(), index + 1);
                    assert_eq!(observed.unwrap_err().may_have_mutated, index != 0);
                }
            }
        }
    }

    #[test]
    fn personal_instruction_refresh_checks_both_owned_and_unowned_names_before_publication() {
        for (owned, refuse) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut instruction = file(0, b"personal guidance".to_vec());
            instruction.projection_id = Id::new("codex-personal-agents").unwrap();
            instruction.target_path = "/home/developer/.codex/AGENTS.md".to_owned();
            let prior = if owned {
                vec![ProjectionFileRecord::from(&instruction)]
            } else {
                Vec::new()
            };
            let mut calls = 0;
            let observed = reconcile_files(
                &ownership(),
                "developer",
                &prior,
                vec![instruction],
                &mut |_, argv, input| {
                    calls += 1;
                    if calls == 1 {
                        assert!(input.is_none());
                        let absent = if owned {
                            vec!["/home/developer/.codex/AGENTS.override.md"]
                        } else {
                            vec![
                                "/home/developer/.codex/AGENTS.md",
                                "/home/developer/.codex/AGENTS.override.md",
                            ]
                        };
                        assert_eq!(argv[7], absent.len().to_string());
                        assert_eq!(argv[8..8 + absent.len()], absent);
                        if owned {
                            assert_eq!(argv[9], prior[0].target_path);
                            assert_eq!(argv[10], &prior[0].integrity_digest.as_str()[7..]);
                        }
                        return Ok(result(Some(if refuse { 2 } else { 0 }), b""));
                    }
                    assert!(input.is_some());
                    Ok(result(Some(0), b""))
                },
            );
            assert_eq!(calls, if refuse { 1 } else { 2 });
            if refuse {
                assert!(!observed.unwrap_err().may_have_mutated);
            } else {
                assert_eq!(observed.unwrap().len(), 1);
            }
        }
    }

    #[test]
    fn later_batch_refusal_retains_the_successful_first_publication() {
        let mut files: Vec<_> = (0..=MAX_PROJECTION_BATCH_FILES)
            .map(|index| file(index, vec![1]))
            .collect();
        files.last_mut().unwrap().target_path = "/workspace/../escape".into();
        let mut calls = 0;
        let failure = publish_files(&ownership(), files, &mut |_, _, _| {
            calls += 1;
            Ok(result(Some(0), b""))
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert!(failure.may_have_mutated);
    }

    #[test]
    fn invalid_publication_never_executes_and_context_reply_failure_is_uncertain() {
        let mut invalid = file(0, vec![1]);
        invalid.permissions = 0o1000;
        assert!(
            !publish_files(&ownership(), vec![invalid], &mut |_, _, _| {
                panic!("invalid target reached execution")
            })
            .unwrap_err()
            .may_have_mutated
        );
        let mut calls = 0;
        let failure = publish_context(
            &ownership(),
            &Id::new("workspace-1").unwrap(),
            Vec::new(),
            &mut |_, argv, input| {
                calls += 1;
                assert_eq!(argv, [CONTEXT_INJECTOR_PATH, WORKSPACE_PATH]);
                assert_eq!(
                    input.unwrap().expose(|bytes| bytes.to_vec()),
                    b"SPCTX01\0\0\0\0\0"
                );
                Ok(result(Some(0), b"unexpected reply"))
            },
        )
        .unwrap_err();
        assert_eq!(calls, 1); // Empty context still reconciles previously published targets.
        assert!(failure.may_have_mutated);
    }

    #[test]
    fn context_assignment_output_is_ordered_and_closed() {
        let first = "a".repeat(64);
        let second = "b".repeat(64);
        let output = format!(
            "{first}\tPROJECT-{}.md\t{}\n{second}\tSECURITY-{}.md\t{}\n",
            "1".repeat(32),
            "c".repeat(40),
            "2".repeat(32),
            "d".repeat(40),
        );
        let assignments = parse_context_assignments(output.as_bytes(), 2).unwrap();
        assert_eq!(assignments.len(), 2);
        assert_eq!(
            assignments[0].source_identity.as_str(),
            format!("sha256:{first}")
        );
        assert_eq!(
            assignments[1].target,
            format!("SECURITY-{}.md", "2".repeat(32))
        );
        assert!(parse_context_assignments(output.as_bytes(), 1).is_err());
        assert!(parse_context_assignments(b"not-closed\n", 1).is_err());
    }
}
