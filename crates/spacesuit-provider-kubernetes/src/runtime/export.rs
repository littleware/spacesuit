use super::*;
use spacesuit_core::{
    backend::{RuntimeConnection, RuntimeTransportAccess},
    host_control::{HostControlError, require_exact_ownership},
    operations::{
        ExportExecutor, ExportPreview, ExportReceipt, ResourceObservation, WorkspaceArchive,
        current_timestamp,
    },
    workspace::{ExportDestinationKind, WorkspaceExport},
};
use std::{io, path::Path};

pub struct KubernetesWorkspaceExporter {
    provider: KubernetesRuntimeProvider,
    resources: KubernetesResourceSet,
    destination: WorkspaceArchive,
}

impl KubernetesWorkspaceExporter {
    pub fn new(
        provider: KubernetesRuntimeProvider,
        resources: KubernetesResourceSet,
        destination: impl AsRef<Path>,
    ) -> Result<Self, HostControlError> {
        if !resources.running() {
            return Err(HostControlError::invalid(
                "Kubernetes workspace export requires a running environment",
            ));
        }
        provider.check(&resources)?;
        Ok(Self {
            provider,
            resources,
            destination: WorkspaceArchive::new(destination)?,
        })
    }

    fn workspace(&self) -> Result<&ResourceHandle, HostControlError> {
        let claims = || {
            self.resources
                .handles()
                .iter()
                .filter(|handle| handle.kind == ResourceKind::PersistentVolumeClaim)
        };
        claims()
            .find(|handle| handle.scope == ResourceScope::Workspace)
            .or_else(|| claims().find(|handle| handle.scope == ResourceScope::Environment))
            .ok_or_else(HostControlError::provider_contract_mismatch)
    }

    /// Export selects the claim containing the bytes. The owning StatefulSet
    /// also contains data scopes for deletion, but is not a second export source.
    pub fn observations(&self) -> Result<Vec<ResourceObservation>, HostControlError> {
        let claim = self.workspace()?;
        self.provider
            .client
            .inspect_resource(&self.provider.deployment, claim)?
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let ownership = claim.ownership_proof(self.resources.creation_nonce())?;
        Ok(self
            .resources
            .resource_observations()?
            .into_iter()
            .filter(|observation| observation.recorded_ownership == ownership)
            .collect())
    }

    fn git_output(&self, selected: &PodSelection, arguments: &[&str]) -> Option<String> {
        let mut argv = vec![
            "/usr/bin/git".into(),
            "-c".into(),
            "safe.directory=/workspace".into(),
            "-C".into(),
            "/workspace".into(),
        ];
        argv.extend(arguments.iter().map(|value| (*value).to_owned()));
        let output = self
            .provider
            .captured(
                selected,
                &argv,
                zeroize::Zeroizing::default(),
                4096,
                Duration::from_secs(5),
            )
            .ok()?;
        if output.exit_code != Some(0) {
            return None;
        }
        let value = std::str::from_utf8(&output.stdout).ok()?.trim();
        (!value.is_empty() && !value.chars().any(char::is_control)).then(|| value.to_owned())
    }
}

impl ExportExecutor for KubernetesWorkspaceExporter {
    fn export_if_owned(
        &mut self,
        preview: &ExportPreview,
    ) -> Result<ExportReceipt, HostControlError> {
        let observed = self.observations()?;
        let claim = observed
            .first()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        require_exact_ownership(&preview.workspace_ownership, &claim.recorded_ownership)?;
        let (selected, _, _) = self
            .provider
            .current_primary(&self.resources, RuntimeTransportAccess::New)?;
        let head_ref = self
            .git_output(&selected, &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .unwrap_or_else(|| "HEAD".into());
        let head_commit = self
            .git_output(&selected, &["rev-parse", "--verify", "HEAD"])
            .filter(|value| {
                value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
        let content_digest = self.destination.write(|writer| {
            let argv = ["/usr/bin/tar", "-C", "/workspace", "-cf", "-", "."].map(str::to_owned);
            let mut stream = self.provider.client.exec_stream(
                &self.provider.deployment,
                &selected,
                &argv,
                false,
                false,
            )?;
            let mut output = stream
                .take_stdout()
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let mut errors = stream
                .take_stderr()
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let drain = std::thread::spawn(move || io::copy(&mut errors, &mut io::sink()));
            let copied = io::copy(&mut output, writer);
            let status = if copied.is_ok() {
                stream.wait_exit()
            } else {
                Err(io::Error::other("archive write failed"))
            };
            stream.terminate();
            let _ = drain.join();
            if copied.is_err() || !status.is_ok_and(|exit| exit.exit_code == Some(0)) {
                return Err(HostControlError::provider_unavailable());
            }
            self.provider
                .client
                .check_pod(&self.provider.deployment, &selected)?;
            Ok(())
        })?;
        Ok(ExportReceipt {
            schema: "spacesuit.export-receipt/v1".into(),
            preview_digest: preview.preview_digest.clone(),
            ownership: preview.workspace_ownership.clone(),
            export: WorkspaceExport {
                export_id: format!("export-{}", &preview.preview_digest.as_str()[7..39]),
                workspace_id: preview.workspace_ownership.resource_id.to_string(),
                head_ref,
                unborn: head_commit.is_none(),
                head_commit,
                content_digest,
                created_at: current_timestamp(),
                destination_kind: ExportDestinationKind::Archive,
            },
        })
    }
}
