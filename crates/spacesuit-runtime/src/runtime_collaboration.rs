//! Deployment ownership in the existing Controller state. The provider owns
//! communication history; the Hub owns transport authority and bindings.
use super::*;
use serde_json::json;
use spacesuit_collaboration_protocol::{
    self as wire,
    payload::{Bundle, Descriptor},
};

#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "serde_json::Value", into = "serde_json::Value")]
pub(super) struct DeploymentState {
    release: Option<String>,
    pending_release: Option<String>,
    pending_configuration: Option<PendingConfiguration>,
    garbage_release: Option<String>,
    removing: bool,
    hub_removed: bool,
    retry_at: u64,
    cursor: Option<Id>,
    project_cursor: Option<Id>,
    projects: BTreeMap<Id, Project>,
    unsupported: Option<serde_json::Value>,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CurrentDeployment {
    version: u32,
    release: Option<String>,
    pending_release: Option<String>,
    pending_configuration: Option<PendingConfiguration>,
    garbage_release: Option<String>,
    removing: bool,
    hub_removed: bool,
    retry_at: u64,
    cursor: Option<Id>,
    project_cursor: Option<Id>,
    projects: BTreeMap<Id, Project>,
}
impl std::fmt::Debug for DeploymentState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeploymentState")
            .field("supported", &self.unsupported.is_none())
            .field("projects", &self.projects.len())
            .finish_non_exhaustive()
    }
}
impl TryFrom<serde_json::Value> for DeploymentState {
    type Error = &'static str;
    fn try_from(value: serde_json::Value) -> Result<Self, Self::Error> {
        if !serde_json::to_vec(&value)
            .is_ok_and(|bytes| bytes.len() as u64 <= MAX_BACKEND_STATE_BYTES)
        {
            return Err("collaboration namespace exceeds the existing state bound");
        }
        let state = if value.get("version").and_then(serde_json::Value::as_u64) == Some(3) {
            let current: CurrentDeployment =
                serde_json::from_value(value).map_err(|_| "collaboration deployment is invalid")?;
            Self {
                release: current.release,
                pending_release: current.pending_release,
                pending_configuration: current.pending_configuration,
                garbage_release: current.garbage_release,
                removing: current.removing,
                hub_removed: current.hub_removed,
                retry_at: current.retry_at,
                cursor: current.cursor,
                project_cursor: current.project_cursor,
                projects: current.projects,
                unsupported: None,
            }
        } else {
            Self {
                unsupported: Some(value),
                ..Self::default()
            }
        };
        state
            .validate()
            .map_err(|_| "collaboration deployment is invalid")?;
        Ok(state)
    }
}
impl From<DeploymentState> for serde_json::Value {
    fn from(state: DeploymentState) -> Self {
        state.unsupported.unwrap_or_else(|| {
            serde_json::to_value(CurrentDeployment {
                version: 3,
                release: state.release,
                pending_release: state.pending_release,
                pending_configuration: state.pending_configuration,
                garbage_release: state.garbage_release,
                removing: state.removing,
                hub_removed: state.hub_removed,
                retry_at: state.retry_at,
                cursor: state.cursor,
                project_cursor: state.project_cursor,
                projects: state.projects,
            })
            .expect("deployment metadata is serializable")
        })
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PendingConfiguration {
    project: Id,
    digest: Digest,
    configuration: wire::Configuration,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Project {
    configuration: wire::Configuration,
    configuration_digest: Digest,
    generation: u64,
    descriptor: Descriptor,
    environments: BTreeMap<Id, u64>,
}

pub(super) struct RecoveryCheck {
    pub project: Id,
    deployment: DeploymentState,
    now: u64,
}
impl DeploymentState {
    pub(super) fn validate(&self) -> Result<(), HostControlError> {
        if let Some(value) = &self.unsupported {
            return if self.projects.is_empty()
                && self.release.is_none()
                && self.pending_release.is_none()
                && self.pending_configuration.is_none()
                && self.garbage_release.is_none()
                && !self.removing
                && !self.hub_removed
                && self.retry_at == 0
                && self.cursor.is_none()
                && self.project_cursor.is_none()
                && serde_json::to_vec(value)
                    .is_ok_and(|bytes| bytes.len() as u64 <= MAX_BACKEND_STATE_BYTES)
            {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        if self.projects.len() > wire::MAX_PROJECTS
            || self
                .release
                .iter()
                .chain(self.pending_release.iter())
                .chain(self.garbage_release.iter())
                .any(|v| !wire::payload::is_digest(v))
            || self.pending_release.is_some() != self.pending_configuration.is_some()
            || self
                .pending_configuration
                .as_ref()
                .is_some_and(|p| p.configuration.validate().is_err())
            || self
                .projects
                .values()
                .map(|p| p.environments.len())
                .sum::<usize>()
                > 256
            || self.projects.values().any(|p| {
                p.configuration.validate().is_err()
                    || p.descriptor.validate().is_err()
                    || p.generation == 0
            })
        {
            return Err(invalid());
        }
        Ok(())
    }
}
fn invalid() -> HostControlError {
    HostControlError::invalid("collaboration deployment is invalid or unavailable")
}
fn value_u64(value: &serde_json::Value, field: &str) -> Result<u64, HostControlError> {
    value
        .get(field)
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(invalid)
}

fn bundle_file(path: &Path) -> Result<fs::File, HostControlError> {
    let metadata = fs::symlink_metadata(path).map_err(|e| storage_failure(&e))?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() > wire::payload::MAX_BUNDLE_BYTES as u64
    {
        return Err(invalid());
    }
    let file = fs::File::open(path).map_err(|e| storage_failure(&e))?;
    let opened = file.metadata().map_err(|e| storage_failure(&e))?;
    if opened.len() != metadata.len() {
        return Err(invalid());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let owner = fs::metadata(path.parent().ok_or_else(invalid)?)
            .map_err(|e| storage_failure(&e))?
            .uid();
        if metadata.nlink() != 1
            || metadata.uid() != owner
            || metadata.mode() & 0o077 != 0
            || metadata.dev() != opened.dev()
            || metadata.ino() != opened.ino()
        {
            return Err(invalid());
        }
    }
    Ok(file)
}

fn read_bundle(path: &Path) -> Result<Bundle, HostControlError> {
    let mut bytes = Vec::new();
    bundle_file(path)?
        .take((wire::payload::MAX_BUNDLE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| storage_failure(&e))?;
    if bytes.len() > wire::payload::MAX_BUNDLE_BYTES {
        return Err(invalid());
    }
    let bundle: Bundle = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    bundle.validate_contents().map_err(|_| invalid())?;
    Ok(bundle)
}

impl<R: RuntimeResources> RuntimeControllerService<R> {
    pub fn configure_collaboration(
        &mut self,
        project: &Id,
        digest: &Digest,
        configuration: &wire::Configuration,
        incoming: Option<&Bundle>,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        configuration.validate().map_err(|_| invalid())?;
        if self
            .backend
            .state
            .collaboration
            .as_ref()
            .is_some_and(|d| d.unsupported.is_some())
        {
            if configuration.enabled {
                return Err(HostControlError::backend_rejected(
                    "retained unsupported collaboration data requires explicit disposition before activation",
                ));
            }
            return Ok(ControllerAdminResponse::CollaborationConfigured {
                enabled: false,
                generation: 0,
                ready_environments: 0,
                cleanup_pending: 1,
            });
        }
        if self
            .backend
            .state
            .collaboration
            .as_ref()
            .is_some_and(|d| d.removing)
        {
            self.finish_collaboration_removal()?;
        }
        self.collect_collaboration_bundle()?;
        if !self.projects.contains_key(project)
            && !self
                .backend
                .state
                .environments
                .values()
                .any(|e| &e.resources.project_id().clone() == project)
        {
            return Err(invalid());
        }
        if !configuration.enabled
            && self.backend.state.collaboration.as_ref().is_none_or(|d| {
                !d.projects.contains_key(project)
                    && d.pending_configuration
                        .as_ref()
                        .is_none_or(|p| &p.project != project)
            })
        {
            return Ok(ControllerAdminResponse::CollaborationConfigured {
                enabled: false,
                generation: 0,
                ready_environments: 0,
                cleanup_pending: 0,
            });
        }
        let root = self.backend.store.root.join("collaboration");
        ensure_private_directory(&root)?;
        let bundle = if let Some(bundle) = incoming {
            bundle.validate().map_err(|_| invalid())?;
            bundle.clone()
        } else {
            self.collaboration_bundle()?
        };
        let release = wire::digest(&wire::canonical(&bundle.manifest).map_err(|_| invalid())?);
        let path = root.join(format!("{release}.json"));
        let previous = self
            .backend
            .state
            .collaboration
            .as_ref()
            .and_then(|d| d.release.clone());
        if self
            .backend
            .state
            .collaboration
            .as_ref()
            .and_then(|d| d.pending_release.as_ref())
            .is_some_and(|pending| pending != &release)
        {
            return Err(HostControlError::backend_rejected(
                "finish the pending collaboration payload deployment before selecting another release",
            ));
        }
        self.reclaim_collaboration_cache(&root, &release)?;
        if !path.exists() {
            crate::project::write(&path, &bundle)?;
        }
        let retained = read_bundle(&path)?;
        if retained != bundle {
            return Err(invalid());
        }
        let mut state = self.backend.state.clone();
        let deployment = state
            .collaboration
            .get_or_insert_with(DeploymentState::default);
        if deployment.projects.len() >= wire::MAX_PROJECTS
            && !deployment.projects.contains_key(project)
        {
            return Err(invalid());
        }
        deployment.pending_release = Some(release.clone());
        deployment.pending_configuration = Some(PendingConfiguration {
            project: project.clone(),
            digest: digest.clone(),
            configuration: configuration.clone(),
        });
        deployment.retry_at = 0;
        self.backend.store.save(&state)?;
        self.backend.state = state;
        // Stage verified executable bytes before changing any Hub authority.
        let hub_configuration = wire::Configuration {
            enabled: true,
            ..wire::Configuration::default()
        };
        let descriptor = self
            .backend
            .provider
            .collaboration_payload(None, &bundle, &hub_configuration, 0)
            .map_err(spacesuit_core::backend::effect_failure)?;
        if previous.as_ref() != Some(&release) {
            self.backend
                .provider
                .collaboration_hub("set-collaboration-payload", json!(descriptor))?;
        }
        let status = self.backend.provider.collaboration_hub(
            "configure-collaboration",
            json!({
                "projectId": project, "configuration": configuration, "descriptor": descriptor,
            }),
        )?;
        let generation = value_u64(&status, "generation")?;
        if generation == 0 && configuration.enabled {
            return Err(invalid());
        }
        let mut state = self.backend.state.clone();
        let deployment = state.collaboration.as_mut().ok_or_else(invalid)?;
        if previous.as_ref() != Some(&release) {
            for retained in deployment.projects.values_mut() {
                retained.descriptor = descriptor.clone();
                retained.environments.clear();
            }
        }
        let existing = deployment.projects.get(project);
        let environments = existing
            .filter(|p| p.generation == generation && p.descriptor == descriptor)
            .map(|p| p.environments.clone())
            .unwrap_or_default();
        deployment.release = Some(release.clone());
        deployment.hub_removed = false;
        deployment.pending_release = None;
        deployment.pending_configuration = None;
        deployment.garbage_release = previous.clone().filter(|old| old != &release);
        if generation > 0 {
            deployment.projects.insert(
                project.clone(),
                Project {
                    configuration: configuration.clone(),
                    configuration_digest: digest.clone(),
                    generation,
                    descriptor,
                    environments,
                },
            );
        }
        let remove_empty = deployment.projects.is_empty();
        deployment.removing = remove_empty;
        self.backend.store.save(&state)?;
        self.backend.state = state;
        self.collect_collaboration_bundle()?;
        if remove_empty {
            self.finish_collaboration_removal()?;
            return Ok(ControllerAdminResponse::CollaborationConfigured {
                enabled: false,
                generation: 0,
                ready_environments: 0,
                cleanup_pending: 0,
            });
        }
        // Explicit refresh includes current running environments; it creates no
        // compute and never changes their retained launch definitions.
        let environments = self
            .backend
            .state
            .environments
            .iter()
            .filter(|(_, e)| &e.resources.project_id().clone() == project)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for environment in environments {
            let _ = self.reconcile_collaboration_environment(&environment);
        }
        self.collaboration_status(project)
    }

    fn collaboration_bundle(&self) -> Result<Bundle, HostControlError> {
        let deployment = self
            .backend
            .state
            .collaboration
            .as_ref()
            .ok_or_else(invalid)?;
        let release = deployment
            .pending_release
            .as_ref()
            .or(deployment.release.as_ref())
            .ok_or_else(invalid)?;
        let bundle = read_bundle(
            &self
                .backend
                .store
                .root
                .join("collaboration")
                .join(format!("{release}.json")),
        )?;
        if wire::digest(&wire::canonical(&bundle.manifest).map_err(|_| invalid())?) != *release {
            return Err(invalid());
        }
        Ok(bundle)
    }

    fn remove_collaboration_bundle(&self, release: &str) -> Result<(), HostControlError> {
        if !wire::payload::is_digest(release) {
            return Err(invalid());
        }
        let path = self
            .backend
            .store
            .root
            .join("collaboration")
            .join(format!("{release}.json"));
        if !path.exists() {
            return Ok(());
        }
        let retained = read_bundle(&path)?;
        if wire::digest(&wire::canonical(&retained.manifest).map_err(|_| invalid())?) != release {
            return Err(invalid());
        }
        fs::remove_file(path).map_err(|e| storage_failure(&e))
    }

    fn collect_collaboration_bundle(&mut self) -> Result<(), HostControlError> {
        let Some(release) = self
            .backend
            .state
            .collaboration
            .as_ref()
            .and_then(|d| d.garbage_release.clone())
        else {
            return Ok(());
        };
        self.remove_collaboration_bundle(&release)?;
        let mut state = self.backend.state.clone();
        state
            .collaboration
            .as_mut()
            .ok_or_else(invalid)?
            .garbage_release = None;
        self.backend.store.save(&state)?;
        self.backend.state = state;
        Ok(())
    }

    fn reclaim_collaboration_cache(
        &self,
        root: &Path,
        incoming: &str,
    ) -> Result<(), HostControlError> {
        let retained = self.backend.state.collaboration.as_ref();
        let mut entries = fs::read_dir(root).map_err(|e| storage_failure(&e))?;
        // One active bundle and one staged bundle; a failed atomic write can
        // leave only its fixed .new sibling. Unknown files are never removed.
        for _ in 0..3 {
            let Some(entry) = entries.next() else {
                return Ok(());
            };
            let path = entry.map_err(|e| storage_failure(&e))?.path();
            let release = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| wire::payload::is_digest(s))
                .ok_or_else(invalid)?;
            let extension = path
                .extension()
                .and_then(|s| s.to_str())
                .ok_or_else(invalid)?;
            if !matches!(extension, "json" | "new") {
                return Err(invalid());
            }
            if extension == "new" {
                // The Controller alone owns fixed atomic-stage files here.
                drop(bundle_file(&path)?);
                fs::remove_file(&path).map_err(|e| storage_failure(&e))?;
            } else if release != incoming
                && retained.is_none_or(|d| {
                    d.release.as_deref() != Some(release)
                        && d.pending_release.as_deref() != Some(release)
                })
            {
                self.remove_collaboration_bundle(release)?;
            }
        }
        if entries.next().is_some() {
            return Err(invalid());
        }
        Ok(())
    }

    fn finish_collaboration_removal(&mut self) -> Result<(), HostControlError> {
        let deployment = self
            .backend
            .state
            .collaboration
            .as_ref()
            .ok_or_else(invalid)?;
        let release = deployment.release.clone().ok_or_else(invalid)?;
        let hub_removed = deployment.hub_removed;
        let path = self
            .backend
            .store
            .root
            .join("collaboration")
            .join(format!("{release}.json"));
        if path.try_exists().map_err(|e| storage_failure(&e))? {
            if !hub_removed {
                let bundle = self.collaboration_bundle()?;
                self.backend
                    .provider
                    .collaboration_payload(None, &bundle, &wire::Configuration::default(), 0)
                    .map_err(spacesuit_core::backend::effect_failure)?;
            }
            self.remove_collaboration_bundle(&release)?;
        }
        let root = self.backend.store.root.join("collaboration");
        if root.try_exists().map_err(|e| storage_failure(&e))? {
            fs::remove_dir(root).map_err(|e| storage_failure(&e))?;
        }
        let mut state = self.backend.state.clone();
        state.collaboration = None;
        self.backend.store.save(&state)?;
        self.backend.state = state;
        Ok(())
    }

    pub(super) fn collaboration_environment_pending(
        &self,
        project_id: &Id,
        environment_id: &Id,
        generation: u64,
    ) -> bool {
        self.backend
            .state
            .collaboration
            .as_ref()
            .is_some_and(|deployment| {
                deployment
                    .pending_configuration
                    .as_ref()
                    .is_some_and(|pending| &pending.project == project_id)
                    || deployment
                        .pending_release
                        .as_ref()
                        .is_some_and(|pending| Some(pending) != deployment.release.as_ref())
                    || deployment.projects.get(project_id).is_some_and(|project| {
                        project.configuration.enabled
                            && project.environments.get(environment_id) != Some(&generation)
                    })
            })
    }

    pub(super) fn reconcile_collaboration_environment(
        &mut self,
        environment_id: &Id,
    ) -> Result<(), HostControlError> {
        let Some(environment) = self.backend.state.environments.get(environment_id).cloned() else {
            return Ok(());
        };
        let project_id = environment.resources.project_id().clone().clone();
        let Some(mut project) = self
            .backend
            .state
            .collaboration
            .as_ref()
            .and_then(|d| d.projects.get(&project_id))
            .cloned()
        else {
            return Ok(());
        };
        if project.environments.get(environment_id) == Some(&environment.environment_generation) {
            return Ok(());
        }
        if !project.configuration.enabled {
            let status = self
                .backend
                .provider
                .collaboration_hub("get-collaboration", json!({ "projectId": project_id }))?;
            project.generation = value_u64(&status, "generation")?;
            if project.generation == 0 {
                return Err(invalid());
            }
        }
        let bundle = self.collaboration_bundle()?;
        let descriptor = self
            .backend
            .provider
            .collaboration_payload(
                Some(&environment.resources),
                &bundle,
                &project.configuration,
                project.generation,
            )
            .map_err(spacesuit_core::backend::effect_failure)?;
        self.backend.provider.collaboration_hub("register-collaboration-environment", json!({
            "projectId": project_id, "environmentId": environment_id, "environmentGeneration": environment.environment_generation,
            "configurationGeneration": project.generation, "descriptor": descriptor, "ready": project.configuration.enabled, "cleanupPending": false,
        }))?;
        let mut state = self.backend.state.clone();
        let deployment = state.collaboration.as_mut().ok_or_else(invalid)?;
        deployment
            .projects
            .get_mut(&project_id)
            .ok_or_else(invalid)?
            .environments
            .insert(environment_id.clone(), environment.environment_generation);
        if !project.configuration.enabled {
            deployment.retry_at = 0;
        }
        self.backend.store.save(&state)?;
        self.backend.state = state;
        Ok(())
    }

    fn collaboration_status(
        &mut self,
        project_id: &Id,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        let status = self
            .backend
            .provider
            .collaboration_hub("get-collaboration", json!({ "projectId": project_id }))?;
        let pending = self
            .backend
            .state
            .environments
            .iter()
            .filter(|(id, e)| {
                &e.resources.project_id().clone() == project_id
                    && self
                        .backend
                        .state
                        .collaboration
                        .as_ref()
                        .and_then(|d| d.projects.get(project_id))
                        .is_some_and(|p| p.environments.get(*id) != Some(&e.environment_generation))
            })
            .count();
        Ok(ControllerAdminResponse::CollaborationConfigured {
            enabled: status
                .get("enabled")
                .and_then(serde_json::Value::as_bool)
                .ok_or_else(invalid)?,
            generation: value_u64(&status, "generation")?,
            ready_environments: value_u64(&status, "readyEnvironments")? as usize,
            cleanup_pending: (value_u64(&status, "cleanupPending")? as usize).max(pending),
        })
    }

    /// Wake the existing service loop for known cleanup, without speeding up
    /// ordinary environment recovery or scheduling work for enabled idle projects.
    pub fn collaboration_cleanup_wait_bound(&self, now: u64) -> Option<std::time::Duration> {
        let deployment = self.backend.state.collaboration.as_ref()?;
        let all_disabled = deployment
            .projects
            .values()
            .all(|p| !p.configuration.enabled);
        let pending =
            deployment.removing
                || deployment
                    .pending_configuration
                    .as_ref()
                    .is_some_and(|p| !p.configuration.enabled)
                || deployment.projects.iter().any(|(id, project)| {
                    !project.configuration.enabled
                        && (all_disabled
                            || self.backend.state.environments.iter().any(
                                |(environment, state)| {
                                    &state.resources.project_id().clone() == id
                                        && project.environments.get(environment)
                                            != Some(&state.environment_generation)
                                },
                            ))
                });
        pending.then(|| std::time::Duration::from_secs(deployment.retry_at.saturating_sub(now)))
    }

    /// Perform one already-due cleanup step in the Controller's serialized loop.
    pub fn recover_collaboration_cleanup(&mut self, now: u64) -> Result<(), HostControlError> {
        if self.collaboration_cleanup_wait_bound(now) == Some(std::time::Duration::ZERO) {
            // Only known cleanup is eligible here. Healthy project checks run
            // in the same worker as the environment survey.
            self.prepare_collaboration_recovery(false)?;
        }
        Ok(())
    }

    pub(super) fn prepare_collaboration_recovery(
        &mut self,
        check_projects: bool,
    ) -> Result<Option<RecoveryCheck>, HostControlError> {
        if self
            .backend
            .state
            .collaboration
            .as_ref()
            .is_some_and(|d| d.unsupported.is_some())
        {
            return Ok(None);
        }
        self.collect_collaboration_bundle()?;
        let Some(deployment) = self.backend.state.collaboration.as_ref() else {
            let root = self.backend.store.root.join("collaboration");
            if root.try_exists().map_err(|e| storage_failure(&e))? {
                ensure_private_directory(&root)?;
                self.reclaim_collaboration_cache(&root, "")?;
                fs::remove_dir(root).map_err(|e| storage_failure(&e))?;
            }
            return Ok(None);
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| invalid())?
            .as_secs();
        if now < deployment.retry_at {
            return Ok(None);
        }
        let pending = deployment.pending_configuration.clone();
        let removing = deployment.removing;
        let mut state = self.backend.state.clone();
        state.collaboration.as_mut().ok_or_else(invalid)?.retry_at = now.saturating_add(5);
        self.backend.store.save(&state)?;
        self.backend.state = state;
        if removing {
            return self.finish_collaboration_removal().map(|()| None);
        }
        if let Some(mut pending) = pending {
            let status = self
                .backend
                .provider
                .collaboration_hub("get-collaboration", json!({ "projectId": pending.project }))?;
            if status
                .get("radioEnabled")
                .and_then(serde_json::Value::as_bool)
                == Some(false)
            {
                pending.configuration.enabled = false;
            }
            return self
                .configure_collaboration(
                    &pending.project,
                    &pending.digest,
                    &pending.configuration,
                    None,
                )
                .map(|_| None);
        }
        let deployment = self
            .backend
            .state
            .collaboration
            .as_ref()
            .ok_or_else(invalid)?;
        // The Hub is authoritative for parent Radio disable/panic and project
        // withdrawal. Check one configured project per existing recovery pass.
        let configured = deployment
            .projects
            .iter()
            .filter(|(_, p)| check_projects && p.configuration.enabled)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        if let Some(project_id) = configured
            .iter()
            .find(|id| {
                deployment
                    .project_cursor
                    .as_ref()
                    .is_none_or(|old| *id > old)
            })
            .or(configured.first())
            .cloned()
        {
            let mut state = self.backend.state.clone();
            state
                .collaboration
                .as_mut()
                .ok_or_else(invalid)?
                .project_cursor = Some(project_id.clone());
            self.backend.store.save(&state)?;
            self.backend.state = state;
            return Ok(Some(RecoveryCheck {
                project: project_id,
                deployment: self
                    .backend
                    .state
                    .collaboration
                    .clone()
                    .ok_or_else(invalid)?,
                now,
            }));
        }
        self.finish_collaboration_recovery(now)?;
        Ok(None)
    }

    pub(super) fn accept_collaboration_recovery(
        &mut self,
        check: RecoveryCheck,
        status: Result<serde_json::Value, HostControlError>,
    ) -> Result<(), HostControlError> {
        if self.backend.state.collaboration.as_ref() != Some(&check.deployment) {
            return Ok(());
        }
        let status = status?;
        let project_id = check.project;
        if status.get("enabled").and_then(serde_json::Value::as_bool) == Some(false) {
            let generation = value_u64(&status, "generation")?;
            if generation == 0 {
                return Err(invalid());
            }
            let mut state = self.backend.state.clone();
            let project = state
                .collaboration
                .as_mut()
                .ok_or_else(invalid)?
                .projects
                .get_mut(&project_id)
                .ok_or_else(invalid)?;
            project.configuration.enabled = false;
            project.generation = generation;
            project.environments.clear();
            if status
                .get("radioEnabled")
                .and_then(serde_json::Value::as_bool)
                == Some(false)
            {
                for project in state
                    .collaboration
                    .as_mut()
                    .ok_or_else(invalid)?
                    .projects
                    .values_mut()
                {
                    project.configuration.enabled = false;
                    project.environments.clear();
                }
            }
            self.backend.store.save(&state)?;
            self.backend.state = state;
        }
        self.finish_collaboration_recovery(check.now)
    }

    #[cfg(test)]
    pub(super) fn reconcile_collaboration(&mut self) -> Result<(), HostControlError> {
        if let Some(check) = self.prepare_collaboration_recovery(true)? {
            let status = self
                .backend
                .provider
                .collaboration_hub("get-collaboration", json!({ "projectId": check.project }));
            self.accept_collaboration_recovery(check, status)?;
        }
        Ok(())
    }

    fn finish_collaboration_recovery(&mut self, now: u64) -> Result<(), HostControlError> {
        // Local payload retirement must not wait on an unreachable agent.
        // Keep the verified bundle only while remote owned cleanup needs it.
        self.retire_collaboration_hub()?;
        let deployment = self
            .backend
            .state
            .collaboration
            .as_ref()
            .ok_or_else(invalid)?;
        let cursor = deployment.cursor.clone();
        let candidates = self
            .backend
            .state
            .environments
            .iter()
            .filter(|(id, e)| {
                deployment
                    .projects
                    .get(&e.resources.project_id().clone())
                    .is_some_and(|p| p.environments.get(*id) != Some(&e.environment_generation))
            })
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        if let Some(environment) = candidates
            .iter()
            .find(|id| cursor.as_ref().is_none_or(|old| *id > old))
            .or(candidates.first())
            .cloned()
        {
            let mut state = self.backend.state.clone();
            state.collaboration.as_mut().ok_or_else(invalid)?.cursor = Some(environment.clone());
            self.backend.store.save(&state)?;
            self.backend.state = state;
            return self.reconcile_collaboration_environment(&environment);
        }
        if deployment
            .projects
            .values()
            .any(|p| p.configuration.enabled)
        {
            return Ok(());
        }
        let Some(project_id) = deployment.projects.keys().next().cloned() else {
            return Ok(());
        };
        let status = self
            .backend
            .provider
            .collaboration_hub("get-collaboration", json!({ "projectId": project_id }))?;
        if value_u64(&status, "pendingFiles")? != 0
            || status
                .get("workerRunning")
                .and_then(serde_json::Value::as_bool)
                != Some(false)
        {
            // A reachable Hub is still reaping its child or removing owned transport files.
            // Retry promptly; transport/storage failures retain the five-second
            // backoff committed before the attempt above.
            let mut state = self.backend.state.clone();
            state.collaboration.as_mut().ok_or_else(invalid)?.retry_at = now.saturating_add(1);
            self.backend.store.save(&state)?;
            self.backend.state = state;
            return Ok(());
        }
        let mut state = self.backend.state.clone();
        state.collaboration.as_mut().ok_or_else(invalid)?.removing = true;
        self.backend.store.save(&state)?;
        self.backend.state = state;
        self.finish_collaboration_removal()
    }

    fn retire_collaboration_hub(&mut self) -> Result<(), HostControlError> {
        let deployment = self
            .backend
            .state
            .collaboration
            .as_ref()
            .ok_or_else(invalid)?;
        if deployment.hub_removed
            || deployment
                .projects
                .values()
                .any(|p| p.configuration.enabled)
        {
            return Ok(());
        }
        let Some(project_id) = deployment.projects.keys().next() else {
            return Ok(());
        };
        let status = self
            .backend
            .provider
            .collaboration_hub("get-collaboration", json!({ "projectId": project_id }))?;
        if value_u64(&status, "pendingFiles")? != 0
            || status
                .get("workerRunning")
                .and_then(serde_json::Value::as_bool)
                != Some(false)
        {
            return Ok(());
        }
        let bundle = self.collaboration_bundle()?;
        self.backend
            .provider
            .collaboration_payload(None, &bundle, &wire::Configuration::default(), 0)
            .map_err(spacesuit_core::backend::effect_failure)?;
        let mut state = self.backend.state.clone();
        state
            .collaboration
            .as_mut()
            .ok_or_else(invalid)?
            .hub_removed = true;
        self.backend.store.save(&state)?;
        self.backend.state = state;
        Ok(())
    }
}
