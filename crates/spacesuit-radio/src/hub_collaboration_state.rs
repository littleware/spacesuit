//! Optional transport and provider binding records in the existing Hub state.
//! Provider history is authoritative. This record contains no message bodies.
use crate::{HubState, RadioError, RadioErrorCode, RadioId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use spacesuit_collaboration_protocol::{self as wire, communication, payload::Descriptor};
use std::collections::{BTreeMap, BTreeSet};

const VERSION: u32 = 3;
const MAX_PROJECT_METADATA: usize = 8 * 1024;
const MAX_LEGACY_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationRegistration {
    pub project_id: RadioId,
    pub configuration: wire::Configuration,
    pub descriptor: Option<Descriptor>,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompanionBinding {
    pub provider_registration_id: RadioId,
    pub conversation_id: RadioId,
    pub lobby_id: RadioId,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CompanionSetupPhase {
    CreateChannel,
    CreatingChannel,
    FindChannel,
    InviteOwner,
    CreateLobby,
    CreatingLobby,
    FindLobby,
    Blocked,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompanionSetup {
    pub intent: String,
    pub provider_registration_id: RadioId,
    pub phase: CompanionSetupPhase,
    pub channel: Option<RadioId>,
    pub cursor: Option<String>,
    pub failure: Option<communication::ErrorCode>,
}
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationReconciliation {
    pub pending: bool,
    pub rescan: bool,
    pub cursor: Option<communication::Cursor>,
    pub pages_completed: u64,
    pub failure: Option<communication::ErrorCode>,
}
impl CollaborationReconciliation {
    pub(crate) fn request(&mut self) {
        self.rescan |= self.pending;
        self.pending = true;
        self.failure = None;
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationProject {
    pub configuration: wire::Configuration,
    pub generation: u64,
    pub descriptor: Option<Descriptor>,
    pub cleanup_pending: bool,
    pub refresh: u64,
    pub binding: Option<CompanionBinding>,
    pub setup: Option<CompanionSetup>,
    pub reconciliation: CollaborationReconciliation,
}
impl CollaborationProject {
    fn revoke(&mut self) {
        if self.configuration.enabled {
            self.configuration.enabled = false;
            self.generation = self.generation.saturating_add(1);
            self.refresh = self.refresh.saturating_add(1);
            self.cleanup_pending = true;
        }
    }
    fn validate(&self) -> Result<(), RadioError> {
        if self.generation == 0
            || self.refresh == 0
            || self.configuration.validate().is_err()
            || (self.configuration.enabled && self.descriptor.is_none())
            || self
                .descriptor
                .as_ref()
                .is_some_and(|d| d.validate().is_err())
            || !serde_json::to_vec(&(&self.binding, &self.setup, &self.reconciliation))
                .is_ok_and(|bytes| bytes.len() <= MAX_PROJECT_METADATA)
        {
            return Err(invalid("collaboration project metadata is invalid"));
        }
        if let Some(setup) = &self.setup
            && (!wire::nonce(&setup.intent)
                || setup
                    .cursor
                    .as_ref()
                    .is_some_and(|s| s.is_empty() || s.len() > 4096 || s.contains('\0'))
                || (matches!(
                    setup.phase,
                    CompanionSetupPhase::InviteOwner
                        | CompanionSetupPhase::CreateLobby
                        | CompanionSetupPhase::CreatingLobby
                        | CompanionSetupPhase::FindLobby
                ) && setup.channel.is_none())
                || self.binding.is_some())
        {
            return Err(invalid("companion setup metadata is invalid"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationEnvironment {
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub configuration_generation: u64,
    pub descriptor: Descriptor,
    pub ready: bool,
    pub cleanup_pending: bool,
}
/// Only identities needed for exact owned file cleanup survive a restart.
/// No result, request, challenge nonce, peer prose or authority survives here.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationFiles {
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub call_id: String,
    pub expires_at: u64,
}
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "Value", into = "Value")]
#[derive(Default)]
pub struct HubCollaborationState {
    pub projects: BTreeMap<RadioId, CollaborationProject>,
    pub environments: BTreeMap<RadioId, CollaborationEnvironment>,
    pub files: Vec<CollaborationFiles>,
    pub worker_release: Option<String>,
    unsupported: Option<Value>,
}
impl std::fmt::Debug for HubCollaborationState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HubCollaborationState")
            .field("supported", &self.supported())
            .field("projects", &self.projects.len())
            .field("environments", &self.environments.len())
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CurrentState {
    version: u32,
    projects: BTreeMap<RadioId, CollaborationProject>,
    environments: BTreeMap<RadioId, CollaborationEnvironment>,
    files: Vec<CollaborationFiles>,
    worker_release: Option<String>,
}
impl TryFrom<Value> for HubCollaborationState {
    type Error = &'static str;
    fn try_from(value: Value) -> Result<Self, Self::Error> {
        if !serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() <= MAX_LEGACY_BYTES) {
            return Err("collaboration namespace exceeds the existing state bound");
        }
        let state = if value.get("version").and_then(Value::as_u64) == Some(u64::from(VERSION)) {
            let current: CurrentState =
                serde_json::from_value(value).map_err(|_| "collaboration metadata is invalid")?;
            Self {
                projects: current.projects,
                environments: current.environments,
                files: current.files,
                worker_release: current.worker_release,
                unsupported: None,
            }
        } else {
            // Unsupported historical data is opaque. It is never interpreted,
            // migrated, replayed, or silently removed by the replacement engine.
            Self {
                unsupported: Some(value),
                ..Self::default()
            }
        };
        state
            .validate()
            .map_err(|_| "collaboration metadata is invalid")?;
        Ok(state)
    }
}
impl From<HubCollaborationState> for Value {
    fn from(state: HubCollaborationState) -> Value {
        state.unsupported.unwrap_or_else(|| {
            serde_json::to_value(CurrentState {
                version: VERSION,
                projects: state.projects,
                environments: state.environments,
                files: state.files,
                worker_release: state.worker_release,
            })
            .expect("collaboration metadata is serializable")
        })
    }
}
impl HubCollaborationState {
    pub fn supported(&self) -> bool {
        self.unsupported.is_none()
    }
    pub(crate) fn validate(&self) -> Result<(), RadioError> {
        if let Some(value) = &self.unsupported {
            return if self.projects.is_empty()
                && self.environments.is_empty()
                && self.files.is_empty()
                && self.worker_release.is_none()
                && serde_json::to_vec(value).is_ok_and(|v| v.len() <= MAX_LEGACY_BYTES)
            {
                Ok(())
            } else {
                Err(invalid("unsupported collaboration data must remain opaque"))
            };
        }
        if self.projects.len() > 64
            || self.environments.len() > 256
            || self.files.len() > communication::MAX_CONTEXTS
            || self
                .worker_release
                .as_ref()
                .is_some_and(|release| !wire::payload::is_digest(release))
            || self
                .files
                .iter()
                .map(|file| &file.call_id)
                .collect::<BTreeSet<_>>()
                .len()
                != self.files.len()
        {
            return Err(invalid("collaboration transport metadata is invalid"));
        }
        for project in self.projects.values() {
            project.validate()?;
        }
        if self.environments.iter().any(|(id, e)| {
            id != &e.environment_id
                || e.environment_generation == 0
                || e.configuration_generation == 0
                || e.descriptor.validate().is_err()
                || !self.projects.contains_key(&e.project_id)
        }) || self.files.iter().any(|f| {
            !wire::nonce(&f.call_id)
                || f.environment_generation == 0
                || f.expires_at > communication::MAX_SAFE_INTEGER
                || !self.projects.contains_key(&f.project_id)
        }) {
            return Err(invalid("collaboration environment metadata is invalid"));
        }
        Ok(())
    }
}
fn invalid(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::InvalidState, false, message)
}
impl HubState {
    pub(crate) fn is_collaboration_channel(&self, provider: &RadioId, channel: &RadioId) -> bool {
        self.collaboration.as_ref().is_some_and(|metadata| {
            metadata.projects.values().any(|project| {
                project.binding.as_ref().is_some_and(|binding| {
                    &binding.provider_registration_id == provider
                        && &binding.conversation_id == channel
                })
            })
        })
    }
    pub(crate) fn retire_deleted_collaboration_environment(
        &mut self,
        project: &RadioId,
        environment: &RadioId,
    ) -> Result<(), RadioError> {
        if self.environment(environment).is_some() {
            return Err(invalid("collaboration environment is still registered"));
        }
        if let Some(metadata) = self.collaboration.as_mut().filter(|m| m.supported()) {
            if metadata
                .environments
                .get(environment)
                .is_some_and(|e| &e.project_id == project)
            {
                metadata.environments.remove(environment);
            }
            // The existing lifecycle verified that this exact compute/storage
            // was removed. Its staged files cannot remain in another route.
            metadata
                .files
                .retain(|f| &f.environment_id != environment || &f.project_id != project);
            if let Some(project) = metadata.projects.get_mut(project) {
                project.reconciliation.request();
            }
        }
        Ok(())
    }
    pub(crate) fn retire_deleted_collaboration_task(
        &mut self,
        project: &RadioId,
        thread: &RadioId,
    ) -> Result<(), RadioError> {
        if self.thread(thread).is_none_or(|t| {
            &t.project_id != project || t.lifecycle != crate::ThreadLifecycle::Deleted
        }) {
            return Err(invalid("collaboration task is not deleted"));
        }
        if let Some(record) = self
            .collaboration
            .as_mut()
            .and_then(|m| m.projects.get_mut(project))
        {
            record.reconciliation.request();
        }
        Ok(())
    }
    pub(crate) fn revoke_collaboration_project(&mut self, project_id: &RadioId) {
        let Some(metadata) = self.collaboration.as_mut() else {
            return;
        };
        if let Some(project) = metadata.projects.get_mut(project_id) {
            project.revoke();
        }
        for environment in metadata
            .environments
            .values_mut()
            .filter(|e| &e.project_id == project_id)
        {
            environment.ready = false;
            environment.cleanup_pending = true;
        }
    }
    pub(crate) fn revoke_collaboration(&mut self) {
        let Some(metadata) = self.collaboration.as_mut() else {
            return;
        };
        for project in metadata.projects.values_mut() {
            project.revoke();
        }
        for environment in metadata.environments.values_mut() {
            environment.ready = false;
            environment.cleanup_pending = true;
        }
    }
    pub fn collaboration(&self) -> Option<&HubCollaborationState> {
        self.collaboration.as_ref()
    }
    pub fn configure_collaboration(
        &mut self,
        request: CollaborationRegistration,
    ) -> Result<u64, RadioError> {
        request
            .configuration
            .validate()
            .map_err(|_| invalid("collaboration configuration is invalid"))?;
        if self.collaboration.as_ref().is_some_and(|m| !m.supported()) {
            return if request.configuration.enabled {
                Err(invalid(
                    "retained unsupported collaboration data blocks optional activation; explicit disposition is required",
                ))
            } else {
                Ok(0)
            };
        }
        if request.configuration.enabled
            && (!self.mode().enabled()
                || self.project(&request.project_id).is_none()
                || request.descriptor.is_none())
        {
            return Err(invalid(
                "collaboration requires a ready registered Radio project and payload",
            ));
        }
        if let Some(descriptor) = &request.descriptor {
            descriptor
                .validate()
                .map_err(|_| invalid("collaboration payload descriptor is invalid"))?;
        }
        if !request.configuration.enabled && self.collaboration.is_none() {
            return Ok(0);
        }
        let metadata = self
            .collaboration
            .get_or_insert_with(HubCollaborationState::default);
        let existing = metadata.projects.get(&request.project_id).cloned();
        if !request.configuration.enabled && existing.is_none() {
            return Ok(0);
        }
        if existing.is_none() && metadata.projects.len() >= 64 {
            return Err(invalid("collaboration project capacity is full"));
        }
        if request.configuration.enabled
            && metadata.projects.iter().any(|(id, p)| {
                id != &request.project_id
                    && p.configuration.enabled
                    && p.descriptor
                        .as_ref()
                        .zip(request.descriptor.as_ref())
                        .is_some_and(|(a, b)| a.release != b.release)
            })
        {
            return Err(invalid(
                "collaboration projects require one installed release",
            ));
        }
        let changed = existing
            .as_ref()
            .is_none_or(|p| p.configuration != request.configuration);
        let refresh = existing.as_ref().map_or(Ok(1), |p| {
            p.refresh
                .checked_add(1)
                .ok_or_else(|| invalid("collaboration refresh is exhausted"))
        })?;
        let generation = match &existing {
            Some(p) if changed => p
                .generation
                .checked_add(1)
                .ok_or_else(|| invalid("collaboration generation is exhausted"))?,
            Some(p) => p.generation,
            None => 1,
        };
        let cleanup_pending = !request.configuration.enabled;
        let mut reconciliation = existing
            .as_ref()
            .map_or_else(CollaborationReconciliation::default, |p| {
                p.reconciliation.clone()
            });
        if request.configuration.enabled {
            reconciliation.request();
            // A configuration-bound cursor cannot survive a generation change.
            if changed {
                reconciliation.cursor = None;
                reconciliation.pages_completed = 0;
            }
        }
        let record = CollaborationProject {
            configuration: request.configuration,
            generation,
            descriptor: request.descriptor,
            cleanup_pending,
            refresh,
            binding: existing.as_ref().and_then(|p| p.binding.clone()),
            setup: existing.and_then(|p| p.setup),
            reconciliation,
        };
        record.validate()?;
        metadata.projects.insert(request.project_id.clone(), record);
        if changed {
            for environment in metadata
                .environments
                .values_mut()
                .filter(|e| e.project_id == request.project_id)
            {
                environment.ready = false;
                environment.cleanup_pending = cleanup_pending;
            }
        }
        Ok(generation)
    }
    pub fn register_collaboration_environment(
        &mut self,
        environment: CollaborationEnvironment,
    ) -> Result<(), RadioError> {
        let route = self
            .environment(&environment.environment_id)
            .ok_or_else(|| invalid("collaboration environment is not registered"))?;
        if route.project_id != environment.project_id
            || route.environment_generation != environment.environment_generation
        {
            return Err(invalid("collaboration environment generation changed"));
        }
        let metadata = self
            .collaboration
            .as_mut()
            .filter(|m| m.supported())
            .ok_or_else(|| invalid("collaboration is not configured"))?;
        let project = metadata
            .projects
            .get(&environment.project_id)
            .ok_or_else(|| invalid("collaboration project is not configured"))?;
        if project.generation != environment.configuration_generation
            || project.descriptor.as_ref().is_none_or(|d| {
                d.release != environment.descriptor.release
                    || d.version != environment.descriptor.version
            })
            || (environment.ready
                && (!project.configuration.enabled || environment.cleanup_pending))
        {
            return Err(invalid("collaboration deployment is stale"));
        }
        environment
            .descriptor
            .validate()
            .map_err(|_| invalid("collaboration payload descriptor is invalid"))?;
        if !metadata
            .environments
            .contains_key(&environment.environment_id)
            && metadata.environments.len() >= 256
        {
            return Err(invalid("collaboration environment capacity is full"));
        }
        metadata
            .environments
            .insert(environment.environment_id.clone(), environment);
        Ok(())
    }
    pub fn set_collaboration_payload(&mut self, descriptor: Descriptor) -> Result<(), RadioError> {
        descriptor
            .validate()
            .map_err(|_| invalid("collaboration payload is invalid"))?;
        if self.collaboration.as_ref().is_some_and(|m| !m.supported()) {
            return Err(invalid(
                "retained unsupported collaboration data blocks optional activation",
            ));
        }
        let metadata = self
            .collaboration
            .get_or_insert_with(HubCollaborationState::default);
        for project in metadata.projects.values_mut() {
            if project
                .descriptor
                .as_ref()
                .is_none_or(|d| d.release != descriptor.release)
            {
                project.descriptor = Some(descriptor.clone());
                project.refresh = project
                    .refresh
                    .checked_add(1)
                    .ok_or_else(|| invalid("collaboration refresh is exhausted"))?;
            }
        }
        for environment in metadata.environments.values_mut() {
            if environment.descriptor.release != descriptor.release {
                environment.ready = false;
            }
        }
        Ok(())
    }
    #[cfg(unix)]
    pub(crate) fn replace_collaboration(
        &mut self,
        metadata: HubCollaborationState,
    ) -> Result<(), RadioError> {
        metadata.validate()?;
        self.collaboration = Some(metadata);
        Ok(())
    }
}
