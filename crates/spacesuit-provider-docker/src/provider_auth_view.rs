use super::*;
use spacesuit_core::projections::materialize::auth_view::{
    DIRECTORY, OUTPUT, SOURCE, SUBDIRECTORY,
};

/// Private storage belongs to one registered source on one compute generation.
pub(super) struct Volume {
    name: String,
    labels: BTreeMap<String, String>,
}

impl Volume {
    fn new(
        owner: &str,
        environment: &str,
        workspace: &str,
        nonce: &str,
        target: &str,
        source: &Digest,
    ) -> Self {
        let labels: BTreeMap<_, _> = [
            (LABEL_OWNER, owner),
            (LABEL_ENVIRONMENT, environment),
            (LABEL_WORKSPACE, workspace),
            (LABEL_NONCE, nonce),
            (LABEL_TARGET, target),
            (LABEL_RESOURCE_KIND, "live-auth-volume"),
            ("dev.spacesuit.auth-source", source.as_str()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
        let digest = digest_json(&labels).expect("string ownership labels serialize");
        Self {
            name: format!("spacesuit-live-auth-{}", &digest.as_str()[7..39]),
            labels,
        }
    }

    pub(super) fn from_labels(labels: &BTreeMap<String, String>, source: &Digest) -> Option<Self> {
        Some(Self::new(
            labels.get(LABEL_OWNER)?,
            labels.get(LABEL_ENVIRONMENT)?,
            labels.get(LABEL_WORKSPACE)?,
            labels.get(LABEL_NONCE)?,
            labels.get(LABEL_TARGET)?,
            source,
        ))
    }

    pub(super) fn for_resources(resources: &DockerResourceSet, source: &Digest) -> Self {
        Self::new(
            resources.owner_id.as_str(),
            resources.environment_id.as_str(),
            resources.workspace_id.as_str(),
            resources.creation_nonce.as_str(),
            resources.target_fingerprint.as_str(),
            source,
        )
    }

    pub(super) fn read_only_mount(&self) -> String {
        format!(
            "type=volume,src={},dst={DIRECTORY},volume-subpath={SUBDIRECTORY},volume-nocopy,readonly",
            self.name
        )
    }

    fn owns(&self, actual: &VolumeObservation) -> bool {
        actual.name == self.name
            && actual.driver == "local"
            && actual.options.is_empty()
            && actual.labels == self.labels
    }

    fn mounted(&self, container: &ContainerObservation) -> bool {
        let declared: Vec<_> = container
            .host_config
            .mounts
            .iter()
            .filter(|m| m["Target"] == DIRECTORY)
            .collect();
        matches!(declared.as_slice(), [m] if m["Type"] == "volume" && m["Source"] == self.name
            && m["ReadOnly"] == true && m["VolumeOptions"]["NoCopy"] == true
            && m["VolumeOptions"]["Subpath"] == SUBDIRECTORY)
            && container
                .mounts
                .iter()
                .filter(|m| m.destination == DIRECTORY)
                .count()
                == 1
            && container.mounts.iter().any(|m| {
                m.destination == DIRECTORY
                    && m.kind == "volume"
                    && m.name == self.name
                    && !m.read_write
            })
    }
}

pub(super) fn mounted(container: &ContainerObservation, source: &Digest) -> bool {
    Volume::from_labels(&container.config.labels, source).is_some_and(|v| v.mounted(container))
}

impl DockerFoundationProvider {
    pub(super) fn prepare_auth_volume(&mut self, volume: &Volume) -> Result<(), ProviderFailure> {
        let created = self
            .observe_volume(&volume.name)
            .map_err(observation_failure)?
            .is_none();
        if created {
            let mut args = strings(["volume", "create", "--driver", "local"]);
            append_labels(&mut args, &volume.labels);
            args.push(volume.name.clone());
            self.successful_docker(args, true)?;
        }
        let result = self.auth_view_helper(volume, None, "prepare");
        if created && result.is_err() {
            self.remove_auth_volume(volume)?;
        }
        result
    }

    pub(super) fn publish_auth_view(
        &mut self,
        resources: &DockerResourceSet,
        mount: &ProjectionMount,
    ) -> Result<(), ProviderFailure> {
        let source =
            docker_host_path_argument(mount.source_path()).ok_or_else(provider_contract)?;
        if !mount.follows_auth_symlink()
            || mount.writable()
            || mount.target_path()
                != format!("{}/auth.json", codex_home_path(&resources.runtime_user))
            || Digest::of_text(&normalized_host_mount_source(&source))
                != *mount.source_path_digest()
            || !resources
                .projection_mounts
                .contains(&DockerProjectionMountRecord::from(mount))
        {
            return Err(provider_contract());
        }
        let observed = self
            .observe_container(&resources.container_name)
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        require_fresh_ownership(
            &self.target,
            &resources.container_name,
            &observed.config.labels,
            &resources.container_ownership,
        )?;
        let volume = Volume::for_resources(resources, mount.source_path_digest());
        if !observed.state.running
            || !volume.mounted(&observed)
            || resources
                .compute_instance_id
                .as_ref()
                .is_none_or(|id| id.as_str() != observed.id)
        {
            return Err(provider_contract());
        }
        self.auth_view_helper(&volume, Some(&source), "publish")
    }

    fn auth_view_helper(
        &mut self,
        volume: &Volume,
        source: Option<&str>,
        action: &str,
    ) -> Result<(), ProviderFailure> {
        if !self
            .observe_volume(&volume.name)
            .map_err(observation_failure)?
            .is_some_and(|actual| volume.owns(&actual))
        {
            return Err(provider_contract());
        }
        let controller = self
            .observe_container("spacesuit-runtime-controller")
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        const BINARY: &str = "/usr/local/bin/spacesuit-runtime-controller";
        if controller
            .config
            .labels
            .get("com.docker.compose.project")
            .map(String::as_str)
            != Some("spacesuit-system")
            || controller
                .config
                .labels
                .get("com.docker.compose.service")
                .map(String::as_str)
                != Some("runtime-controller")
            || controller.config.entrypoint != [BINARY]
            || Digest::try_from(controller.image_id.clone()).is_err()
        {
            return Err(provider_contract());
        }
        let mut args = strings([
            "run",
            "--rm",
            "--pull",
            "never",
            "--network",
            "none",
            "--read-only",
            "--cap-drop",
            "ALL",
            "--cap-add",
            "CHOWN",
            "--cap-add",
            "DAC_OVERRIDE",
            "--user",
            "0:0",
            "--security-opt",
            "no-new-privileges",
            "--log-driver",
            "none",
            "--pids-limit",
            "16",
            "--memory",
            "128m",
            "--entrypoint",
            BINARY,
            "--mount",
            &format!("type=volume,src={},dst={OUTPUT},volume-nocopy", volume.name),
        ]);
        if let Some(source) = source {
            let field = docker_mount_field(&format!("src={source}"));
            args.extend(strings([
                "--mount",
                &format!("type=bind,{field},dst={SOURCE},readonly"),
            ]));
        }
        args.extend(strings([&controller.image_id, "auth-view", action]));
        let result = self.docker(args)?;
        if result.exit_code == Some(0) {
            return Ok(());
        }
        if result.exit_code == Some(125) && source.is_some_and(|source| {
            let expected = format!(
                "invalid mount config for type \"bind\": bind source path does not exist: {source}"
            );
            String::from_utf8_lossy(&result.stderr).lines().any(|line| {
                line.strip_prefix("docker: Error response from daemon: ")
                    .or_else(|| line.strip_prefix("Error response from daemon: "))
                    .is_some_and(|message| message == expected)
            })
        }) {
            self.auth_view_helper(volume, None, "clear")?;
            return Ok(());
        }
        Err(ProviderFailure {
            diagnostic: None,
            retryable: true,
            may_have_mutated: false,
        })
    }

    pub(super) fn attached_auth_volume(
        &mut self,
        container: &ContainerObservation,
    ) -> Result<Option<Volume>, ProviderFailure> {
        let Some(mount) = container.mounts.iter().find(|m| m.destination == DIRECTORY) else {
            return Ok(None);
        };
        if !mount.name.starts_with("spacesuit-live-auth-") {
            return Ok(None);
        }
        let actual = self
            .observe_volume(&mount.name)
            .map_err(observation_failure)?
            .ok_or_else(provider_contract)?;
        let source = actual
            .labels
            .get("dev.spacesuit.auth-source")
            .cloned()
            .and_then(|value| Digest::try_from(value).ok())
            .ok_or_else(provider_contract)?;
        let volume =
            Volume::from_labels(&container.config.labels, &source).ok_or_else(provider_contract)?;
        if !volume.owns(&actual) || !volume.mounted(container) {
            return Err(provider_contract());
        }
        Ok(Some(volume))
    }

    pub(super) fn remove_auth_volume(&mut self, volume: &Volume) -> Result<(), ProviderFailure> {
        if let Some(actual) = self
            .observe_volume(&volume.name)
            .map_err(observation_failure)?
        {
            if !volume.owns(&actual) {
                return Err(provider_contract());
            }
            let proof = ownership_proof(&provider_id(&self.target)?, &volume.name, &actual.labels);
            self.remove_owned_volume(&volume.name, &proof)?;
        }
        Ok(())
    }
}
