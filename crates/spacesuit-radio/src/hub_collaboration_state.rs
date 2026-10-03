//! Optional records within the existing Hub state, never a separate store.
//! Implements SPEC-RADIO-004-AGENT-COLLABORATION / TC-CON-RADIO-004.
use crate::{HubState, RadioError, RadioErrorCode, RadioId};
use serde::{Deserialize, Serialize};
use spacesuit_collaboration_protocol::{self as wire, payload::Descriptor};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationRegistration {
    pub project_id: RadioId,
    pub configuration: wire::Configuration,
    pub descriptor: Option<Descriptor>,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationProject {
    pub configuration: wire::Configuration,
    pub generation: u64,
    pub descriptor: Option<Descriptor>,
    pub cleanup_pending: bool,
    pub refresh: u64,
}
impl CollaborationProject {
    fn revoke(&mut self) {
        if self.configuration.enabled {
            self.configuration.enabled = false;
            // A saturated counter stays disabled: explicit re-enable checks
            // addition and rejects exhaustion before granting new authority.
            self.generation = self.generation.saturating_add(1);
            self.refresh = self.refresh.saturating_add(1);
            self.cleanup_pending = true;
        }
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
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationMirror {
    pub project_id: RadioId,
    pub room: String,
    pub provider_registration_id: RadioId,
    pub conversation_id: RadioId,
    pub provider_thread_id: RadioId,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollaborationMirrorRepair {
    pub project_id: RadioId,
    pub room: String,
    pub generation: u64,
    pub expected_thread_id: Option<RadioId>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PendingMirrorRepair {
    pub request: CollaborationMirrorRepair,
    pub configuration_generation: u64,
}
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubCollaborationState {
    pub projects: BTreeMap<RadioId, CollaborationProject>,
    pub environments: BTreeMap<RadioId, CollaborationEnvironment>,
    pub mirrors: BTreeMap<String, CollaborationMirror>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mirror_repairs: BTreeMap<String, PendingMirrorRepair>,
    pub policy: wire::State,
    pub worker_release: Option<String>,
}
impl HubCollaborationState {
    pub(crate) fn validate(&self) -> Result<(), RadioError> {
        if self.projects.len() > wire::MAX_PROJECTS
            || self.environments.len() > 256
            || self.mirrors.len() > wire::MAX_PROJECTS * wire::MAX_ROOMS
            || self.mirror_repairs.len() > wire::MAX_PROJECTS * wire::MAX_ROOMS
            || self.mirror_repairs.iter().any(|(room, repair)| {
                room != &repair.request.room
                    || !wire::payload::is_digest(room)
                    || repair.request.generation == 0
                    || repair.configuration_generation == 0
                    || !self.projects.contains_key(&repair.request.project_id)
            })
            || self.projects.values().any(|p| {
                p.generation == 0
                    || p.refresh == 0
                    || p.configuration.validate().is_err()
                    || (p.configuration.enabled && p.descriptor.is_none())
                    || p.descriptor.as_ref().is_some_and(|d| d.validate().is_err())
            })
            || self.environments.iter().any(|(id, e)| {
                id != &e.environment_id
                    || e.environment_generation == 0
                    || e.configuration_generation == 0
                    || e.descriptor.validate().is_err()
                    || !self.projects.contains_key(&e.project_id)
            })
            || self.mirrors.iter().any(|(id, m)| {
                id != &m.room || !wire::identifier(id) || !self.projects.contains_key(&m.project_id)
            })
            || self.policy.validate_bounds().is_err()
        {
            return Err(invalid("collaboration metadata is invalid"));
        }
        Ok(())
    }
}
fn invalid(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::InvalidState, false, message)
}

fn retire_task_deliveries(
    policy: &mut wire::State,
    project_id: &RadioId,
    retired: impl Fn(&wire::Participant) -> bool,
) {
    policy.guards.retain(|guard| !retired(&guard.participant));
    if let Some(project) = policy.projects.get_mut(project_id.as_str()) {
        for recipient in project
            .messages
            .iter_mut()
            .flat_map(|message| &mut message.recipients)
        {
            if retired(&recipient.participant)
                && recipient.disposition == wire::Delivery::Attempting
            {
                // Deletion clears the task's hold, not its historical uncertainty.
                recipient.disposition = wire::Delivery::Unknown;
            }
        }
    }
}

impl HubState {
    /// The private admin caller is the local installation owner. Agent commands
    /// and provider text have no route to this authority-bearing operation.
    pub fn request_collaboration_mirror_repair(
        &mut self,
        request: CollaborationMirrorRepair,
        now: u64,
    ) -> Result<(), RadioError> {
        if !self.mode().enabled() || self.project(&request.project_id).is_none() {
            return Err(invalid("collaboration project is disabled"));
        }
        let metadata = self
            .collaboration
            .as_mut()
            .ok_or_else(|| invalid("collaboration is not configured"))?;
        let project = metadata
            .projects
            .get(&request.project_id)
            .filter(|p| p.configuration.enabled)
            .ok_or_else(|| invalid("collaboration project is disabled"))?;
        let room = metadata
            .policy
            .projects
            .get(request.project_id.as_str())
            .and_then(|p| p.rooms.iter().find(|r| r.id == request.room))
            .ok_or_else(|| invalid("collaboration room is unavailable"))?;
        if !wire::payload::is_digest(&request.room)
            || room.closed
            || room.expires_at <= now
            || room.generation != request.generation
            || room.mirror == wire::Publication::Attempting
            || metadata
                .mirrors
                .get(&request.room)
                .map(|m| &m.provider_thread_id)
                != request.expected_thread_id.as_ref()
            || metadata
                .mirrors
                .get(&request.room)
                .is_some_and(|m| m.project_id != request.project_id)
        {
            return Err(invalid("collaboration mirror repair is stale"));
        }
        let repair = PendingMirrorRepair {
            request,
            configuration_generation: project.generation,
        };
        if let Some(pending) = metadata.mirror_repairs.get(&repair.request.room) {
            return if pending == &repair {
                Ok(())
            } else {
                Err(invalid("another mirror repair is pending"))
            };
        }
        let revision = metadata
            .policy
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("collaboration revision is exhausted"))?;
        metadata
            .mirror_repairs
            .insert(repair.request.room.clone(), repair);
        metadata.policy.revision = revision;
        Ok(())
    }

    /// Called only after the existing lifecycle has verified a Deleted receipt
    /// and absence of the exact compute/storage. Registry absence alone is not
    /// retirement proof. A currently registered environment cannot be retired.
    pub(crate) fn retire_deleted_collaboration_environment(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
    ) -> Result<(), RadioError> {
        if self.environment(environment_id).is_some() {
            return Err(invalid("collaboration environment is still registered"));
        }
        let Some(metadata) = self.collaboration.as_mut() else {
            return Ok(());
        };
        let retired = |participant: &wire::Participant| {
            participant.project == project_id.as_str()
                && participant.environment == environment_id.as_str()
        };
        let before = metadata.clone();
        retire_task_deliveries(&mut metadata.policy, project_id, retired);
        if let Some(project) = metadata.policy.projects.get_mut(project_id.as_str()) {
            project.receipts.retain(|receipt| !retired(&receipt.source));
        }
        if metadata
            .environments
            .get(environment_id)
            .is_some_and(|environment| &environment.project_id == project_id)
        {
            metadata.environments.remove(environment_id);
        }
        if *metadata != before {
            metadata.policy.revision = metadata
                .policy
                .revision
                .checked_add(1)
                .ok_or_else(|| invalid("collaboration revision is exhausted"))?;
        }
        Ok(())
    }

    /// A confirmed task deletion retires only that task. Archiving, reconnecting
    /// or replacing its current agent preserves delivery history and holds.
    pub(crate) fn retire_deleted_collaboration_task(
        &mut self,
        project_id: &RadioId,
        thread_id: &RadioId,
    ) -> Result<(), RadioError> {
        if self.thread(thread_id).is_none_or(|task| {
            &task.project_id != project_id || task.lifecycle != crate::ThreadLifecycle::Deleted
        }) {
            return Err(invalid("collaboration task is not deleted"));
        }
        let Some(metadata) = self.collaboration.as_mut() else {
            return Ok(());
        };
        let mut next = metadata.policy.clone();
        retire_task_deliveries(&mut next, project_id, |participant| {
            participant.project == project_id.as_str() && participant.thread == thread_id.as_str()
        });
        if next != metadata.policy {
            next.revision = next
                .revision
                .checked_add(1)
                .ok_or_else(|| invalid("collaboration revision is exhausted"))?;
            metadata.policy = next;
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
        metadata
            .mirror_repairs
            .retain(|_, repair| &repair.request.project_id != project_id);
        for environment in metadata
            .environments
            .values_mut()
            .filter(|e| &e.project_id == project_id)
        {
            environment.ready = false;
            environment.cleanup_pending = true;
        }
    }

    /// Parent revocation is durable. Enabling Radio later cannot reactivate a
    /// previous collaboration generation without an explicit project refresh.
    pub(crate) fn revoke_collaboration(&mut self) {
        let Some(metadata) = self.collaboration.as_mut() else {
            return;
        };
        for project in metadata.projects.values_mut() {
            project.revoke();
        }
        metadata.mirror_repairs.clear();
        for environment in metadata.environments.values_mut() {
            environment.ready = false;
            environment.cleanup_pending = true;
        }
    }

    #[must_use]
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
        let existing = metadata.projects.get(&request.project_id);
        if !request.configuration.enabled && existing.is_none() {
            return Ok(0);
        }
        if existing.is_none() && metadata.projects.len() >= wire::MAX_PROJECTS {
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
        let changed = existing.is_none_or(|p| p.configuration != request.configuration);
        let refresh = existing.map_or(Ok(1), |p| {
            p.refresh
                .checked_add(1)
                .ok_or_else(|| invalid("collaboration refresh is exhausted"))
        })?;
        let generation = match existing {
            Some(p) if changed => p
                .generation
                .checked_add(1)
                .ok_or_else(|| invalid("collaboration generation is exhausted"))?,
            Some(p) => p.generation,
            None => 1,
        };
        let cleanup_pending = !request.configuration.enabled;
        metadata.projects.insert(
            request.project_id.clone(),
            CollaborationProject {
                configuration: request.configuration,
                generation,
                descriptor: request.descriptor,
                cleanup_pending,
                refresh,
            },
        );
        if changed {
            metadata
                .mirror_repairs
                .retain(|_, repair| repair.request.project_id != request.project_id);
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
