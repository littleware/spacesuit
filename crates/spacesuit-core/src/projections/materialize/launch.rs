//! One transient normal-mode launch publication, using the existing publishers.
use super::*;
use crate::projections::{AuthenticationSnapshot, PreparedManagedCodexRequirements};

/// The shared owner supplies the source-change decision before any service starts.
/// This is an internal typed effect, never a serialized executable program.
pub struct LaunchInputs {
    pub previous: Vec<ProjectionFileRecord>,
    pub files: Vec<ProjectionFile>,
    pub context: Vec<ContextInjectionFile>,
    pub requirements: Option<PreparedManagedCodexRequirements>,
    pub authentication: Option<AuthenticationSnapshot>,
    pub authentication_source_changed: bool,
}

type ExecuteBatch<'a> = dyn FnMut(usize, Vec<String>, Option<SecretBytes>) -> Result<CapturedExecResult, ProviderFailure>
    + 'a;

/// The caller checks current admission and confirms there is no managed process.
/// Only managed requirements use normal-mode sudo; all other work stays unprivileged.
pub fn publish_launch_inputs(
    ownership: &OwnershipProof,
    runtime_user: &Id,
    workspace_id: &Id,
    inputs: LaunchInputs,
    execute: &mut ExecuteBatch<'_>,
) -> Result<Vec<ProjectionFileRecord>, ProviderFailure> {
    let (current, removed, checks) =
        prepare_reconciliation(runtime_user.as_str(), &inputs.previous, &inputs.files)?;
    let mut batch = PublicationBatch::new();
    for arguments in checks {
        batch.push(
            PublicationCommand {
                arguments,
                input: None,
            },
            false,
        )?;
    }
    prepare_files(inputs.files, |publication| {
        batch.push(publication.command, false)
    })?;
    if !removed.is_empty() {
        batch.push(
            PublicationCommand {
                arguments: check_target_arguments(&removed, true, true, None, &[])?,
                input: None,
            },
            false,
        )?;
    }
    let (context, pending) = prepare_context(inputs.context)?;
    batch.push(context, true)?;
    let mut requirements = requirements::prepare(inputs.requirements)?;
    requirements
        .arguments
        .splice(0..0, strings(["/usr/bin/sudo", "-n", "--"]));
    batch.push(requirements, false)?;
    // Authentication combines up to three former execs: presence, comparison
    // and publication. Preserve their aggregate budget when sharing one stream.
    let authentication_extra_budgets = usize::from(inputs.authentication.is_some()) * 2;
    if let Some(snapshot) = inputs.authentication {
        batch.push(
            authentication::prepare_initial(
                runtime_user,
                snapshot,
                inputs.authentication_source_changed,
            )?,
            false,
        )?;
    }
    let command_budgets = batch.index + authentication_extra_budgets;
    let input = batch.finish()?;
    let mut result = execute(
        command_budgets,
        strings([
            "/bin/sh",
            "-c",
            BATCH_SCRIPT,
            "spacesuit-launch-publication",
        ]),
        Some(input),
    )?;
    use zeroize::Zeroize;
    result.stderr.zeroize();
    if result.exit_code != Some(0) {
        result.stdout.zeroize();
        return Err(uncertain());
    }
    let outcome = finish_context(ownership, workspace_id, pending, &result.stdout);
    result.stdout.zeroize();
    outcome?;
    Ok(current)
}

const BATCH_SCRIPT: &str = r#"set -eu
umask 077
batch=$(mktemp -d /tmp/spacesuit-launch-XXXXXXXX)
trap 'rm -rf -- "$batch"' EXIT HUP INT TERM
tar --extract --file - --directory "$batch" --no-same-owner --no-same-permissions
/bin/sh "$batch/run" "$batch"
"#;

// The archive contains only numeric private inputs and this locally generated
// fixed-command sequence. It is consumed once and is never stored in registration.
struct PublicationBatch {
    archive: tar::Builder<SensitiveArchive>,
    script: String,
    index: usize,
}

impl PublicationBatch {
    fn new() -> Self {
        let mut archive = tar::Builder::new(SensitiveArchive::with_capacity(4096));
        archive.mode(tar::HeaderMode::Deterministic);
        Self {
            archive,
            script: "set -eu\n".into(),
            index: 0,
        }
    }

    fn push(
        &mut self,
        command: PublicationCommand,
        retain_output: bool,
    ) -> Result<(), ProviderFailure> {
        for argument in command.arguments {
            self.script.push('\'');
            self.script.push_str(&argument.replace('\'', "'\\''"));
            self.script.push_str("' ");
        }
        if let Some(content) = command.input {
            let name = self.index.to_string();
            content.expose(|bytes| append_archive(&mut self.archive, &name, bytes))?;
            self.script.push_str(&format!("< \"$1/{name}\""));
        } else {
            self.script.push_str("< /dev/null");
        }
        if !retain_output {
            self.script.push_str(" > /dev/null");
        }
        self.script.push('\n');
        self.index += 1;
        Ok(())
    }

    fn finish(mut self) -> Result<SecretBytes, ProviderFailure> {
        append_archive(&mut self.archive, "run", self.script.as_bytes())?;
        self.archive.finish().map_err(|_| provider_contract())?;
        let archive = self.archive.into_inner().map_err(|_| provider_contract())?;
        let bytes = archive.into_inner();
        if bytes.len() > crate::runtime_control::MAX_PREPARED_PROJECT_BYTES {
            return Err(provider_contract());
        }
        // Individual captures retain their existing bounds. This private stream
        // combines them under the prepared-project bound and is not deserialized
        // as an individual source or stored as a second captured value.
        Ok(SecretBytes::from_zeroizing(bytes))
    }
}

fn append_archive(
    archive: &mut tar::Builder<SensitiveArchive>,
    name: &str,
    bytes: &[u8],
) -> Result<(), ProviderFailure> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o600);
    header.set_uid(0);
    header.set_gid(0);
    header.set_mtime(0);
    header.set_cksum();
    archive
        .append_data(&mut header, name, Cursor::new(bytes))
        .map_err(|_| provider_contract())
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
