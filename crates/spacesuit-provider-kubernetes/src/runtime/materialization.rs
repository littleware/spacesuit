//! The shared publishers supply their bounded commands and private stdin;
//! this adapter supplies fresh physical admission and authenticated API exec.
use super::*;
use k8s_openapi::api::core::v1::{ConfigMap, Pod};
use kube::Api;
use spacesuit_core::{
    backend::{CapturedExecResult, ProviderFailure, RuntimeTransportAccess},
    host_control::WorkloadGate,
    projections::{
        AuthenticationSnapshot, ContextInjectionFile, PreparedManagedCodexRequirements,
        ProjectionFile, ProjectionFileRecord, SecretBytes, materialize,
    },
};

pub(super) const REQUIREMENTS_KEY: &str = "requirements.toml";
pub(super) const REQUIREMENTS_PATH: &str = "/etc/codex/requirements.toml";

fn requirements_conflict() -> KubernetesError {
    failure(
        KubernetesReason::ResourceConflict,
        "protected Codex requirements differ from the owned configuration",
    )
}

pub(super) fn requirements_content(
    requirements: &PreparedManagedCodexRequirements,
) -> Result<String, KubernetesError> {
    let (expected, content) = requirements.clone().into_parts();
    content.expose(|bytes| {
        if bytes.len() > 64 * 1024 || Digest::of_bytes(bytes) != expected {
            return Err(requirements_conflict());
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| requirements_conflict())
    })
}

fn mounted_requirements(
    configuration: &ConfigMap,
    pod: &Pod,
    container: &str,
) -> Result<Option<Digest>, KubernetesError> {
    if configuration
        .binary_data
        .as_ref()
        .is_some_and(|data| data.contains_key(REQUIREMENTS_KEY))
    {
        return Err(requirements_conflict());
    }
    let content = configuration
        .data
        .as_ref()
        .and_then(|data| data.get(REQUIREMENTS_KEY));
    let spec = pod.spec.as_ref().ok_or_else(requirements_conflict)?;
    let primary = spec
        .containers
        .iter()
        .find(|value| value.name == container)
        .ok_or_else(requirements_conflict)?;
    let mut mounts = primary
        .volume_mounts
        .iter()
        .flatten()
        .filter(|mount| mount.mount_path == REQUIREMENTS_PATH);
    let mount = mounts.next();
    if mounts.next().is_some() {
        return Err(requirements_conflict());
    }
    let (content, mount) = match (content, mount) {
        (None, None) => return Ok(None),
        (Some(content), Some(mount)) => (content, mount),
        _ => return Err(requirements_conflict()),
    };
    if content.len() > 64 * 1024
        || mount.name != "ssh"
        || mount.sub_path.as_deref() != Some(REQUIREMENTS_KEY)
        || mount.sub_path_expr.is_some()
        || mount.read_only != Some(true)
    {
        return Err(requirements_conflict());
    }
    let source = spec
        .volumes
        .iter()
        .flatten()
        .find(|volume| volume.name == mount.name)
        .and_then(|volume| volume.config_map.as_ref())
        .ok_or_else(requirements_conflict)?;
    if Some(source.name.as_str()) != configuration.metadata.name.as_deref()
        || source.default_mode != Some(0o444)
        || source.items.is_some()
        || source.optional == Some(true)
    {
        return Err(requirements_conflict());
    }
    Ok(Some(Digest::of_bytes(content.as_bytes())))
}

impl KubernetesRuntimeProvider {
    pub(super) fn read_bootstrap(
        &self,
        selected: &ResourceHandle,
    ) -> Result<Option<ConfigMap>, KubernetesError> {
        let maps: Api<ConfigMap> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let current = self.client.call(
            "read exact bootstrap configuration",
            false,
            maps.get_opt(selected.name.as_str()),
        )?;
        if let Some(current) = &current {
            selected.observe(&self.deployment, &current.metadata)?;
            if current.immutable != Some(true) {
                return Err(requirements_conflict());
            }
        }
        Ok(current)
    }

    /// Check the mounted policy before opening a closed boot, and again when
    /// the shared materializer supplies its prepared intent. This never writes.
    pub(super) fn verify_strong_requirements(
        &self,
        resources: &KubernetesResourceSet,
        selected: &PodSelection,
    ) -> Result<Option<Digest>, KubernetesError> {
        let bootstrap = handle(resources, ResourceKind::ConfigMap, ResourceScope::Bootstrap)?;
        let configuration = self
            .read_bootstrap(bootstrap)?
            .ok_or_else(requirements_conflict)?;
        if configuration.metadata.deletion_timestamp.is_some() {
            return Err(requirements_conflict());
        }
        let pods: Api<Pod> =
            Api::namespaced(self.client.api.clone(), selected.namespace.name.as_str());
        let pod = self.client.call(
            "read requirements mount binding",
            false,
            pods.get(selected.name.as_str()),
        )?;
        handle(resources, ResourceKind::Pod, ResourceScope::Compute)?
            .observe(&self.deployment, &pod.metadata)?;
        if crate::transport::select(
            &self.deployment,
            &selected.namespace,
            pod.clone(),
            &selected.container_name,
        )? != *selected
        {
            return Err(requirements_conflict());
        }
        let digest = mounted_requirements(&configuration, &pod, selected.container_name.as_str())?;
        if let Some(digest) = &digest {
            let result = self.captured(
                selected,
                &[
                    spacesuit_admission_supervisor::EXECUTABLE.into(),
                    "verify-requirements".into(),
                    digest.as_str().into(),
                ],
                zeroize::Zeroizing::new(Vec::new()),
                1024,
                Duration::from_secs(5),
            )?;
            if result.exit_code != Some(0) {
                return Err(requirements_conflict());
            }
        }
        Ok(digest)
    }

    pub fn reconcile_codex_managed_requirements(
        &self,
        resources: &KubernetesResourceSet,
        requirements: Option<PreparedManagedCodexRequirements>,
    ) -> Result<(), ProviderFailure> {
        if resources.mode() == PrivilegeMode::Strong {
            let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
            let expected = requirements.map(|value| value.into_parts().0);
            if self.verify_strong_requirements(resources, &selected)? != expected {
                return Err(requirements_conflict().into());
            }
            return Ok(());
        }
        materialize::reconcile_managed_requirements(requirements, &mut |_, argv, input| {
            let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
            self.package_command(
                &selected,
                argv,
                true,
                input.map_or_else(Default::default, SecretBytes::into_zeroizing),
                Duration::from_secs(30),
            )
            .map_err(Into::into)
        })
    }

    fn materialization_command(
        &self,
        resources: &KubernetesResourceSet,
        _gate: WorkloadGate,
        argv: Vec<String>,
        input: Option<SecretBytes>,
    ) -> Result<CapturedExecResult, ProviderFailure> {
        // No publication can use the retained-transport exception. This also
        // permits the intentionally drained Codex process during auth refresh.
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        self.captured(
            &selected,
            &argv,
            input.map_or_else(Default::default, SecretBytes::into_zeroizing),
            4 * 1024 * 1024,
            Duration::from_secs(60),
        )
        .map_err(Into::into)
    }

    pub fn reconcile_projection_files(
        &self,
        resources: &KubernetesResourceSet,
        previous: &[ProjectionFileRecord],
        files: Vec<ProjectionFile>,
    ) -> Result<Vec<ProjectionFileRecord>, ProviderFailure> {
        materialize::reconcile_files(
            resources.primary_ownership(),
            resources.runtime_user().as_str(),
            previous,
            files,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
    }

    pub fn publish_launch_inputs(
        &self,
        resources: &KubernetesResourceSet,
        inputs: materialize::LaunchInputs,
    ) -> Result<(), ProviderFailure> {
        if resources.mode() != PrivilegeMode::Default {
            return Err(requirements_conflict().into());
        }
        materialize::publish_launch_inputs(
            resources.primary_ownership(),
            resources.runtime_user(),
            resources.workspace_id(),
            inputs,
            &mut |command_budgets, argv, input| {
                let (selected, primary, _) =
                    self.current_primary(resources, RuntimeTransportAccess::New)?;
                if !primary.app_server_processes.is_empty() {
                    return Err(requirements_conflict().into());
                }
                self.captured(
                    &selected,
                    &argv,
                    input.map_or_else(Default::default, SecretBytes::into_zeroizing),
                    4 * 1024 * 1024,
                    Duration::from_secs(60 * command_budgets as u64),
                )
                .map_err(Into::into)
            },
        )
        .map(|_| ())
    }

    pub fn publish_generated(
        &self,
        resources: &KubernetesResourceSet,
        files: Vec<ProjectionFile>,
    ) -> Result<(), ProviderFailure> {
        materialize::publish_files(
            resources.primary_ownership(),
            files,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
        .map(|_| ())
    }

    pub fn publish_context_injection(
        &self,
        resources: &KubernetesResourceSet,
        files: Vec<ContextInjectionFile>,
    ) -> Result<(), ProviderFailure> {
        materialize::publish_context(
            resources.primary_ownership(),
            resources.workspace_id(),
            files,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
        .map(|_| ())
    }

    pub fn authentication_matches(
        &self,
        resources: &KubernetesResourceSet,
        snapshot: &AuthenticationSnapshot,
    ) -> Result<bool, ProviderFailure> {
        materialize::authentication_matches(
            resources.runtime_user(),
            snapshot,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
    }

    pub fn has_authentication(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<bool, ProviderFailure> {
        materialize::has_authentication(resources.runtime_user(), &mut |gate, argv, input| {
            self.materialization_command(resources, gate, argv, input)
        })
    }

    pub fn publish_authentication(
        &self,
        resources: &KubernetesResourceSet,
        snapshot: AuthenticationSnapshot,
    ) -> Result<(), ProviderFailure> {
        materialize::publish_authentication(
            resources.primary_ownership(),
            resources.runtime_user(),
            snapshot,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn requirements_bind_the_exact_read_only_bootstrap_file() {
        let configuration: ConfigMap = serde_json::from_value(json!({
            "metadata":{"name":"owned-bootstrap"}, "immutable":true,
            "data":{"requirements.toml":"features.hooks = true\n"}
        }))
        .unwrap();
        let pod: Pod = serde_json::from_value(json!({"spec":{
            "containers":[{"name":"environment","volumeMounts":[{
                "name":"ssh","mountPath":"/etc/codex/requirements.toml",
                "subPath":"requirements.toml","readOnly":true
            }]}],
            "volumes":[{"name":"ssh","configMap":{"name":"owned-bootstrap","defaultMode":292}}]
        }}))
        .unwrap();
        assert_eq!(
            mounted_requirements(&configuration, &pod, "environment").unwrap(),
            Some(
                Digest::try_from(
                    "sha256:6808d73c054ec08def85c6ea49dff6f8e0f7865c66e4684d9aacc397ca291972"
                        .to_owned()
                )
                .unwrap()
            )
        );

        for (path, value) in [
            ("/spec/containers/0/volumeMounts/0/readOnly", json!(false)),
            (
                "/spec/containers/0/volumeMounts/0/subPath",
                json!("sshd_config"),
            ),
            ("/spec/volumes/0/configMap/name", json!("other-bootstrap")),
            ("/spec/volumes/0/configMap/defaultMode", json!(0o644)),
            ("/spec/containers/0/volumeMounts", json!([])),
        ] {
            let mut changed = serde_json::to_value(&pod).unwrap();
            *changed.pointer_mut(path).unwrap() = value;
            let changed = serde_json::from_value(changed).unwrap();
            assert!(
                mounted_requirements(&configuration, &changed, "environment").is_err(),
                "{path}"
            );
        }

        let mut absent = configuration;
        absent.data.as_mut().unwrap().remove("requirements.toml");
        assert!(mounted_requirements(&absent, &pod, "environment").is_err());
        let mut no_mount = pod;
        no_mount.spec.as_mut().unwrap().containers[0].volume_mounts = None;
        assert_eq!(
            mounted_requirements(&absent, &no_mount, "environment").unwrap(),
            None
        );
    }
}
