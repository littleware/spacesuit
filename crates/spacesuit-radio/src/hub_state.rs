use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use spacesuit_agent_session::decode_strict_json;
use spacesuit_core::{
    configuration::{Digest, canonical_json_bytes},
    host_control::Id as HostControlId,
    runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerEnvironmentCapability,
        RuntimeControllerOperation, RuntimeControllerOutcome, RuntimeControllerReceipt,
        RuntimeControllerRequest,
    },
};

use crate::{
    AcceptedDriverCompatibility, RadioError, RadioErrorCode, RadioFence, RadioId,
    RuntimeControllerClientErrorCode, ThreadLifecycle,
};

pub const HUB_STATE_VERSION: &str = "1.0.0";
pub const MAX_HUB_EVENT_DEDUP: usize = 4_096;
pub const MAX_HUB_OUTBOX_METADATA: usize = 1_024;
pub const MAX_HUB_LIFECYCLE_JOBS: usize = 256;
pub const MAX_HUB_LIFECYCLE_CYCLES: u8 = 3;
const MAX_PROJECTS: usize = 64;
const MAX_PROVIDERS: usize = 8;
const MAX_ENVIRONMENTS: usize = 256;
const MAX_THREADS: usize = 4_096;
const MAX_ATTACHMENTS: usize = 8_192;
const MAX_ACL_PRINCIPALS: usize = 32;
const MAX_STATE_BYTES: u64 = 4 * 1024 * 1024;
const STATE_FILE: &str = "hub-state.json";
const OWNER_LOCK_FILE: &str = "hub-owner.lock";

fn error(code: RadioErrorCode, message: &'static str) -> RadioError {
    RadioError::new(
        code,
        matches!(
            code,
            RadioErrorCode::Storage | RadioErrorCode::Lease | RadioErrorCode::QueueFull
        ),
        message,
    )
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectNotificationPolicy {
    Off,
    NeedsAttention,
    #[default]
    NeedsAttentionAndCompletion,
}

impl ProjectNotificationPolicy {
    #[cfg(any(unix, test))]
    pub(crate) const ALL: [Self; 3] = [
        Self::Off,
        Self::NeedsAttention,
        Self::NeedsAttentionAndCompletion,
    ];
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubRadioMode {
    enabled: bool,
    panic_locked: bool,
}

impl HubRadioMode {
    #[must_use]
    pub const fn enabled(self) -> bool {
        self.enabled
    }

    #[must_use]
    pub const fn panic_locked(self) -> bool {
        self.panic_locked
    }
}

/// Immutable installation identity and a Hub-only reference to its protected credentials.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubProviderRegistration {
    pub provider_registration_id: RadioId,
    pub provider_kind: RadioId,
    pub installation_id: RadioId,
    pub tenant_id: RadioId,
    pub application_id: RadioId,
    pub owner_user_id: RadioId,
    pub credential_ref: RadioId,
}

/// One locally registered project channel. Provider coordinates are opaque route data.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubProjectRoute {
    pub project_id: RadioId,
    /// Owner-authored presentation label only. Routing always uses `project_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub project_channel_registration_id: RadioId,
    pub provider_registration_id: RadioId,
    pub conversation_id: RadioId,
    pub default_environment_id: Option<RadioId>,
    pub notification_policy: ProjectNotificationPolicy,
    pub authorized_principals: BTreeSet<RadioId>,
}

/// Hub-only reference to a generation-bound private SSH forced-command session.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubEnvironmentSessionRoute {
    pub host: RadioId,
    pub port: u16,
    pub user: RadioId,
    pub credential_ref: RadioId,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubEnvironmentRoute {
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub route_generation: u64,
    pub environment_generation: u64,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility: AcceptedDriverCompatibility,
    pub session: HubEnvironmentSessionRoute,
}

/// Non-secret Hub projection of one project's locally registered lifecycle
/// profile. The Runtime Controller remains authoritative for the full profile.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubLifecycleProfile {
    pub project_id: RadioId,
    pub runtime_id: RadioId,
    pub profile_id: RadioId,
    pub profile_generation: u64,
    pub environment_id: RadioId,
    pub plan_fingerprint: Digest,
    pub resource_set_fingerprint: Digest,
    pub environment_credential_ref: RadioId,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubThreadRoute {
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub codex_thread_id: RadioId,
    pub driver_route_id: RadioId,
    pub environment_route_generation: u64,
    pub route_generation: u64,
    pub thread_generation: u64,
    pub radio_fence: RadioFence,
    pub lifecycle: ThreadLifecycle,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HubAttachmentTarget {
    Reserved { environment_route_generation: u64 },
    Attached { codex_thread_id: RadioId },
}

/// Normalized routing identities only; never a provider wire object or credential.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubProviderAttachment {
    pub provider_attachment_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub provider_registration_id: RadioId,
    pub conversation_id: RadioId,
    pub provider_thread_id: RadioId,
    pub principal_id: RadioId,
    pub target: HubAttachmentTarget,
}

/// Delivery bookkeeping only; encrypted presentation content stays in the bounded spool.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubOutboxMetadata {
    pub presentation_id: RadioId,
    pub provider_attachment_id: RadioId,
    pub environment_route_generation: u64,
    pub thread_route_generation: u64,
    pub delivery_attempts: u32,
    pub delivery_unknown: bool,
}

/// The only environment lifecycle operations accepted from a provider. Each
/// action targets one explicitly registered environment; no provider-supplied
/// runtime option crosses this boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HubLifecycleAction {
    Stop,
    Restart,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HubLifecycleResult {
    Controller {
        receipt: Box<RuntimeControllerReceipt>,
        recovery_complete: bool,
    },
    ClientFailure {
        failure: RuntimeControllerClientErrorCode,
    },
}

/// Exact proof that the last Controller cycle reached a definitive no-mutation
/// boundary and may be retried. Stop retains its route fence while other
/// running targets reopen. This proof is consumed by one durable transition.
#[derive(Clone, Copy, Debug)]
pub enum HubLifecycleRetryProof<'a> {
    ClientNotSent(RuntimeControllerClientErrorCode),
    ControllerFailed(&'a RuntimeControllerReceipt),
}

/// One bounded Hub-owned provider-to-Controller operation. It contains only
/// normalized route identities, fixed lifecycle intent, controller receipts,
/// and delivery bookkeeping; provider text and engine options are excluded.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubLifecycleJob {
    pub job_id: RadioId,
    pub project_id: RadioId,
    pub provider_thread_id: RadioId,
    pub content_digest: Digest,
    pub action: HubLifecycleAction,
    pub runtime_id: RadioId,
    pub environment_id: RadioId,
    pub profile_id: RadioId,
    pub profile_generation: u64,
    pub expected_environment_generation: u64,
    pub expected_app_server_process_generation: u64,
    pub controller_capability_running: bool,
    pub controller_capability_revision: Digest,
    pub controller_cycles: u8,
    pub controller_outcome_unknown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<HubLifecycleResult>,
    pub delivery_attempts: u32,
    pub delivery_unknown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_message_id: Option<RadioId>,
}

impl HubLifecycleJob {
    #[must_use]
    fn blocks_environment_registration(&self) -> bool {
        self.result.is_none()
            || self.recovery_pending()
            || (self.controller_outcome_unknown && !self.presentation_terminal())
    }

    #[must_use]
    pub fn recovery_pending(&self) -> bool {
        matches!(
            &self.result,
            Some(HubLifecycleResult::Controller {
                receipt,
                recovery_complete: false,
            }) if receipt.outcome == RuntimeControllerOutcome::Restarted
        )
    }

    #[must_use]
    pub fn presentation_pending(&self) -> bool {
        self.result.is_some()
            && !self.recovery_pending()
            && self.provider_message_id.is_none()
            && (self.delivery_attempts == 0 || self.delivery_unknown)
    }

    #[must_use]
    pub fn presentation_terminal(&self) -> bool {
        self.result.is_some() && !self.recovery_pending() && !self.presentation_pending()
    }

    pub fn mutation_request(&self) -> Result<RuntimeControllerRequest, RadioError> {
        let (operation, retain_state) = match self.action {
            HubLifecycleAction::Stop => (RuntimeControllerOperation::StopEnvironment, Some(true)),
            HubLifecycleAction::Restart => (RuntimeControllerOperation::RestartEnvironment, None),
        };
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation,
            runtime_id: host_id(&self.runtime_id)?,
            project_id: Some(host_id(&self.project_id)?),
            environment_id: host_id(&self.environment_id)?,
            profile_generation: Some(self.profile_generation),
            expected_environment_generation: Some(self.expected_environment_generation),
            idempotency_key: host_id(&self.derived_id("mutate")?)?,
            retain_state,
        };
        request.validate().map_err(|_| {
            error(
                RadioErrorCode::InvalidState,
                "lifecycle mutation is incomplete",
            )
        })?;
        Ok(request)
    }

    pub fn derived_id(&self, purpose: &'static str) -> Result<RadioId, RadioError> {
        let digest = Digest::of_json(&serde_json::json!({
            "kind": "spacesuit-hub-lifecycle-v1",
            "purpose": purpose,
            "jobId": &self.job_id,
        }))
        .map_err(|_| {
            error(
                RadioErrorCode::Integrity,
                "lifecycle identity is not canonical",
            )
        })?;
        RadioId::new(format!("hub-{purpose}:{}", &digest.as_str()[7..]))
    }
}

fn host_id(value: &RadioId) -> Result<HostControlId, RadioError> {
    HostControlId::new(value.as_str().to_owned()).map_err(|_| {
        error(
            RadioErrorCode::InvalidState,
            "lifecycle identity is incompatible",
        )
    })
}

fn lifecycle_capability_revision(job: &HubLifecycleJob) -> Result<Digest, RadioError> {
    let capability = RuntimeControllerEnvironmentCapability {
        runtime_id: host_id(&job.runtime_id)?,
        project_id: host_id(&job.project_id)?,
        environment_id: host_id(&job.environment_id)?,
        profile_id: host_id(&job.profile_id)?,
        profile_generation: job.profile_generation,
        environment_generation: job.expected_environment_generation,
        app_server_process_generation: job.expected_app_server_process_generation,
        running: job.controller_capability_running,
        restart_supported: false,
    };
    runtime_controller_capability_revision(&capability)
}

pub(crate) fn runtime_controller_capability_revision(
    capability: &RuntimeControllerEnvironmentCapability,
) -> Result<Digest, RadioError> {
    Digest::of_json(&serde_json::json!({
        "runtimeId": &capability.runtime_id,
        "projectId": &capability.project_id,
        "environmentId": &capability.environment_id,
        "profileId": &capability.profile_id,
        "profileGeneration": capability.profile_generation,
        "environmentGeneration": capability.environment_generation,
        "appServerProcessGeneration": capability.app_server_process_generation,
        "running": capability.running,
    }))
    .map_err(|_| {
        error(
            RadioErrorCode::Integrity,
            "lifecycle capability cannot be canonicalized",
        )
    })
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EventReceipt {
    provider_registration_id: RadioId,
    conversation_id: RadioId,
    event_id: RadioId,
    content_digest: Digest,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubState {
    version: String,
    mode: HubRadioMode,
    #[serde(default)]
    notification_control_revision: u64,
    providers: BTreeMap<RadioId, HubProviderRegistration>,
    projects: BTreeMap<RadioId, HubProjectRoute>,
    lifecycle_profiles: BTreeMap<RadioId, HubLifecycleProfile>,
    environments: BTreeMap<RadioId, HubEnvironmentRoute>,
    unavailable_environments: BTreeSet<RadioId>,
    cleanup_pending_environments: BTreeSet<RadioId>,
    threads: BTreeMap<RadioId, HubThreadRoute>,
    attachments: BTreeMap<RadioId, HubProviderAttachment>,
    event_dedup: VecDeque<EventReceipt>,
    outbox: BTreeMap<RadioId, HubOutboxMetadata>,
    lifecycle_jobs: VecDeque<HubLifecycleJob>,
}

impl Default for HubState {
    fn default() -> Self {
        Self::new()
    }
}

impl HubState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            version: HUB_STATE_VERSION.into(),
            mode: HubRadioMode::default(),
            notification_control_revision: 0,
            providers: BTreeMap::new(),
            projects: BTreeMap::new(),
            lifecycle_profiles: BTreeMap::new(),
            environments: BTreeMap::new(),
            unavailable_environments: BTreeSet::new(),
            cleanup_pending_environments: BTreeSet::new(),
            threads: BTreeMap::new(),
            attachments: BTreeMap::new(),
            event_dedup: VecDeque::new(),
            outbox: BTreeMap::new(),
            lifecycle_jobs: VecDeque::new(),
        }
    }

    pub fn local_enable(&mut self) {
        self.mode = HubRadioMode {
            enabled: true,
            panic_locked: false,
        };
    }

    pub fn local_disable(&mut self) {
        self.mode.enabled = false;
    }

    pub fn local_panic(&mut self) {
        self.mode = HubRadioMode {
            enabled: false,
            panic_locked: true,
        };
    }

    #[must_use]
    pub const fn mode(&self) -> HubRadioMode {
        self.mode
    }

    #[must_use]
    #[cfg(any(unix, test))]
    pub(crate) const fn notification_control_revision(&self) -> u64 {
        self.notification_control_revision
    }

    fn next_notification_control_revision(&self) -> Result<u64, RadioError> {
        self.notification_control_revision
            .checked_add(1)
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Conflict,
                    "notification control revision is exhausted",
                )
            })
    }

    pub fn register_provider(
        &mut self,
        registration: HubProviderRegistration,
    ) -> Result<(), RadioError> {
        if self
            .providers
            .contains_key(&registration.provider_registration_id)
            || self.providers.values().any(|old| {
                old.provider_kind == registration.provider_kind
                    && old.installation_id == registration.installation_id
                    && old.tenant_id == registration.tenant_id
                    && old.application_id == registration.application_id
                    || old.credential_ref == registration.credential_ref
            })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "provider registration conflicts",
            ));
        }
        if self.providers.len() == MAX_PROVIDERS {
            return Err(error(RadioErrorCode::QueueFull, "provider bound is full"));
        }
        self.providers
            .insert(registration.provider_registration_id.clone(), registration);
        Ok(())
    }

    pub fn register_project(&mut self, route: HubProjectRoute) -> Result<(), RadioError> {
        if !self.providers.contains_key(&route.provider_registration_id)
            || route.authorized_principals.is_empty()
            || route.authorized_principals.len() > MAX_ACL_PRINCIPALS
            || route.display_name.as_deref().is_none_or(|name| {
                !(1..=150).contains(&name.chars().count()) || name.chars().any(char::is_control)
            })
        {
            return Err(error(RadioErrorCode::Authority, "project ACL is invalid"));
        }
        if self.projects.contains_key(&route.project_id)
            || self.projects.values().any(|old| {
                old.project_channel_registration_id == route.project_channel_registration_id
                    || (old.provider_registration_id == route.provider_registration_id
                        && old.conversation_id == route.conversation_id)
            })
        {
            return Err(error(RadioErrorCode::Conflict, "project route conflicts"));
        }
        if self.projects.len() == MAX_PROJECTS {
            return Err(error(RadioErrorCode::QueueFull, "project bound is full"));
        }
        let revision = self.next_notification_control_revision()?;
        self.projects.insert(route.project_id.clone(), route);
        self.notification_control_revision = revision;
        Ok(())
    }

    pub fn detach_project(&mut self, project_id: &RadioId) -> Result<(), RadioError> {
        if !self.projects.contains_key(project_id) {
            return Err(error(RadioErrorCode::Binding, "project is not registered"));
        }
        if self
            .environments
            .values()
            .any(|route| &route.project_id == project_id)
            || self
                .threads
                .values()
                .any(|route| &route.project_id == project_id)
            || self
                .attachments
                .values()
                .any(|route| &route.project_id == project_id)
            || self.outbox.values().any(|item| {
                self.attachments
                    .get(&item.provider_attachment_id)
                    .is_some_and(|route| &route.project_id == project_id)
            })
            || self
                .lifecycle_jobs
                .iter()
                .any(|job| &job.project_id == project_id && !job.presentation_terminal())
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "project still owns routes or delivery state",
            ));
        }
        let revision = self.next_notification_control_revision()?;
        self.lifecycle_jobs
            .retain(|job| &job.project_id != project_id || !job.presentation_terminal());
        self.lifecycle_profiles
            .retain(|_, profile| &profile.project_id != project_id);
        self.projects.remove(project_id);
        self.notification_control_revision = revision;
        Ok(())
    }

    /// Register or replace one environment's non-secret lifecycle projection.
    /// Exact retries are idempotent. Every changed replacement is fenced by
    /// the exact current generation and advances by exactly one generation.
    pub fn register_lifecycle_profile(
        &mut self,
        expected_profile_generation: Option<u64>,
        profile: HubLifecycleProfile,
    ) -> Result<bool, RadioError> {
        if self
            .environments
            .get(&profile.environment_id)
            .is_none_or(|environment| {
                environment.project_id != profile.project_id
                    || environment.session.credential_ref != profile.environment_credential_ref
            })
            || profile.profile_generation == 0
        {
            return Err(error(
                RadioErrorCode::Binding,
                "lifecycle profile projection is invalid",
            ));
        }
        let key = profile.environment_id.clone();
        if let Some(current) = self.lifecycle_profiles.get(&key) {
            if current == &profile {
                return Ok(false);
            }
            if expected_profile_generation != Some(current.profile_generation)
                || current
                    .profile_generation
                    .checked_add(1)
                    .is_none_or(|next| next != profile.profile_generation)
                || profile.runtime_id != current.runtime_id
                || profile.profile_id != current.profile_id
                || profile.environment_id != current.environment_id
            {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle profile replacement is stale or changes immutable identity",
                ));
            }
        } else if expected_profile_generation.is_some() || profile.profile_generation != 1 {
            return Err(error(
                RadioErrorCode::Conflict,
                "initial lifecycle profile projection must start at generation one",
            ));
        } else if self.lifecycle_profiles.len() == MAX_ENVIRONMENTS {
            return Err(error(
                RadioErrorCode::QueueFull,
                "lifecycle profile bound is full",
            ));
        }
        if self
            .lifecycle_profiles
            .iter()
            .any(|(environment_id, current)| {
                environment_id != &key
                    && (current.environment_id == profile.environment_id
                        || current.environment_credential_ref == profile.environment_credential_ref)
            })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle profile identity conflicts",
            ));
        }
        self.lifecycle_profiles.insert(key, profile);
        Ok(true)
    }

    pub fn set_notification_policy(
        &mut self,
        project_id: &RadioId,
        policy: ProjectNotificationPolicy,
    ) -> Result<(), RadioError> {
        let project = self
            .projects
            .get(project_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "project is not registered"))?;
        if project.notification_policy == policy {
            return Ok(());
        }
        let revision = self.next_notification_control_revision()?;
        self.projects
            .get_mut(project_id)
            .expect("checked project remains registered")
            .notification_policy = policy;
        self.notification_control_revision = revision;
        Ok(())
    }

    pub fn set_default_environment(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
    ) -> Result<(), RadioError> {
        if self
            .environments
            .get(environment_id)
            .is_none_or(|route| &route.project_id != project_id)
        {
            return Err(error(
                RadioErrorCode::Binding,
                "default environment is invalid",
            ));
        }
        self.projects
            .get_mut(project_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "project is not registered"))?
            .default_environment_id = Some(environment_id.clone());
        Ok(())
    }

    pub fn project_for_channel(
        &self,
        provider_registration_id: &RadioId,
        conversation_id: &RadioId,
        principal_id: &RadioId,
    ) -> Result<&HubProjectRoute, RadioError> {
        let route = self
            .projects
            .values()
            .find(|route| {
                &route.provider_registration_id == provider_registration_id
                    && &route.conversation_id == conversation_id
            })
            .ok_or_else(|| error(RadioErrorCode::Binding, "project channel is not routed"))?;
        if !route.authorized_principals.contains(principal_id) {
            return Err(error(
                RadioErrorCode::Authority,
                "principal is not authorized",
            ));
        }
        Ok(route)
    }

    pub fn bind_environment(
        &mut self,
        expected: Option<u64>,
        route: HubEnvironmentRoute,
    ) -> Result<(), RadioError> {
        let mut next = self.clone();
        let exact_revalidation = next.environments.get(&route.environment_id) == Some(&route);
        if exact_revalidation {
            if expected != Some(route.route_generation)
                || next
                    .cleanup_pending_environments
                    .contains(&route.environment_id)
                || next.lifecycle_jobs.iter().any(|job| {
                    job.environment_id == route.environment_id
                        && job.blocks_environment_registration()
                })
            {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment route recovery is incomplete or stale",
                ));
            }
            next.unavailable_environments.remove(&route.environment_id);
        } else {
            next.bind_environment_in_place(expected, route, None)?;
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    fn bind_environment_in_place(
        &mut self,
        expected: Option<u64>,
        route: HubEnvironmentRoute,
        lifecycle_owner: Option<&RadioId>,
    ) -> Result<(), RadioError> {
        if !self.projects.contains_key(&route.project_id)
            || route.route_generation == 0
            || route.environment_generation == 0
            || route.app_server_process_generation == 0
            || route.session.port == 0
        {
            return Err(error(
                RadioErrorCode::Binding,
                "environment route is invalid",
            ));
        }
        let key = route.environment_id.clone();
        if self.environments.iter().any(|(id, old)| {
            id != &key
                && (old.app_server_instance_id == route.app_server_instance_id
                    || old.session.credential_ref == route.session.credential_ref)
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment route identity conflicts",
            ));
        }
        let prior_route_generation = if let Some(old) = self.environments.get(&key) {
            if old.project_id != route.project_id {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment identity cannot move between projects",
                ));
            }
            if self.lifecycle_jobs.iter().any(|job| {
                job.environment_id == key
                    && job.blocks_environment_registration()
                    && lifecycle_owner != Some(&job.job_id)
            }) {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment route recovery is incomplete",
                ));
            }
            if self.cleanup_pending_environments.contains(&key) {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment cleanup is incomplete",
                ));
            }
            if expected != Some(old.route_generation)
                || route.route_generation <= old.route_generation
                || route.environment_generation < old.environment_generation
                || (route.environment_generation == old.environment_generation
                    && route.app_server_process_generation < old.app_server_process_generation)
            {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment route is stale",
                ));
            }
            Some(old.route_generation)
        } else if expected.is_some() {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment route is missing",
            ));
        } else if self.environments.len() == MAX_ENVIRONMENTS {
            return Err(error(
                RadioErrorCode::QueueFull,
                "environment bound is full",
            ));
        } else {
            None
        };
        let next_route_generation = route.route_generation;
        self.environments.insert(key.clone(), route);
        if prior_route_generation.is_some() {
            self.cascade_environment_route(&key, next_route_generation)?;
        }
        // A forward local registration is direct proof that the environment
        // session is running again. Controller-owned rebases remain fenced
        // until their explicit recovery path completes.
        if lifecycle_owner.is_none() {
            self.unavailable_environments.remove(&key);
        }
        Ok(())
    }

    /// Rebase every Hub-owned dependent fence after an environment route
    /// moves forward. Provider coordinates and Codex thread identities do not
    /// change; only the routing generations needed to prevent stale delivery
    /// are advanced.
    fn cascade_environment_route(
        &mut self,
        environment_id: &RadioId,
        environment_route_generation: u64,
    ) -> Result<(), RadioError> {
        let next_thread_routes = self
            .threads
            .iter()
            .filter(|(_, route)| &route.environment_id == environment_id)
            .map(|(thread_id, route)| {
                route
                    .route_generation
                    .checked_add(1)
                    .map(|generation| (thread_id.clone(), generation))
                    .ok_or_else(|| {
                        error(
                            RadioErrorCode::Conflict,
                            "thread route generation overflowed",
                        )
                    })
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;

        for (thread_id, route_generation) in &next_thread_routes {
            let route = self
                .threads
                .get_mut(thread_id)
                .expect("selected environment thread remains present");
            route.environment_route_generation = environment_route_generation;
            route.route_generation = *route_generation;
        }
        for attachment in self
            .attachments
            .values_mut()
            .filter(|attachment| &attachment.environment_id == environment_id)
        {
            if let HubAttachmentTarget::Reserved {
                environment_route_generation: reserved_generation,
            } = &mut attachment.target
            {
                *reserved_generation = environment_route_generation;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bind_thread(
        &mut self,
        project_id: RadioId,
        environment_id: RadioId,
        codex_thread_id: RadioId,
        driver_route_id: RadioId,
        expected: Option<u64>,
        route_generation: u64,
        thread_generation: u64,
        radio_fence: RadioFence,
    ) -> Result<(), RadioError> {
        let environment = self
            .environments
            .get(&environment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "thread environment is missing"))?;
        if environment.project_id != project_id || route_generation == 0 || thread_generation == 0 {
            return Err(error(RadioErrorCode::Binding, "thread route is invalid"));
        }
        if self
            .threads
            .iter()
            .any(|(id, route)| id != &codex_thread_id && route.driver_route_id == driver_route_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "driver route belongs to another thread",
            ));
        }
        if let Some(old) = self.threads.get(&codex_thread_id) {
            if old.project_id != project_id || old.environment_id != environment_id {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "thread identity cannot move between environments",
                ));
            }
            if expected != Some(old.route_generation)
                || route_generation <= old.route_generation
                || thread_generation < old.thread_generation
                || radio_fence < old.radio_fence
            {
                return Err(error(RadioErrorCode::Conflict, "thread route is stale"));
            }
        } else if expected.is_some() {
            return Err(error(RadioErrorCode::Conflict, "thread route is missing"));
        } else if self.threads.len() == MAX_THREADS {
            return Err(error(RadioErrorCode::QueueFull, "thread bound is full"));
        }
        self.threads.insert(
            codex_thread_id.clone(),
            HubThreadRoute {
                project_id,
                environment_id,
                codex_thread_id,
                driver_route_id,
                environment_route_generation: environment.route_generation,
                route_generation,
                thread_generation,
                radio_fence,
                lifecycle: ThreadLifecycle::Active,
            },
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tombstone_thread(
        &mut self,
        codex_thread_id: &RadioId,
        driver_route_id: &RadioId,
        environment_route_generation: u64,
        thread_generation: u64,
        radio_fence: RadioFence,
        lifecycle: ThreadLifecycle,
    ) -> Result<bool, RadioError> {
        if !lifecycle.is_terminal() || thread_generation == 0 {
            return Err(error(
                RadioErrorCode::InvalidState,
                "thread tombstone is invalid",
            ));
        }
        let route = self
            .threads
            .get_mut(codex_thread_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "thread tombstone route is missing"))?;
        if &route.driver_route_id != driver_route_id {
            return Err(error(
                RadioErrorCode::Conflict,
                "thread tombstone belongs to another driver route",
            ));
        }
        if environment_route_generation < route.environment_route_generation
            || thread_generation < route.thread_generation
            || radio_fence < route.radio_fence
        {
            return Ok(false);
        }
        if environment_route_generation != route.environment_route_generation
            || radio_fence != route.radio_fence
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "thread tombstone generation is ahead of its route",
            ));
        }
        if route.lifecycle == ThreadLifecycle::Deleted
            || (thread_generation == route.thread_generation && lifecycle <= route.lifecycle)
        {
            return Ok(false);
        }
        route.route_generation = route.route_generation.checked_add(1).ok_or_else(|| {
            error(
                RadioErrorCode::Conflict,
                "thread route generation overflowed",
            )
        })?;
        route.thread_generation = thread_generation;
        route.lifecycle = lifecycle.max(route.lifecycle);
        Ok(true)
    }

    pub fn reserve_provider_attachment(
        &mut self,
        attachment: HubProviderAttachment,
    ) -> Result<(), RadioError> {
        if self
            .attachments
            .contains_key(&attachment.provider_attachment_id)
            || self.attachments.values().any(|old| {
                old.provider_registration_id == attachment.provider_registration_id
                    && old.conversation_id == attachment.conversation_id
                    && old.provider_thread_id == attachment.provider_thread_id
            })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "attachment route conflicts",
            ));
        }
        if self.attachments.len() == MAX_ATTACHMENTS {
            return Err(error(RadioErrorCode::QueueFull, "attachment bound is full"));
        }
        let HubAttachmentTarget::Reserved {
            environment_route_generation,
        } = attachment.target
        else {
            return Err(error(
                RadioErrorCode::Binding,
                "new attachment is not a reservation",
            ));
        };
        let project = self.projects.get(&attachment.project_id);
        let environment = self.environments.get(&attachment.environment_id);
        if project.is_none_or(|route| {
            route.provider_registration_id != attachment.provider_registration_id
                || route.conversation_id != attachment.conversation_id
                || !route
                    .authorized_principals
                    .contains(&attachment.principal_id)
        }) || environment.is_none_or(|route| {
            route.project_id != attachment.project_id
                || route.route_generation != environment_route_generation
        }) {
            return Err(error(
                RadioErrorCode::Authority,
                "attachment reservation is unauthorized",
            ));
        }
        self.attachments
            .insert(attachment.provider_attachment_id.clone(), attachment);
        Ok(())
    }

    pub fn finalize_provider_attachment(
        &mut self,
        attachment_id: &RadioId,
        codex_thread_id: &RadioId,
        expected_thread_route: u64,
    ) -> Result<(), RadioError> {
        let attachment = self
            .attachments
            .get_mut(attachment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "attachment reservation is missing"))?;
        let HubAttachmentTarget::Reserved {
            environment_route_generation,
        } = attachment.target
        else {
            return Err(error(
                RadioErrorCode::Conflict,
                "attachment was already finalized",
            ));
        };
        let thread = self.threads.get(codex_thread_id);
        if thread.is_none_or(|route| {
            route.project_id != attachment.project_id
                || route.environment_id != attachment.environment_id
                || route.environment_route_generation != environment_route_generation
                || route.route_generation != expected_thread_route
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "attachment finalization is stale",
            ));
        }
        attachment.target = HubAttachmentTarget::Attached {
            codex_thread_id: codex_thread_id.clone(),
        };
        Ok(())
    }

    /// Atomically attach one new provider root to an existing active Codex
    /// thread in the same current environment route. The caller must have
    /// discovered the thread through that exact authenticated environment.
    pub fn attach_existing_provider_root(
        &mut self,
        attachment: HubProviderAttachment,
        codex_thread_id: RadioId,
        observed_thread_generation: u64,
    ) -> Result<HubThreadRoute, RadioError> {
        if observed_thread_generation == 0 {
            return Err(error(
                RadioErrorCode::Conflict,
                "observed thread generation is invalid",
            ));
        }
        let already_reserved = if let Some(existing) =
            self.attachments.get(&attachment.provider_attachment_id)
        {
            let same_identity = existing.project_id == attachment.project_id
                && existing.environment_id == attachment.environment_id
                && existing.provider_registration_id == attachment.provider_registration_id
                && existing.conversation_id == attachment.conversation_id
                && existing.provider_thread_id == attachment.provider_thread_id
                && existing.principal_id == attachment.principal_id;
            if !same_identity {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "provider attachment identity was reused",
                ));
            }
            match (&existing.target, &attachment.target) {
                (
                    HubAttachmentTarget::Attached {
                        codex_thread_id: existing_thread_id,
                    },
                    _,
                ) if existing_thread_id == &codex_thread_id => {
                    return self
                        .threads
                        .get(&codex_thread_id)
                        .filter(|route| {
                            route.driver_route_id == attachment.provider_attachment_id
                                && route.lifecycle == ThreadLifecycle::Active
                        })
                        .cloned()
                        .ok_or_else(|| {
                            error(
                                RadioErrorCode::Conflict,
                                "existing provider attachment has no active thread route",
                            )
                        });
                }
                (HubAttachmentTarget::Reserved { .. }, target) if &existing.target == target => {
                    true
                }
                _ => {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "provider attachment identity was reused",
                    ));
                }
            }
        } else {
            false
        };
        if self.attachments.values().any(|existing| {
            matches!(
                &existing.target,
                HubAttachmentTarget::Attached {
                    codex_thread_id: existing_thread_id,
                } if existing_thread_id == &codex_thread_id
            )
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "Codex thread is already attached to a provider root",
            ));
        }
        let (expected_route, next_route_generation, next_radio_fence) =
            match self.threads.get(&codex_thread_id) {
                Some(route) => {
                    if route.project_id != attachment.project_id
                        || route.environment_id != attachment.environment_id
                    {
                        return Err(error(
                            RadioErrorCode::Authority,
                            "Codex thread belongs to another project or environment",
                        ));
                    }
                    if route.lifecycle != ThreadLifecycle::Active {
                        return Err(error(
                            RadioErrorCode::InvalidState,
                            "Codex thread is not active",
                        ));
                    }
                    if self
                        .environments
                        .get(&route.environment_id)
                        .is_none_or(|environment| {
                            route.environment_route_generation != environment.route_generation
                        })
                        || observed_thread_generation < route.thread_generation
                    {
                        return Err(error(
                            RadioErrorCode::Conflict,
                            "Codex thread attachment observation is stale",
                        ));
                    }
                    (
                        Some(route.route_generation),
                        route.route_generation.checked_add(1).ok_or_else(|| {
                            error(
                                RadioErrorCode::Conflict,
                                "thread route generation overflowed",
                            )
                        })?,
                        route.radio_fence.successor()?,
                    )
                }
                None => (None, 1, RadioFence::new(1)?),
            };
        let driver_route_id = attachment.provider_attachment_id.clone();
        let project_id = attachment.project_id.clone();
        let environment_id = attachment.environment_id.clone();
        let mut next = self.clone();
        if !already_reserved {
            next.reserve_provider_attachment(attachment)?;
        }
        next.bind_thread(
            project_id,
            environment_id,
            codex_thread_id.clone(),
            driver_route_id.clone(),
            expected_route,
            next_route_generation,
            observed_thread_generation,
            next_radio_fence,
        )?;
        next.finalize_provider_attachment(
            &driver_route_id,
            &codex_thread_id,
            next_route_generation,
        )?;
        let route = next
            .threads
            .get(&codex_thread_id)
            .expect("newly attached thread route is present")
            .clone();
        *self = next;
        Ok(route)
    }

    #[must_use]
    pub fn provider(&self, id: &RadioId) -> Option<&HubProviderRegistration> {
        self.providers.get(id)
    }

    #[must_use]
    pub fn project(&self, id: &RadioId) -> Option<&HubProjectRoute> {
        self.projects.get(id)
    }

    #[must_use]
    pub fn environment(&self, id: &RadioId) -> Option<&HubEnvironmentRoute> {
        self.environments.get(id)
    }

    #[must_use]
    pub fn environment_ready(&self, id: &RadioId) -> bool {
        self.environments.contains_key(id) && !self.unavailable_environments.contains(id)
    }

    pub fn set_environment_ready(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
        ready: bool,
    ) -> Result<bool, RadioError> {
        self.environments
            .get(environment_id)
            .filter(|environment| &environment.project_id == project_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "environment route is missing"))?;
        if ready && self.cleanup_pending_environments.contains(environment_id) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment cleanup is incomplete",
            ));
        }
        Ok(if ready {
            self.unavailable_environments.remove(environment_id)
        } else {
            self.unavailable_environments.insert(environment_id.clone())
        })
    }

    /// Fence one exact environment route after its local runtime stops. Exact
    /// retries are idempotent; a moved route cannot be fenced by stale work.
    /// An admitted lifecycle operation must finish first.
    pub fn mark_environment_unavailable(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
        expected_route_generation: u64,
    ) -> Result<bool, RadioError> {
        let route = self
            .environments
            .get(environment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "environment route is missing"))?;
        if expected_route_generation == 0
            || &route.project_id != project_id
            || route.route_generation != expected_route_generation
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment route is stale",
            ));
        }
        if self.lifecycle_jobs.iter().any(|job| {
            &job.environment_id == environment_id
                && (job.result.is_none() || job.recovery_pending())
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment lifecycle work is still active",
            ));
        }
        if self.unavailable_environments.contains(environment_id) {
            return Ok(false);
        }

        let mut next = self.clone();
        next.unavailable_environments.insert(environment_id.clone());
        next.validate()?;
        *self = next;
        Ok(true)
    }

    #[must_use]
    pub fn environment_cleanup_pending(&self, environment_id: &RadioId) -> bool {
        self.cleanup_pending_environments.contains(environment_id)
    }

    /// Durably fence one exact unavailable route before its Hub-owned physical
    /// artifacts are removed. The retained route and attachment records make
    /// every crash-boundary retry exact and idempotent.
    pub fn begin_environment_cleanup(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
        expected_route_generation: u64,
        expected_credential_ref: &RadioId,
    ) -> Result<bool, RadioError> {
        let route = self
            .environments
            .get(environment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "environment route is missing"))?;
        if expected_route_generation == 0
            || &route.project_id != project_id
            || route.route_generation != expected_route_generation
            || &route.session.credential_ref != expected_credential_ref
            || !self.unavailable_environments.contains(environment_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment cleanup fence is stale",
            ));
        }
        if self.lifecycle_jobs.iter().any(|job| {
            &job.environment_id == environment_id
                && (job.result.is_none() || job.recovery_pending())
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment lifecycle work is still active",
            ));
        }
        if self.cleanup_pending_environments.contains(environment_id) {
            return Ok(false);
        }

        let mut next = self.clone();
        next.cleanup_pending_environments
            .insert(environment_id.clone());
        next.validate()?;
        *self = next;
        Ok(true)
    }

    /// Remove one exact environment route and every Hub record owned only by
    /// that environment. Provider and project registrations, notification
    /// policy, and project-channel event deduplication remain installed.
    ///
    /// A missing route is an absence-fenced cleanup of any retained lifecycle
    /// metadata and returns `None`. A present route requires its exact
    /// generation and returns the Hub-owned SSH credential reference.
    pub fn unregister_environment(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
        expected_route_generation: Option<u64>,
        expected_credential_ref: &RadioId,
    ) -> Result<Option<RadioId>, RadioError> {
        if expected_route_generation == Some(0) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment route is stale",
            ));
        }
        let credential_ref = match self.environments.get(environment_id) {
            Some(route) => {
                if &route.project_id != project_id
                    || expected_route_generation != Some(route.route_generation)
                    || &route.session.credential_ref != expected_credential_ref
                    || !self.cleanup_pending_environments.contains(environment_id)
                {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "environment route is stale",
                    ));
                }
                Some(route.session.credential_ref.clone())
            }
            None => {
                let retained_profile = self.lifecycle_profiles.get(environment_id);
                if retained_profile.is_some_and(|profile| {
                    &profile.project_id != project_id
                        || &profile.environment_credential_ref != expected_credential_ref
                }) {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "environment lifecycle profile is stale or belongs to another project",
                    ));
                }
                None
            }
        };
        if self.environments.iter().any(|(id, route)| {
            id != environment_id && &route.session.credential_ref == expected_credential_ref
        }) || self.lifecycle_profiles.iter().any(|(id, profile)| {
            id != environment_id && &profile.environment_credential_ref == expected_credential_ref
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment credential is still owned by another environment",
            ));
        }
        let attachment_ids = self
            .attachments
            .values()
            .filter(|attachment| &attachment.environment_id == environment_id)
            .map(|attachment| attachment.provider_attachment_id.clone())
            .collect::<BTreeSet<_>>();
        let mut next = self.clone();
        if let Some(project) = next.projects.get_mut(project_id)
            && project.default_environment_id.as_ref() == Some(environment_id)
        {
            project.default_environment_id = None;
        }
        next.lifecycle_profiles.remove(environment_id);
        next.unavailable_environments.remove(environment_id);
        next.cleanup_pending_environments.remove(environment_id);
        next.outbox
            .retain(|_, item| !attachment_ids.contains(&item.provider_attachment_id));
        next.attachments
            .retain(|_, attachment| &attachment.environment_id != environment_id);
        next.threads
            .retain(|_, thread| &thread.environment_id != environment_id);
        next.lifecycle_jobs
            .retain(|job| &job.environment_id != environment_id);
        next.environments.remove(environment_id);
        next.validate()?;
        *self = next;
        Ok(credential_ref)
    }

    #[must_use]
    pub fn lifecycle_profile(
        &self,
        project_id: &RadioId,
        environment_id: &RadioId,
    ) -> Option<&HubLifecycleProfile> {
        self.lifecycle_profiles
            .get(environment_id)
            .filter(|profile| &profile.project_id == project_id)
    }

    #[must_use]
    pub fn default_lifecycle_profile(&self, project_id: &RadioId) -> Option<&HubLifecycleProfile> {
        let environment_id = self.project(project_id)?.default_environment_id.as_ref()?;
        self.lifecycle_profile(project_id, environment_id)
    }

    #[must_use]
    pub fn active_lifecycle_profile(
        &self,
        project_id: &RadioId,
        environment_id: &RadioId,
    ) -> Option<&HubLifecycleProfile> {
        let profile = self.lifecycle_profile(project_id, environment_id)?;
        self.environments
            .get(environment_id)
            .filter(|environment| {
                environment.project_id == *project_id
                    && environment.session.credential_ref == profile.environment_credential_ref
                    && environment.plan_fingerprint == profile.plan_fingerprint
            })
            .map(|_| profile)
    }

    #[must_use]
    pub fn thread(&self, id: &RadioId) -> Option<&HubThreadRoute> {
        self.threads.get(id)
    }

    #[must_use]
    pub fn provider_attachment(&self, id: &RadioId) -> Option<&HubProviderAttachment> {
        self.attachments.get(id)
    }

    #[must_use]
    pub fn provider_attachment_for_thread(
        &self,
        provider_registration_id: &RadioId,
        conversation_id: &RadioId,
        provider_thread_id: &RadioId,
    ) -> Option<&HubProviderAttachment> {
        self.attachments.values().find(|attachment| {
            &attachment.provider_registration_id == provider_registration_id
                && &attachment.conversation_id == conversation_id
                && &attachment.provider_thread_id == provider_thread_id
        })
    }

    pub fn project_routes(&self) -> impl Iterator<Item = &HubProjectRoute> {
        self.projects.values()
    }

    pub fn provider_registrations(&self) -> impl Iterator<Item = &HubProviderRegistration> {
        self.providers.values()
    }

    pub fn environment_routes(&self) -> impl Iterator<Item = &HubEnvironmentRoute> {
        self.environments.values()
    }

    pub fn lifecycle_profiles(&self) -> impl Iterator<Item = &HubLifecycleProfile> {
        self.lifecycle_profiles.values()
    }

    pub fn thread_routes(&self) -> impl Iterator<Item = &HubThreadRoute> {
        self.threads.values()
    }

    pub fn provider_attachments(&self) -> impl Iterator<Item = &HubProviderAttachment> {
        self.attachments.values()
    }

    pub fn pending_outbound(&self) -> impl Iterator<Item = &HubOutboxMetadata> {
        self.outbox.values()
    }

    pub fn lifecycle_jobs(&self) -> impl Iterator<Item = &HubLifecycleJob> {
        self.lifecycle_jobs.iter()
    }

    #[must_use]
    pub fn lifecycle_job(&self, job_id: &RadioId) -> Option<&HubLifecycleJob> {
        self.lifecycle_jobs.iter().find(|job| &job.job_id == job_id)
    }

    #[must_use]
    pub fn provider_count(&self) -> usize {
        self.providers.len()
    }

    #[must_use]
    pub fn project_count(&self) -> usize {
        self.projects.len()
    }

    #[must_use]
    pub fn environment_count(&self) -> usize {
        self.environments.len()
    }

    #[must_use]
    pub fn thread_count(&self) -> usize {
        self.threads.len()
    }

    #[must_use]
    pub fn attachment_count(&self) -> usize {
        self.attachments.len()
    }

    #[must_use]
    pub fn outbox_count(&self) -> usize {
        self.outbox.len()
    }

    pub fn remember_event(
        &mut self,
        provider_registration_id: &RadioId,
        conversation_id: &RadioId,
        event_id: RadioId,
        content_digest: Digest,
    ) -> Result<bool, RadioError> {
        if !self.projects.values().any(|route| {
            &route.provider_registration_id == provider_registration_id
                && &route.conversation_id == conversation_id
        }) {
            return Err(error(
                RadioErrorCode::Binding,
                "event channel is not routed",
            ));
        }
        if let Some(old) = self.event_dedup.iter().find(|old| {
            &old.provider_registration_id == provider_registration_id
                && &old.conversation_id == conversation_id
                && old.event_id == event_id
        }) {
            return if old.content_digest == content_digest {
                Ok(false)
            } else {
                Err(error(RadioErrorCode::Conflict, "event identity was reused"))
            };
        }
        if self.event_dedup.len() == MAX_HUB_EVENT_DEDUP {
            self.event_dedup.pop_front();
        }
        self.event_dedup.push_back(EventReceipt {
            provider_registration_id: provider_registration_id.clone(),
            conversation_id: conversation_id.clone(),
            event_id,
            content_digest,
        });
        Ok(true)
    }

    /// Durably accept one exact Hub-owned lifecycle operation. Exact provider
    /// redelivery is idempotent; identity reuse with changed content is not.
    pub fn accept_lifecycle_job(&mut self, job: HubLifecycleJob) -> Result<bool, RadioError> {
        if let Some(old) = self
            .lifecycle_jobs
            .iter()
            .find(|old| old.job_id == job.job_id)
        {
            return if same_lifecycle_ingress(old, &job) {
                Ok(false)
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle event identity was reused",
                ))
            };
        }
        if self
            .lifecycle_jobs
            .iter()
            .rev()
            .any(|old| old.environment_id == job.environment_id && !old.presentation_terminal())
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment lifecycle operation is already in progress",
            ));
        }
        self.validate_new_lifecycle_job(&job)?;
        if self.lifecycle_jobs.len() == MAX_HUB_LIFECYCLE_JOBS {
            let delivered = self
                .lifecycle_jobs
                .iter()
                .position(HubLifecycleJob::presentation_terminal)
                .ok_or_else(|| {
                    error(
                        RadioErrorCode::QueueFull,
                        "lifecycle operation bound is full",
                    )
                })?;
            self.lifecycle_jobs.remove(delivered);
        }
        self.lifecycle_jobs.push_back(job);
        Ok(true)
    }

    pub fn record_lifecycle_controller_cycle(
        &mut self,
        job_id: &RadioId,
    ) -> Result<u8, RadioError> {
        let (environment_id, cycles) = {
            let job = self.lifecycle_job_mut(job_id)?;
            if job.result.is_some() {
                return Ok(job.controller_cycles);
            }
            if job.controller_cycles == MAX_HUB_LIFECYCLE_CYCLES {
                return Err(error(
                    RadioErrorCode::InvalidState,
                    "lifecycle controller cycle is not allowed",
                ));
            }
            job.controller_cycles += 1;
            job.controller_outcome_unknown = true;
            (job.environment_id.clone(), job.controller_cycles)
        };
        if self.environments.contains_key(&environment_id) {
            self.unavailable_environments.insert(environment_id);
        }
        Ok(cycles)
    }

    /// Close new work for one exact lifecycle target before waiting for its
    /// already-admitted driver work to finish. This is a durable pre-dispatch
    /// fence: no Controller cycle has started and an exact retry is idempotent.
    pub fn fence_lifecycle_environment(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if job.result.is_some()
            || job.controller_outcome_unknown
            || job.controller_cycles >= MAX_HUB_LIFECYCLE_CYCLES
            || !latest_lifecycle_job_is(self, &job)
            || self
                .environments
                .get(&job.environment_id)
                .is_none_or(|route| {
                    route.project_id != job.project_id
                        || route.environment_generation != job.expected_environment_generation
                        || route.app_server_process_generation
                            != job.expected_app_server_process_generation
                })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle environment fence is stale",
            ));
        }
        if self.unavailable_environments.contains(&job.environment_id) {
            return Ok(());
        }

        let mut next = self.clone();
        next.unavailable_environments
            .insert(job.environment_id.clone());
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Retry an unchanged lifecycle only after exact proof that the preceding
    /// Controller cycle made no mutation. Stop retains its route fence; its
    /// exhausted final cycle becomes a terminal failure. The cycle count and
    /// idempotency identity remain durable and unknown outcomes cannot reopen.
    pub fn reopen_lifecycle_for_retry(
        &mut self,
        job_id: &RadioId,
        proof: HubLifecycleRetryProof<'_>,
    ) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if (job.result.is_some()
            && !(job.action == HubLifecycleAction::Stop
                && job.controller_cycles == MAX_HUB_LIFECYCLE_CYCLES))
            || job.controller_cycles == 0
            || !latest_lifecycle_job_is(self, &job)
            || self
                .environments
                .get(&job.environment_id)
                .is_none_or(|route| {
                    route.project_id != job.project_id
                        || route.environment_generation != job.expected_environment_generation
                        || route.app_server_process_generation
                            != job.expected_app_server_process_generation
                })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle retry proof is stale",
            ));
        }
        match proof {
            HubLifecycleRetryProof::ClientNotSent(
                RuntimeControllerClientErrorCode::Unavailable,
            ) => {}
            HubLifecycleRetryProof::ControllerFailed(receipt)
                if receipt.outcome == RuntimeControllerOutcome::Failed
                    && receipt.retryable == Some(true)
                    && job
                        .mutation_request()
                        .is_ok_and(|request| receipt.validate_for_request(&request).is_ok()) => {}
            HubLifecycleRetryProof::ClientNotSent(_)
            | HubLifecycleRetryProof::ControllerFailed(_) => {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle retry proof is not definitive",
                ));
            }
        }
        if job.action == HubLifecycleAction::Stop
            && job.controller_cycles == MAX_HUB_LIFECYCLE_CYCLES
        {
            return match proof {
                HubLifecycleRetryProof::ClientNotSent(failure) => self
                    .complete_lifecycle_controller(
                        job_id,
                        HubLifecycleResult::ClientFailure { failure },
                    ),
                HubLifecycleRetryProof::ControllerFailed(receipt) => {
                    self.apply_lifecycle_receipt(job_id, receipt.clone())
                }
            };
        }
        if !job.controller_outcome_unknown {
            return if self.environment_ready(&job.environment_id)
                != (job.action != HubLifecycleAction::Stop && job.controller_capability_running)
            {
                Err(error(
                    RadioErrorCode::Integrity,
                    "reopened lifecycle route changed availability",
                ))
            } else {
                Ok(())
            };
        }
        if !self.unavailable_environments.contains(&job.environment_id) {
            return Err(error(
                RadioErrorCode::Integrity,
                "unknown lifecycle outcome is not fenced",
            ));
        }

        let mut next = self.clone();
        next.lifecycle_job_mut(job_id)?.controller_outcome_unknown = false;
        if job.action != HubLifecycleAction::Stop && job.controller_capability_running {
            next.unavailable_environments.remove(&job.environment_id);
        } else {
            next.unavailable_environments
                .insert(job.environment_id.clone());
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Atomically apply one exact Runtime Controller receipt. Successful
    /// restart receipts move the environment route and every dependent
    /// Hub fence forward together, but deliberately leave the environment
    /// unavailable until the caller proves service recovery.
    pub fn apply_lifecycle_receipt(
        &mut self,
        job_id: &RadioId,
        receipt: RuntimeControllerReceipt,
    ) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if let Some(old) = &job.result {
            return match old {
                HubLifecycleResult::Controller {
                    receipt: old_receipt,
                    ..
                } if old_receipt.as_ref() == &receipt => Ok(()),
                _ => Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller result changed",
                )),
            };
        }
        if !latest_lifecycle_job_is(self, &job) {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle controller result is stale",
            ));
        }
        let route = self
            .environments
            .get(&job.environment_id)
            .filter(|route| route.project_id == job.project_id)
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Binding,
                    "lifecycle environment route is missing",
                )
            })?;
        if job.controller_cycles == 0
            || !job.controller_outcome_unknown
            || !self.unavailable_environments.contains(&job.environment_id)
            || route.environment_generation != job.expected_environment_generation
            || route.app_server_process_generation != job.expected_app_server_process_generation
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle controller cycle is not durably fenced",
            ));
        }
        let request = job.mutation_request()?;
        receipt.validate_for_request(&request).map_err(|_| {
            error(
                RadioErrorCode::Conflict,
                "lifecycle controller receipt is crossed",
            )
        })?;
        let result = HubLifecycleResult::Controller {
            receipt: Box::new(receipt.clone()),
            recovery_complete: false,
        };
        if !lifecycle_result_matches(&job, &result) {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle controller result is crossed",
            ));
        }

        let mut next = self.clone();
        match receipt.outcome {
            RuntimeControllerOutcome::Restarted => {
                let mut route = next
                    .environments
                    .get(&job.environment_id)
                    .filter(|route| route.project_id == job.project_id)
                    .cloned()
                    .ok_or_else(|| {
                        error(
                            RadioErrorCode::Binding,
                            "lifecycle environment route is missing",
                        )
                    })?;
                if receipt.environment_generation
                    != job.expected_environment_generation.checked_add(1)
                    || receipt.app_server_process_generation
                        != job.expected_app_server_process_generation.checked_add(1)
                {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "lifecycle controller receipt is stale",
                    ));
                }
                let expected_route_generation = route.route_generation;
                route.route_generation =
                    route.route_generation.checked_add(1).ok_or_else(|| {
                        error(
                            RadioErrorCode::Conflict,
                            "environment route generation overflowed",
                        )
                    })?;
                route.environment_generation = receipt
                    .environment_generation
                    .expect("validated running receipt has an environment generation");
                route.app_server_process_generation = receipt
                    .app_server_process_generation
                    .expect("validated running receipt has an app-server generation");
                next.bind_environment_in_place(
                    Some(expected_route_generation),
                    route,
                    Some(job_id),
                )?;
            }
            RuntimeControllerOutcome::StoppedRetained => {
                if receipt.environment_generation != Some(job.expected_environment_generation)
                    || receipt.app_server_process_generation
                        != Some(job.expected_app_server_process_generation)
                {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "lifecycle controller receipt is stale",
                    ));
                }
            }
            RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain => {}
            RuntimeControllerOutcome::Observed => {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller result is crossed",
                ));
            }
        }
        let controller_outcome_unknown = receipt.outcome == RuntimeControllerOutcome::Uncertain;
        let next_job = next.lifecycle_job_mut(job_id)?;
        next_job.result = Some(result);
        next_job.controller_outcome_unknown = controller_outcome_unknown;
        if next.environments.contains_key(&job.environment_id) {
            if receipt.outcome == RuntimeControllerOutcome::Failed
                && job.action != HubLifecycleAction::Stop
            {
                if job.controller_capability_running {
                    next.unavailable_environments.remove(&job.environment_id);
                } else {
                    next.unavailable_environments
                        .insert(job.environment_id.clone());
                }
            } else {
                next.unavailable_environments
                    .insert(job.environment_id.clone());
            }
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Open a successfully relaunched environment only after its thread and
    /// driver services have been restored against the rebased route.
    pub fn complete_lifecycle_recovery(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if !latest_lifecycle_job_is(self, &job) {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle recovery is stale",
            ));
        }
        let HubLifecycleResult::Controller {
            receipt,
            recovery_complete,
        } = job.result.as_ref().ok_or_else(|| {
            error(
                RadioErrorCode::InvalidState,
                "lifecycle recovery has no controller receipt",
            )
        })?
        else {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle recovery is not available",
            ));
        };
        if *recovery_complete {
            return Ok(());
        }
        if receipt.outcome != RuntimeControllerOutcome::Restarted {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle recovery is not available",
            ));
        }
        let route = self
            .environments
            .get(&job.environment_id)
            .filter(|route| route.project_id == job.project_id)
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Binding,
                    "lifecycle environment route is missing",
                )
            })?;
        if receipt.environment_generation != Some(route.environment_generation)
            || receipt.app_server_process_generation != Some(route.app_server_process_generation)
            || !self.unavailable_environments.contains(&job.environment_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle recovery route is stale",
            ));
        }

        let mut next = self.clone();
        let HubLifecycleResult::Controller {
            recovery_complete, ..
        } = next
            .lifecycle_job_mut(job_id)?
            .result
            .as_mut()
            .expect("validated lifecycle result remains present")
        else {
            unreachable!("validated lifecycle result remains a controller receipt")
        };
        *recovery_complete = true;
        next.unavailable_environments.remove(&job.environment_id);
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Reject an admitted lifecycle before any Controller cycle. A Stop keeps
    /// its existing exact route unavailable; other untouched lifecycle targets
    /// retain the availability recorded at admission.
    pub fn reject_lifecycle_while_busy(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        let result = HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::Rejected,
        };
        if let Some(old) = &job.result {
            return if old == &result {
                Ok(())
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller result changed",
                ))
            };
        }
        if !latest_lifecycle_job_is(self, &job)
            || job.controller_cycles != 0
            || job.controller_outcome_unknown
            || self
                .environments
                .get(&job.environment_id)
                .is_none_or(|route| route.project_id != job.project_id)
            || (self.environment_ready(&job.environment_id) != job.controller_capability_running
                && (job.action != HubLifecycleAction::Stop
                    || self.environment_ready(&job.environment_id)))
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle busy rejection is stale",
            ));
        }

        let mut next = self.clone();
        next.lifecycle_job_mut(job_id)?.result = Some(result);
        if job.action != HubLifecycleAction::Stop && job.controller_capability_running {
            next.unavailable_environments.remove(&job.environment_id);
        } else {
            next.unavailable_environments
                .insert(job.environment_id.clone());
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Persist a terminal client-side failure, or delegate a controller
    /// receipt to its atomic route-transition path.
    pub fn complete_lifecycle_controller(
        &mut self,
        job_id: &RadioId,
        result: HubLifecycleResult,
    ) -> Result<(), RadioError> {
        if let HubLifecycleResult::Controller {
            receipt,
            recovery_complete,
        } = result
        {
            if recovery_complete {
                return Err(error(
                    RadioErrorCode::InvalidState,
                    "lifecycle recovery cannot be pre-completed",
                ));
            }
            return self.apply_lifecycle_receipt(job_id, *receipt);
        }

        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if result
            == (HubLifecycleResult::ClientFailure {
                failure: RuntimeControllerClientErrorCode::Rejected,
            })
            && job.result.is_none()
            && job.controller_cycles == 0
        {
            return self.reject_lifecycle_while_busy(job_id);
        }
        if let Some(old) = &job.result {
            return if old == &result {
                Ok(())
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller result changed",
                ))
            };
        }
        if !latest_lifecycle_job_is(self, &job) || !lifecycle_result_matches(&job, &result) {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle controller result is crossed",
            ));
        }
        let HubLifecycleResult::ClientFailure { failure } = &result else {
            unreachable!("controller receipt results return through apply_lifecycle_receipt")
        };
        let outcome_unknown = *failure == RuntimeControllerClientErrorCode::OutcomeUnknown;
        if outcome_unknown
            && (job.controller_cycles == 0
                || !job.controller_outcome_unknown
                || !self.unavailable_environments.contains(&job.environment_id))
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "unknown lifecycle outcome is not durably fenced",
            ));
        }
        let mut next = self.clone();
        let next_job = next.lifecycle_job_mut(job_id)?;
        next_job.result = Some(result);
        next_job.controller_outcome_unknown = outcome_unknown;
        if next.environments.contains_key(&job.environment_id) {
            if outcome_unknown || job.action == HubLifecycleAction::Stop {
                next.unavailable_environments
                    .insert(job.environment_id.clone());
            } else if job.controller_capability_running {
                next.unavailable_environments.remove(&job.environment_id);
            } else {
                next.unavailable_environments
                    .insert(job.environment_id.clone());
            }
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    pub fn record_lifecycle_delivery_attempt(
        &mut self,
        job_id: &RadioId,
        delivery_unknown: bool,
    ) -> Result<(), RadioError> {
        let job = self.lifecycle_job_mut(job_id)?;
        if job.result.is_none() || job.provider_message_id.is_some() {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle presentation is not pending",
            ));
        }
        job.delivery_attempts = job.delivery_attempts.checked_add(1).ok_or_else(|| {
            error(
                RadioErrorCode::Conflict,
                "lifecycle delivery attempt count overflowed",
            )
        })?;
        job.delivery_unknown = delivery_unknown;
        Ok(())
    }

    pub fn complete_lifecycle_delivery(
        &mut self,
        job_id: &RadioId,
        provider_message_id: RadioId,
    ) -> Result<(), RadioError> {
        let job = self.lifecycle_job_mut(job_id)?;
        if job.result.is_none() || job.delivery_attempts == 0 {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle presentation has not been attempted",
            ));
        }
        if let Some(old) = &job.provider_message_id {
            return if old == &provider_message_id {
                Ok(())
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle provider message identity changed",
                ))
            };
        }
        job.provider_message_id = Some(provider_message_id);
        job.delivery_unknown = false;
        Ok(())
    }

    /// Record a provider-declared permanent presentation failure. The
    /// deterministic presentation identity remains in the bounded job log for
    /// exact ingress deduplication, but it no longer blocks later work.
    pub fn fail_lifecycle_delivery(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self.lifecycle_job_mut(job_id)?;
        if job.result.is_none() || job.provider_message_id.is_some() || job.delivery_attempts == 0 {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle presentation failure is not pending",
            ));
        }
        job.delivery_unknown = false;
        Ok(())
    }

    fn lifecycle_job_mut(&mut self, job_id: &RadioId) -> Result<&mut HubLifecycleJob, RadioError> {
        self.lifecycle_jobs
            .iter_mut()
            .find(|job| &job.job_id == job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))
    }

    fn validate_new_lifecycle_job(&self, job: &HubLifecycleJob) -> Result<(), RadioError> {
        self.projects.get(&job.project_id).ok_or_else(|| {
            error(
                RadioErrorCode::Binding,
                "lifecycle project is not registered",
            )
        })?;
        let profile = self.active_lifecycle_profile(&job.project_id, &job.environment_id);
        let route = self.environments.get(&job.environment_id);
        let retries_failed_stop = job.action == HubLifecycleAction::Stop
            && job.controller_capability_running
            && !self.environment_ready(&job.environment_id)
            && self
                .lifecycle_jobs
                .iter()
                .rev()
                .find(|previous| previous.environment_id == job.environment_id)
                .is_some_and(|previous| {
                    let failed = match previous.result.as_ref() {
                        Some(HubLifecycleResult::ClientFailure { .. }) => true,
                        Some(HubLifecycleResult::Controller { receipt, .. }) => {
                            receipt.outcome == RuntimeControllerOutcome::Failed
                        }
                        None => false,
                    };
                    previous.action == HubLifecycleAction::Stop
                        && previous.presentation_terminal()
                        && !previous.controller_outcome_unknown
                        && previous.project_id == job.project_id
                        && previous.runtime_id == job.runtime_id
                        && previous.profile_id == job.profile_id
                        && previous.profile_generation == job.profile_generation
                        && previous.expected_environment_generation
                            == job.expected_environment_generation
                        && previous.expected_app_server_process_generation
                            == job.expected_app_server_process_generation
                        && failed
                });
        if profile.is_none_or(|profile| {
            profile.runtime_id != job.runtime_id
                || profile.project_id != job.project_id
                || profile.profile_id != job.profile_id
                || profile.profile_generation != job.profile_generation
        }) || route.is_none_or(|route| {
            route.project_id != job.project_id
                || route.environment_generation != job.expected_environment_generation
                || route.app_server_process_generation != job.expected_app_server_process_generation
        }) || job.profile_generation == 0
            || self
                .cleanup_pending_environments
                .contains(&job.environment_id)
            || job.expected_environment_generation == 0
            || job.expected_app_server_process_generation == 0
            || (self.environment_ready(&job.environment_id) != job.controller_capability_running
                && !retries_failed_stop)
            || !lifecycle_capability_revision(job)
                .is_ok_and(|revision| revision == job.controller_capability_revision)
            || job.controller_cycles != 0
            || job.controller_outcome_unknown
            || job.result.is_some()
            || job.delivery_attempts != 0
            || job.delivery_unknown
            || job.provider_message_id.is_some()
        {
            return Err(error(
                RadioErrorCode::Authority,
                "lifecycle job is outside its registered route",
            ));
        }
        Ok(())
    }

    pub fn queue_outbound(&mut self, item: HubOutboxMetadata) -> Result<(), RadioError> {
        if item.delivery_attempts != 0 || item.delivery_unknown {
            return Err(error(
                RadioErrorCode::Conflict,
                "new outbox item has delivery history",
            ));
        }
        self.validate_outbox(&item)?;
        if let Some(old) = self.outbox.get(&item.presentation_id) {
            return if old == &item {
                Ok(())
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "presentation ID was reused",
                ))
            };
        }
        if self.outbox.len() == MAX_HUB_OUTBOX_METADATA {
            return Err(error(RadioErrorCode::QueueFull, "outbox bound is full"));
        }
        self.outbox.insert(item.presentation_id.clone(), item);
        Ok(())
    }

    pub fn record_delivery_attempt(
        &mut self,
        presentation_id: &RadioId,
        delivery_unknown: bool,
    ) -> Result<(), RadioError> {
        let item = self
            .outbox
            .get_mut(presentation_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "presentation is not queued"))?;
        item.delivery_attempts = item.delivery_attempts.checked_add(1).ok_or_else(|| {
            error(
                RadioErrorCode::Conflict,
                "delivery attempt count overflowed",
            )
        })?;
        item.delivery_unknown = delivery_unknown;
        Ok(())
    }

    pub fn complete_outbound(&mut self, presentation_id: &RadioId) -> Result<(), RadioError> {
        self.outbox
            .remove(presentation_id)
            .map(|_| ())
            .ok_or_else(|| error(RadioErrorCode::Binding, "presentation is not queued"))
    }

    fn validate_outbox(&self, item: &HubOutboxMetadata) -> Result<(), RadioError> {
        let attachment = self
            .attachments
            .get(&item.provider_attachment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "outbox attachment is missing"))?;
        let HubAttachmentTarget::Attached { codex_thread_id } = &attachment.target else {
            return Err(error(
                RadioErrorCode::Conflict,
                "outbox attachment is not finalized",
            ));
        };
        if self
            .environments
            .get(&attachment.environment_id)
            .is_none_or(|route| route.route_generation != item.environment_route_generation)
            || self.threads.get(codex_thread_id).is_none_or(|route| {
                route.environment_route_generation != item.environment_route_generation
                    || route.route_generation != item.thread_route_generation
            })
        {
            return Err(error(RadioErrorCode::Conflict, "outbox route is stale"));
        }
        Ok(())
    }

    fn bytes(&self) -> Result<Vec<u8>, RadioError> {
        self.validate()?;
        let value = serde_json::to_value(self)
            .map_err(|_| error(RadioErrorCode::Integrity, "Hub state is not serializable"))?;
        canonical_json_bytes(&value)
            .map_err(|_| error(RadioErrorCode::Integrity, "Hub state is not canonical"))
    }

    fn restore(bytes: &[u8]) -> Result<Self, RadioError> {
        let state: Self = decode_strict_json(bytes)
            .map_err(|_| error(RadioErrorCode::Integrity, "Hub state JSON is not strict"))?;
        state.validate()?;
        Ok(state)
    }

    fn validate(&self) -> Result<(), RadioError> {
        let invalid = self.version != HUB_STATE_VERSION
            || (self.mode.enabled && self.mode.panic_locked)
            || self.providers.len() > MAX_PROVIDERS
            || self.projects.len() > MAX_PROJECTS
            || self.lifecycle_profiles.len() > MAX_ENVIRONMENTS
            || self.environments.len() > MAX_ENVIRONMENTS
            || self.unavailable_environments.len() > self.environments.len()
            || self.cleanup_pending_environments.len() > self.unavailable_environments.len()
            || self.threads.len() > MAX_THREADS
            || self.attachments.len() > MAX_ATTACHMENTS
            || self.event_dedup.len() > MAX_HUB_EVENT_DEDUP
            || self.outbox.len() > MAX_HUB_OUTBOX_METADATA
            || self.lifecycle_jobs.len() > MAX_HUB_LIFECYCLE_JOBS
            || self
                .providers
                .iter()
                .any(|(id, registration)| id != &registration.provider_registration_id)
            || provider_registrations_collide(self.providers.values())
            || self.projects.iter().any(|(id, route)| {
                id != &route.project_id
                    || !self.providers.contains_key(&route.provider_registration_id)
                    || route.authorized_principals.is_empty()
                    || route.authorized_principals.len() > MAX_ACL_PRINCIPALS
                    || route.display_name.as_deref().is_some_and(|name| {
                        !(1..=150).contains(&name.chars().count())
                            || name.chars().any(char::is_control)
                    })
                    || route
                        .default_environment_id
                        .as_ref()
                        .is_some_and(|environment_id| {
                            self.environments
                                .get(environment_id)
                                .is_none_or(|environment| {
                                    environment.project_id != route.project_id
                                })
                        })
            })
            || project_routes_collide(self.projects.values())
            || self
                .lifecycle_profiles
                .iter()
                .any(|(environment_id, profile)| {
                    environment_id != &profile.environment_id
                        || profile.profile_generation == 0
                        || !self.projects.contains_key(&profile.project_id)
                        || self
                            .environments
                            .get(environment_id)
                            .is_some_and(|environment| environment.project_id != profile.project_id)
                })
            || lifecycle_profiles_collide(self.lifecycle_profiles.values())
            || self.environments.iter().any(|(id, route)| {
                id != &route.environment_id
                    || route.route_generation == 0
                    || route.environment_generation == 0
                    || route.app_server_process_generation == 0
                    || route.session.port == 0
                    || route.driver_compatibility.validate().is_err()
                    || !self.projects.contains_key(&route.project_id)
            })
            || environment_routes_collide(self.environments.values())
            || self
                .unavailable_environments
                .iter()
                .any(|id| !self.environments.contains_key(id))
            || self
                .cleanup_pending_environments
                .iter()
                .any(|id| !self.unavailable_environments.contains(id))
            || self.threads.iter().any(|(id, route)| {
                id != &route.codex_thread_id
                    || route.route_generation == 0
                    || route.thread_generation == 0
                    || self
                        .environments
                        .get(&route.environment_id)
                        .is_none_or(|environment| {
                            environment.project_id != route.project_id
                                || route.environment_route_generation > environment.route_generation
                        })
            })
            || thread_routes_collide(self.threads.values())
            || self.attachments.iter().any(|(id, attachment)| {
                id != &attachment.provider_attachment_id || !attachment_matches(self, attachment)
            })
            || attachment_routes_collide(self.attachments.values())
            || self.event_dedup.iter().any(|receipt| {
                !self.projects.values().any(|route| {
                    route.provider_registration_id == receipt.provider_registration_id
                        && route.conversation_id == receipt.conversation_id
                })
            })
            || event_receipts_collide(&self.event_dedup)
            || self.outbox.iter().any(|(id, item)| {
                id != &item.presentation_id
                    || item.environment_route_generation == 0
                    || item.thread_route_generation == 0
                    || self
                        .attachments
                        .get(&item.provider_attachment_id)
                        .is_none_or(|attachment| {
                            !matches!(attachment.target, HubAttachmentTarget::Attached { .. })
                        })
            })
            || self
                .lifecycle_jobs
                .iter()
                .any(|job| !lifecycle_job_matches(self, job))
            || lifecycle_jobs_collide(&self.lifecycle_jobs);
        if invalid {
            Err(error(
                RadioErrorCode::Integrity,
                "Hub state is inconsistent",
            ))
        } else {
            Ok(())
        }
    }
}

fn lifecycle_profiles_collide<'a>(profiles: impl Iterator<Item = &'a HubLifecycleProfile>) -> bool {
    let mut environment_ids = BTreeSet::new();
    let mut credential_refs = BTreeSet::new();
    profiles.into_iter().any(|profile| {
        !environment_ids.insert(&profile.environment_id)
            || !credential_refs.insert(&profile.environment_credential_ref)
    })
}

fn project_routes_collide<'a>(routes: impl Iterator<Item = &'a HubProjectRoute>) -> bool {
    let mut registrations = BTreeSet::new();
    let mut channels = BTreeSet::new();
    routes.into_iter().any(|route| {
        !registrations.insert(&route.project_channel_registration_id)
            || !channels.insert((&route.provider_registration_id, &route.conversation_id))
    })
}

fn provider_registrations_collide<'a>(
    registrations: impl Iterator<Item = &'a HubProviderRegistration>,
) -> bool {
    let mut identities = BTreeSet::new();
    let mut credentials = BTreeSet::new();
    registrations.into_iter().any(|registration| {
        !identities.insert((
            &registration.provider_kind,
            &registration.installation_id,
            &registration.tenant_id,
            &registration.application_id,
        )) || !credentials.insert(&registration.credential_ref)
    })
}

fn environment_routes_collide<'a>(
    environments: impl Iterator<Item = &'a HubEnvironmentRoute>,
) -> bool {
    let mut app_servers = BTreeSet::new();
    let mut credentials = BTreeSet::new();
    environments.into_iter().any(|environment| {
        !app_servers.insert(&environment.app_server_instance_id)
            || !credentials.insert(&environment.session.credential_ref)
    })
}

fn thread_routes_collide<'a>(threads: impl Iterator<Item = &'a HubThreadRoute>) -> bool {
    let mut driver_routes = BTreeSet::new();
    threads
        .into_iter()
        .any(|thread| !driver_routes.insert(&thread.driver_route_id))
}

fn attachment_matches(state: &HubState, attachment: &HubProviderAttachment) -> bool {
    let project_matches = state
        .projects
        .get(&attachment.project_id)
        .is_some_and(|project| {
            project.provider_registration_id == attachment.provider_registration_id
                && project.conversation_id == attachment.conversation_id
                && project
                    .authorized_principals
                    .contains(&attachment.principal_id)
        });
    let environment_matches = state
        .environments
        .get(&attachment.environment_id)
        .is_some_and(|environment| {
            environment.project_id == attachment.project_id
                && match &attachment.target {
                    HubAttachmentTarget::Reserved {
                        environment_route_generation,
                    } => *environment_route_generation > 0,
                    HubAttachmentTarget::Attached { .. } => true,
                }
        });
    let thread_matches = match &attachment.target {
        HubAttachmentTarget::Reserved { .. } => true,
        HubAttachmentTarget::Attached { codex_thread_id } => {
            state.threads.get(codex_thread_id).is_some_and(|thread| {
                thread.project_id == attachment.project_id
                    && thread.environment_id == attachment.environment_id
            })
        }
    };
    project_matches && environment_matches && thread_matches
}

fn attachment_routes_collide<'a>(
    attachments: impl Iterator<Item = &'a HubProviderAttachment>,
) -> bool {
    let mut coordinates = BTreeSet::new();
    attachments.into_iter().any(|attachment| {
        !coordinates.insert((
            &attachment.provider_registration_id,
            &attachment.conversation_id,
            &attachment.provider_thread_id,
        ))
    })
}

fn event_receipts_collide(receipts: &VecDeque<EventReceipt>) -> bool {
    let mut identities = BTreeSet::new();
    receipts.iter().any(|receipt| {
        !identities.insert((
            &receipt.provider_registration_id,
            &receipt.conversation_id,
            &receipt.event_id,
        ))
    })
}

fn same_lifecycle_ingress(left: &HubLifecycleJob, right: &HubLifecycleJob) -> bool {
    left.job_id == right.job_id
        && left.project_id == right.project_id
        && left.provider_thread_id == right.provider_thread_id
        && left.content_digest == right.content_digest
        && left.action == right.action
        && left.runtime_id == right.runtime_id
        && left.environment_id == right.environment_id
        && left.profile_id == right.profile_id
        && left.profile_generation == right.profile_generation
        && left.expected_environment_generation == right.expected_environment_generation
        && left.expected_app_server_process_generation
            == right.expected_app_server_process_generation
        && left.controller_capability_running == right.controller_capability_running
        && left.controller_capability_revision == right.controller_capability_revision
}

fn latest_lifecycle_job_is(state: &HubState, job: &HubLifecycleJob) -> bool {
    state
        .lifecycle_jobs
        .iter()
        .rev()
        .find(|candidate| candidate.environment_id == job.environment_id)
        .is_some_and(|latest| latest.job_id == job.job_id)
}

fn lifecycle_availability_matches(state: &HubState, job: &HubLifecycleJob) -> bool {
    if !latest_lifecycle_job_is(state, job) {
        return true;
    }
    if completed_lifecycle_is_locally_revalidated(state, job) {
        return true;
    }
    if terminal_unknown_lifecycle_is_superseded(state, job) {
        return state.environments.contains_key(&job.environment_id)
            && !state.unavailable_environments.contains(&job.environment_id);
    }
    let environment_exists = state.environments.contains_key(&job.environment_id);
    let unavailable = state.unavailable_environments.contains(&job.environment_id);
    let expected_availability =
        environment_exists && unavailable != job.controller_capability_running;
    match &job.result {
        None if !job.controller_outcome_unknown => {
            expected_availability || lifecycle_waits_for_quiescence(state, job)
        }
        None => !environment_exists || unavailable,
        Some(HubLifecycleResult::Controller {
            receipt,
            recovery_complete: true,
        }) if receipt.outcome == RuntimeControllerOutcome::Restarted => {
            environment_exists && !unavailable
        }
        Some(HubLifecycleResult::Controller { receipt, .. })
            if receipt.outcome == RuntimeControllerOutcome::Failed =>
        {
            expected_availability
        }
        Some(HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
        }) => !environment_exists || unavailable,
        Some(HubLifecycleResult::ClientFailure { .. }) => expected_availability,
        _ => !environment_exists || unavailable,
    }
}

fn lifecycle_waits_for_quiescence(state: &HubState, job: &HubLifecycleJob) -> bool {
    job.result.is_none()
        && !job.controller_outcome_unknown
        && job.controller_cycles < MAX_HUB_LIFECYCLE_CYCLES
        && state.environments.contains_key(&job.environment_id)
        && state.unavailable_environments.contains(&job.environment_id)
}

fn lifecycle_job_matches(state: &HubState, job: &HubLifecycleJob) -> bool {
    let Some(profile) = state.lifecycle_profiles.get(&job.environment_id) else {
        return false;
    };
    if !state.projects.contains_key(&job.project_id)
        || profile.runtime_id != job.runtime_id
        || profile.project_id != job.project_id
        || profile.profile_id != job.profile_id
        || job.profile_generation > profile.profile_generation
        || job.profile_generation == 0
        || job.expected_environment_generation == 0
        || job.expected_app_server_process_generation == 0
        || job.controller_cycles > MAX_HUB_LIFECYCLE_CYCLES
        || !lifecycle_capability_revision(job)
            .is_ok_and(|revision| revision == job.controller_capability_revision)
        || !lifecycle_controller_outcome_matches(job)
        || !lifecycle_capability_facts_match(state, job)
        || !lifecycle_availability_matches(state, job)
        || (job.result.is_none()
            && (job.delivery_attempts != 0
                || job.delivery_unknown
                || job.provider_message_id.is_some()))
        || (job.delivery_unknown && job.delivery_attempts == 0)
        || (job.provider_message_id.is_some()
            && (job.result.is_none() || job.delivery_attempts == 0 || job.delivery_unknown))
    {
        return false;
    }
    job.result
        .as_ref()
        .is_none_or(|result| lifecycle_result_matches(job, result))
}

fn lifecycle_controller_outcome_matches(job: &HubLifecycleJob) -> bool {
    if job.controller_cycles == 0 && job.controller_outcome_unknown {
        return false;
    }
    match &job.result {
        None => true,
        Some(HubLifecycleResult::Controller { receipt, .. }) => {
            job.controller_outcome_unknown
                == (receipt.outcome == RuntimeControllerOutcome::Uncertain)
        }
        Some(HubLifecycleResult::ClientFailure { failure }) => {
            job.controller_outcome_unknown
                == (*failure == RuntimeControllerClientErrorCode::OutcomeUnknown)
        }
    }
}

fn lifecycle_capability_facts_match(state: &HubState, job: &HubLifecycleJob) -> bool {
    if !latest_lifecycle_job_is(state, job) {
        return true;
    }
    if completed_lifecycle_is_locally_revalidated(state, job) {
        return true;
    }
    if terminal_unknown_lifecycle_is_superseded(state, job) {
        return true;
    }
    let Some(route) = state
        .environments
        .get(&job.environment_id)
        .filter(|route| route.project_id == job.project_id)
    else {
        return false;
    };
    match &job.result {
        Some(HubLifecycleResult::Controller { receipt, .. })
            if receipt.outcome == RuntimeControllerOutcome::Restarted =>
        {
            receipt.environment_generation == Some(route.environment_generation)
                && receipt.app_server_process_generation
                    == Some(route.app_server_process_generation)
        }
        _ => {
            route.environment_generation == job.expected_environment_generation
                && route.app_server_process_generation == job.expected_app_server_process_generation
        }
    }
}

fn completed_lifecycle_is_locally_revalidated(state: &HubState, job: &HubLifecycleJob) -> bool {
    // Once a Controller result no longer blocks registration, the lifecycle
    // job is history rather than the owner of current route availability.
    // A later local stop or removal may fence that same current route without
    // contradicting the earlier result. Identity and generations must still
    // be current and monotonic.
    job.result.is_some()
        && !job.controller_outcome_unknown
        && !job.blocks_environment_registration()
        && state
            .environments
            .get(&job.environment_id)
            .filter(|route| route.project_id == job.project_id)
            .is_some_and(|route| {
                route.environment_generation >= job.expected_environment_generation
                    && route.app_server_process_generation
                        >= job.expected_app_server_process_generation
            })
}

fn terminal_unknown_lifecycle_is_superseded(state: &HubState, job: &HubLifecycleJob) -> bool {
    matches!(
        job.result,
        Some(HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
        })
    ) && job.presentation_terminal()
        && state
            .environments
            .get(&job.environment_id)
            .filter(|route| route.project_id == job.project_id)
            .is_some_and(|route| {
                route.environment_generation >= job.expected_environment_generation
                    && route.app_server_process_generation
                        >= job.expected_app_server_process_generation
                    && (route.environment_generation > job.expected_environment_generation
                        || route.app_server_process_generation
                            > job.expected_app_server_process_generation)
            })
}

fn lifecycle_result_matches(job: &HubLifecycleJob, result: &HubLifecycleResult) -> bool {
    match result {
        HubLifecycleResult::Controller {
            receipt,
            recovery_complete,
        } => {
            job.mutation_request()
                .is_ok_and(|request| receipt.validate_for_request(&request).is_ok())
                && matches!(
                    (job.action, &receipt.outcome),
                    (
                        HubLifecycleAction::Stop,
                        &RuntimeControllerOutcome::StoppedRetained
                    ) | (
                        HubLifecycleAction::Restart,
                        &RuntimeControllerOutcome::Restarted
                    ) | (
                        _,
                        &RuntimeControllerOutcome::Failed | &RuntimeControllerOutcome::Uncertain
                    )
                )
                && match receipt.outcome {
                    RuntimeControllerOutcome::StoppedRetained => {
                        receipt.app_server_process_generation
                            == Some(job.expected_app_server_process_generation)
                    }
                    RuntimeControllerOutcome::Restarted => {
                        receipt.app_server_process_generation
                            == job.expected_app_server_process_generation.checked_add(1)
                    }
                    RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain => true,
                    RuntimeControllerOutcome::Observed => false,
                }
                && (!recovery_complete
                    || matches!(
                        (job.action, &receipt.outcome),
                        (
                            HubLifecycleAction::Restart,
                            &RuntimeControllerOutcome::Restarted
                        )
                    ))
        }
        HubLifecycleResult::ClientFailure { .. } => true,
    }
}

fn lifecycle_jobs_collide(jobs: &VecDeque<HubLifecycleJob>) -> bool {
    let mut job_ids = BTreeSet::new();
    jobs.iter().any(|job| !job_ids.insert(&job.job_id))
}

#[derive(Debug)]
pub struct HubStateStore(PathBuf);

/// Lifetime lease for the one Hub process that owns an installation state
/// root. The OS releases the lock if that process exits unexpectedly.
#[derive(Debug)]
pub struct HubOwnerLease {
    _file: File,
}

impl HubStateStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, RadioError> {
        let root = root.into();
        if !root.is_absolute() || !safe_directory(&root)? {
            return Err(error(RadioErrorCode::Storage, "Hub state root is unsafe"));
        }
        Ok(Self(root))
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.0
    }

    pub fn acquire_owner_lease(&self) -> Result<HubOwnerLease, RadioError> {
        fs::create_dir_all(&self.0).map_err(|_| storage("Hub state root cannot be created"))?;
        if !safe_directory(&self.0)? {
            return Err(error(RadioErrorCode::Integrity, "Hub state root is unsafe"));
        }
        let path = self.0.join(OWNER_LOCK_FILE);
        let lease = acquire_lock(&path).map_err(|failure| {
            if failure.code == RadioErrorCode::Lease {
                error(
                    RadioErrorCode::Lease,
                    "Hub state already has an active owner",
                )
            } else {
                failure
            }
        })?;
        Ok(HubOwnerLease { _file: lease })
    }

    pub fn write(&self, state: &HubState) -> Result<(), RadioError> {
        fs::create_dir_all(&self.0).map_err(|_| storage("Hub state root cannot be created"))?;
        if !safe_directory(&self.0)? {
            return Err(error(RadioErrorCode::Integrity, "Hub state root is unsafe"));
        }
        let paths = StatePaths::new(&self.0);
        let lock = acquire_lock(&paths.lock)?;
        recover(&paths)?;
        let bytes = state.bytes()?;
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(error(RadioErrorCode::QueueFull, "Hub state is too large"));
        }
        reject_existing(&paths.stage)?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&paths.stage)
            .map_err(|_| storage("Hub state stage cannot be created"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| storage("Hub state stage cannot be written"))?;
        if paths.current.exists() {
            fs::rename(&paths.current, &paths.previous)
                .map_err(|_| storage("Hub state backup failed"))?;
        }
        fs::rename(&paths.stage, &paths.current)
            .map_err(|_| storage("Hub state publish failed"))?;
        sync_directory(&self.0);
        remove_file(&paths.previous)?;
        File::unlock(&lock).map_err(|_| storage("Hub state unlock failed"))
    }

    pub fn read(&self) -> Result<Option<HubState>, RadioError> {
        if !self.0.exists() {
            return Ok(None);
        }
        let paths = StatePaths::new(&self.0);
        let lock = acquire_lock(&paths.lock)?;
        recover(&paths)?;
        let mut file = match File::open(&paths.current) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(storage("Hub state cannot be read")),
        };
        if file
            .metadata()
            .map_err(|_| storage("Hub state cannot be inspected"))?
            .len()
            > MAX_STATE_BYTES
        {
            return Err(error(RadioErrorCode::Integrity, "Hub state is too large"));
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|_| storage("Hub state cannot be read"))?;
        let state = HubState::restore(&bytes)?;
        File::unlock(&lock).map_err(|_| storage("Hub state unlock failed"))?;
        Ok(Some(state))
    }
}

struct StatePaths {
    current: PathBuf,
    stage: PathBuf,
    previous: PathBuf,
    lock: PathBuf,
}

impl StatePaths {
    fn new(root: &Path) -> Self {
        Self {
            current: root.join(STATE_FILE),
            stage: root.join("hub-state.json.new"),
            previous: root.join("hub-state.json.previous"),
            lock: root.join("hub-state.lock"),
        }
    }
}

fn storage(message: &'static str) -> RadioError {
    error(RadioErrorCode::Storage, message)
}

fn safe_directory(path: &Path) -> Result<bool, RadioError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir() && !metadata.file_type().is_symlink()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(_) => Err(storage("Hub state root cannot be inspected")),
    }
}

fn reject_existing(path: &Path) -> Result<(), RadioError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(error(
            RadioErrorCode::Integrity,
            "Hub state path already exists",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage("Hub state path cannot be inspected")),
    }
}

fn acquire_lock(path: &Path) -> Result<File, RadioError> {
    if path
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.file_type().is_symlink())
    {
        return Err(error(RadioErrorCode::Integrity, "Hub state lock is unsafe"));
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| storage("Hub state lock cannot be opened"))?;
    file.try_lock()
        .map_err(|_| error(RadioErrorCode::Lease, "Hub state is locked"))?;
    Ok(file)
}

fn recover(paths: &StatePaths) -> Result<(), RadioError> {
    for path in [&paths.current, &paths.stage, &paths.previous] {
        if path
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.file_type().is_symlink() || !metadata.is_file())
        {
            return Err(error(RadioErrorCode::Integrity, "Hub state path is unsafe"));
        }
    }
    if paths.current.exists() {
        remove_file(&paths.stage)?;
        remove_file(&paths.previous)
    } else if paths.previous.exists() {
        fs::rename(&paths.previous, &paths.current)
            .map_err(|_| storage("Hub state recovery failed"))?;
        remove_file(&paths.stage)
    } else {
        remove_file(&paths.stage)
    }
}

fn remove_file(path: &Path) -> Result<(), RadioError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage("Hub state cleanup failed")),
    }
}

fn sync_directory(path: &Path) {
    if let Ok(directory) = File::open(path) {
        let _ = directory.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_policy_defaults_to_attention_and_completion() {
        assert_eq!(
            ProjectNotificationPolicy::default(),
            ProjectNotificationPolicy::NeedsAttentionAndCompletion
        );
        assert_eq!(
            ProjectNotificationPolicy::ALL,
            [
                ProjectNotificationPolicy::Off,
                ProjectNotificationPolicy::NeedsAttention,
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
            ]
        );
        assert_eq!(HubState::new().notification_control_revision(), 0);
    }

    // TC-ACC-RADIO-003 / FR-RADIO-011-NOTIFICATIONS.
    #[test]
    fn notification_policy_revision_advances_for_actual_policy_and_registration_changes() {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        assert_eq!(state.notification_control_revision(), 0);
        state.register_project(project("p1")).unwrap();
        assert_eq!(state.notification_control_revision(), 1);
        state.register_project(project("p2")).unwrap();
        assert_eq!(state.notification_control_revision(), 2);

        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        assert_eq!(state.notification_control_revision(), 3);
        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::NeedsAttention)
            .unwrap();
        assert_eq!(state.notification_control_revision(), 4);
        assert_eq!(state.project(&id("p1")), Some(&project("p1")));
        assert_eq!(state.project(&id("p2")), Some(&project("p2")));

        let before_no_op = state.bytes().unwrap();
        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::NeedsAttention)
            .unwrap();
        assert_eq!(state.bytes().unwrap(), before_no_op);
        assert!(state.register_project(project("p1")).is_err());
        assert_eq!(state.bytes().unwrap(), before_no_op);
        assert!(state.detach_project(&id("missing")).is_err());
        assert_eq!(state.bytes().unwrap(), before_no_op);
        assert!(
            state
                .set_notification_policy(&id("missing"), ProjectNotificationPolicy::Off)
                .is_err()
        );
        assert_eq!(state.bytes().unwrap(), before_no_op);

        state.detach_project(&id("p1")).unwrap();
        assert_eq!(state.notification_control_revision(), 5);
        let detached = state.bytes().unwrap();
        assert!(state.detach_project(&id("p1")).is_err());
        assert_eq!(state.bytes().unwrap(), detached);
        state.register_project(project("p1")).unwrap();
        assert_eq!(state.notification_control_revision(), 6);
        assert_eq!(state.project(&id("p1")), Some(&project("p1")));
        assert_eq!(state.project(&id("p2")), Some(&project("p2")));
    }

    #[test]
    fn notification_policy_revision_is_unchanged_by_unrelated_or_rejected_operations() {
        let mut state = populated();
        let revision = state.notification_control_revision();
        let original = state.bytes().unwrap();
        assert!(state.detach_project(&id("p1")).is_err());
        let mut invalid = project("p3");
        invalid.authorized_principals.clear();
        assert!(state.register_project(invalid).is_err());
        assert_eq!(state.bytes().unwrap(), original);

        state.local_enable();
        state
            .set_default_environment(&id("p1"), &id("environment-p1"))
            .unwrap();
        state
            .set_environment_ready(&id("p1"), &id("environment-p1"), false)
            .unwrap();
        assert_eq!(state.notification_control_revision(), revision);
    }

    #[test]
    fn notification_policy_revision_exhaustion_rejects_before_any_state_or_cleanup_mutation() {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        state.register_project(project("p1")).unwrap();
        let profile = lifecycle_profile("p1", 1);
        state
            .lifecycle_profiles
            .insert(profile.environment_id.clone(), profile.clone());
        state.notification_control_revision = u64::MAX;
        let original = state.bytes().unwrap();

        assert_eq!(
            state
                .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), original);
        assert_eq!(
            state.register_project(project("p2")).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), original);
        assert_eq!(
            state.detach_project(&id("p1")).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), original);
        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::NeedsAttention)
            .unwrap();
        assert_eq!(state.bytes().unwrap(), original);
        assert_eq!(
            state.lifecycle_profiles.get(&profile.environment_id),
            Some(&profile)
        );

        let mut last_policy_change = state.clone();
        last_policy_change.notification_control_revision = u64::MAX - 1;
        last_policy_change
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        assert_eq!(last_policy_change.notification_control_revision(), u64::MAX);
        assert_eq!(
            last_policy_change
                .project(&id("p1"))
                .unwrap()
                .notification_policy,
            ProjectNotificationPolicy::Off
        );

        state.notification_control_revision = u64::MAX - 1;
        state.detach_project(&id("p1")).unwrap();
        assert_eq!(state.notification_control_revision(), u64::MAX);
        assert!(state.project(&id("p1")).is_none());
        assert!(state.lifecycle_profiles.is_empty());
    }

    #[test]
    fn notification_policy_revision_defaults_only_when_legacy_state_omits_the_field() {
        let mut original = populated();
        let mut legacy = serde_json::to_value(&original).unwrap();
        assert!(
            legacy
                .as_object_mut()
                .unwrap()
                .remove("notificationControlRevision")
                .is_some()
        );
        let mut restored = HubState::restore(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert_eq!(restored.notification_control_revision(), 0);
        original.notification_control_revision = 0;
        assert_eq!(restored, original);
        assert_eq!(restored.version, HUB_STATE_VERSION);
        restored
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        assert_eq!(restored.notification_control_revision(), 1);
        assert_eq!(
            HubState::restore(&restored.bytes().unwrap()).unwrap(),
            restored
        );

        legacy["notificationControlRevision"] = serde_json::json!(null);
        assert!(HubState::restore(&serde_json::to_vec(&legacy).unwrap()).is_err());
        legacy["notificationControlRevision"] = serde_json::json!(-1);
        assert!(HubState::restore(&serde_json::to_vec(&legacy).unwrap()).is_err());
    }

    fn id(value: impl Into<String>) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn project(name: &str) -> HubProjectRoute {
        HubProjectRoute {
            project_id: id(name),
            display_name: Some(format!("Project {name}")),
            project_channel_registration_id: id(format!("channel-route-{name}")),
            provider_registration_id: id("provider-1"),
            conversation_id: id(format!("channel-{name}")),
            default_environment_id: None,
            notification_policy: ProjectNotificationPolicy::NeedsAttention,
            authorized_principals: BTreeSet::from([id("owner")]),
        }
    }

    fn session(environment: &str) -> HubEnvironmentSessionRoute {
        HubEnvironmentSessionRoute {
            host: id("environment.internal"),
            port: 22,
            user: id("spacesuit"),
            credential_ref: id(format!("credential-{environment}")),
        }
    }

    fn provider() -> HubProviderRegistration {
        HubProviderRegistration {
            provider_registration_id: id("provider-1"),
            provider_kind: id("slack"),
            installation_id: id("installation-1"),
            tenant_id: id("tenant-1"),
            application_id: id("application-1"),
            owner_user_id: id("owner"),
            credential_ref: id("provider-credential-1"),
        }
    }

    fn compatibility() -> AcceptedDriverCompatibility {
        AcceptedDriverCompatibility::new(
            "0.150.0",
            Digest::of_text("runtime"),
            crate::DriverArchitecture::LinuxAmd64,
            crate::RequestUserInputCapability::UnsupportedFailVisible,
        )
        .unwrap()
    }

    fn environment(project: &str, environment: &str, generation: u64) -> HubEnvironmentRoute {
        HubEnvironmentRoute {
            project_id: id(project),
            environment_id: id(environment),
            route_generation: generation,
            environment_generation: generation,
            app_server_instance_id: id(format!("app-{environment}")),
            app_server_process_generation: generation,
            plan_fingerprint: Digest::of_text("plan"),
            driver_compatibility: compatibility(),
            session: session(environment),
        }
    }

    fn lifecycle_profile_for(
        project: &str,
        environment: &str,
        generation: u64,
    ) -> HubLifecycleProfile {
        HubLifecycleProfile {
            project_id: id(project),
            runtime_id: id("local-runtime"),
            profile_id: id(format!("profile-{project}-{environment}")),
            profile_generation: generation,
            environment_id: id(environment),
            plan_fingerprint: if generation == 1 {
                Digest::of_text("plan")
            } else {
                Digest::of_text(&format!("plan-{generation}"))
            },
            resource_set_fingerprint: Digest::of_text(&format!("resources-{generation}")),
            environment_credential_ref: id(format!("credential-{environment}")),
        }
    }

    fn lifecycle_profile(project: &str, generation: u64) -> HubLifecycleProfile {
        lifecycle_profile_for(project, &format!("environment-{project}"), generation)
    }

    fn lifecycle_job(action: HubLifecycleAction) -> HubLifecycleJob {
        let mut job = HubLifecycleJob {
            job_id: id("lifecycle-job-1"),
            project_id: id("p1"),
            provider_thread_id: id("provider-thread-1"),
            content_digest: Digest::of_text("restart"),
            action,
            runtime_id: id("local-runtime"),
            environment_id: id("environment-p1"),
            profile_id: id("profile-p1-environment-p1"),
            profile_generation: 1,
            expected_environment_generation: 1,
            expected_app_server_process_generation: 1,
            controller_capability_running: true,
            controller_capability_revision: Digest::of_text("pending-capability"),
            controller_cycles: 0,
            controller_outcome_unknown: false,
            result: None,
            delivery_attempts: 0,
            delivery_unknown: false,
            provider_message_id: None,
        };
        job.controller_capability_revision = lifecycle_capability_revision(&job).unwrap();
        job
    }

    fn controller_receipt(
        job: &HubLifecycleJob,
        outcome: RuntimeControllerOutcome,
        environment_generation: u64,
        app_server_process_generation: u64,
    ) -> RuntimeControllerReceipt {
        let request = job.mutation_request().unwrap();
        RuntimeControllerReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: request.idempotency_key,
            outcome,
            runtime_id: request.runtime_id,
            project_id: request.project_id,
            environment_id: request.environment_id,
            environment_generation: Some(environment_generation),
            app_server_process_generation: Some(app_server_process_generation),
            running: Some(outcome != RuntimeControllerOutcome::StoppedRetained),
            retained_workspace: Some(true),
            retained_codex_home: Some(true),
            ownership_fingerprint: Some(Digest::of_text("owned-environment")),
            error_code: None,
            retryable: None,
        }
    }

    fn controller_failure_receipt(
        job: &HubLifecycleJob,
        outcome: RuntimeControllerOutcome,
        retryable: bool,
    ) -> RuntimeControllerReceipt {
        assert!(matches!(
            outcome,
            RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain
        ));
        let request = job.mutation_request().unwrap();
        RuntimeControllerReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: request.idempotency_key,
            outcome,
            runtime_id: request.runtime_id,
            project_id: request.project_id,
            environment_id: request.environment_id,
            environment_generation: request.expected_environment_generation,
            app_server_process_generation: None,
            running: None,
            retained_workspace: None,
            retained_codex_home: None,
            ownership_fingerprint: None,
            error_code: Some(if outcome == RuntimeControllerOutcome::Uncertain {
                spacesuit_core::runtime_control::RuntimeControllerErrorCode::Uncertain
            } else {
                spacesuit_core::runtime_control::RuntimeControllerErrorCode::Runtime
            }),
            retryable: Some(retryable),
        }
    }

    fn lifecycle_state() -> HubState {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        state.register_project(project("p1")).unwrap();
        state
            .bind_environment(None, environment("p1", "environment-p1", 1))
            .unwrap();
        state
            .set_default_environment(&id("p1"), &id("environment-p1"))
            .unwrap();
        state
            .register_lifecycle_profile(None, lifecycle_profile("p1", 1))
            .unwrap();
        state
    }

    fn reservation(name: &str, project: &str, environment: &str) -> HubProviderAttachment {
        HubProviderAttachment {
            provider_attachment_id: id(name),
            project_id: id(project),
            environment_id: id(environment),
            provider_registration_id: id("provider-1"),
            conversation_id: id(format!("channel-{project}")),
            provider_thread_id: id(format!("provider-thread-{name}")),
            principal_id: id("owner"),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: 1,
            },
        }
    }

    fn populated() -> HubState {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        for project_id in ["p1", "p2"] {
            state.register_project(project(project_id)).unwrap();
            let environment_id = format!("environment-{project_id}");
            state
                .bind_environment(None, environment(project_id, &environment_id, 1))
                .unwrap();
            state
                .set_default_environment(&id(project_id), &id(&environment_id))
                .unwrap();
            for number in 1..=3 {
                state
                    .bind_thread(
                        id(project_id),
                        id(&environment_id),
                        id(format!("thread-{project_id}-{number}")),
                        id(format!("driver-{project_id}-{number}")),
                        None,
                        1,
                        1,
                        RadioFence::new(1).unwrap(),
                    )
                    .unwrap();
            }
        }
        for (name, project_id) in [("a1", "p1"), ("a2", "p2")] {
            state
                .reserve_provider_attachment(reservation(
                    name,
                    project_id,
                    &format!("environment-{project_id}"),
                ))
                .unwrap();
            state
                .finalize_provider_attachment(&id(name), &id(format!("thread-{project_id}-1")), 1)
                .unwrap();
        }
        state
    }

    #[test]
    fn two_projects_and_six_threads_never_cross_routes() {
        let mut state = populated();
        assert_eq!(
            state
                .project_for_channel(&id("provider-1"), &id("channel-p1"), &id("owner"))
                .unwrap()
                .project_id,
            id("p1")
        );
        assert_eq!(
            state
                .project_for_channel(&id("provider-1"), &id("channel-p2"), &id("owner"))
                .unwrap()
                .project_id,
            id("p2")
        );
        assert_eq!(
            state
                .project_for_channel(&id("provider-1"), &id("channel-p1"), &id("intruder"))
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        let mut crossing = reservation("bad", "p2", "environment-p2");
        crossing.conversation_id = id("channel-p1");
        assert_eq!(
            state
                .reserve_provider_attachment(crossing)
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        let mut duplicate = reservation("other", "p1", "environment-p1");
        duplicate.provider_thread_id = id("provider-thread-a1");
        assert_eq!(
            state
                .reserve_provider_attachment(duplicate)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
    }

    #[test]
    fn lifecycle_redelivery_and_controller_cycles_are_durable_and_bounded() {
        let mut state = lifecycle_state();
        let ingress = lifecycle_job(HubLifecycleAction::Restart);
        assert!(state.accept_lifecycle_job(ingress.clone()).unwrap());
        assert_eq!(
            state
                .record_lifecycle_controller_cycle(&ingress.job_id)
                .unwrap(),
            1
        );
        assert!(!state.accept_lifecycle_job(ingress.clone()).unwrap());
        assert_eq!(
            state
                .lifecycle_job(&ingress.job_id)
                .unwrap()
                .controller_cycles,
            1
        );
        let request = state
            .lifecycle_job(&ingress.job_id)
            .unwrap()
            .mutation_request()
            .unwrap();
        assert_eq!(request.expected_environment_generation, Some(1));
        assert_eq!(
            request.operation,
            RuntimeControllerOperation::RestartEnvironment
        );
        assert_eq!(
            state
                .record_lifecycle_controller_cycle(&ingress.job_id)
                .unwrap(),
            2
        );
        assert_eq!(
            state
                .record_lifecycle_controller_cycle(&ingress.job_id)
                .unwrap(),
            3
        );
        assert!(
            state
                .record_lifecycle_controller_cycle(&ingress.job_id)
                .is_err()
        );
        state
            .complete_lifecycle_controller(
                &ingress.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Unavailable,
                },
            )
            .unwrap();
        assert!(!state.accept_lifecycle_job(ingress).unwrap());
        assert_eq!(
            state
                .lifecycle_job(&id("lifecycle-job-1"))
                .unwrap()
                .controller_cycles,
            3
        );
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn lifecycle_quiescence_fence_precedes_the_controller_cycle() {
        let mut state = lifecycle_state();
        assert!(
            state
                .accept_lifecycle_job(lifecycle_job(HubLifecycleAction::Stop))
                .unwrap()
        );
        assert!(state.environment_ready(&id("environment-p1")));
        assert!(HubState::restore(&state.bytes().unwrap()).is_ok());

        state
            .fence_lifecycle_environment(&id("lifecycle-job-1"))
            .unwrap();
        let fenced = state.lifecycle_job(&id("lifecycle-job-1")).unwrap();
        assert_eq!(fenced.controller_cycles, 0);
        assert!(!fenced.controller_outcome_unknown);
        assert!(!state.environment_ready(&id("environment-p1")));
        assert!(HubState::restore(&state.bytes().unwrap()).is_ok());

        state
            .record_lifecycle_controller_cycle(&id("lifecycle-job-1"))
            .unwrap();
        let dispatched = state.lifecycle_job(&id("lifecycle-job-1")).unwrap();
        assert_eq!(dispatched.controller_cycles, 1);
        assert!(dispatched.controller_outcome_unknown);
        assert!(!state.environment_ready(&id("environment-p1")));

        let mut crossed: serde_json::Value =
            serde_json::from_slice(&state.bytes().unwrap()).unwrap();
        crossed["lifecycleJobs"][0]["runtimeId"] = serde_json::json!("other-runtime");
        assert_eq!(
            HubState::restore(&serde_json::to_vec(&crossed).unwrap())
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
    }

    #[test]
    fn lifecycle_acceptance_authenticates_the_exact_controller_capability_revision() {
        let mut state = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        assert_eq!(
            job.controller_capability_revision,
            lifecycle_capability_revision(&job).unwrap()
        );

        let mut crossed_profile = job.clone();
        crossed_profile.job_id = id("crossed-profile-job");
        crossed_profile.profile_id = id("other-profile");
        assert_eq!(
            state
                .accept_lifecycle_job(crossed_profile)
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );

        let mut crossed_revision = job.clone();
        crossed_revision.job_id = id("crossed-revision-job");
        crossed_revision.controller_capability_revision = Digest::of_text("crossed-capability");
        assert_eq!(
            state
                .accept_lifecycle_job(crossed_revision)
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );

        state.accept_lifecycle_job(job).unwrap();
        let mut crossed_durable: serde_json::Value =
            serde_json::from_slice(&state.bytes().unwrap()).unwrap();
        crossed_durable["lifecycleJobs"][0]["expectedAppServerProcessGeneration"] =
            serde_json::json!(2);
        assert_eq!(
            HubState::restore(&serde_json::to_vec(&crossed_durable).unwrap())
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
    }

    #[test]
    fn proven_no_mutation_reopens_a_pending_job_without_losing_its_cycle() {
        let mut not_sent = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        not_sent.accept_lifecycle_job(job.clone()).unwrap();
        assert_eq!(
            not_sent
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap(),
            1
        );
        assert!(!not_sent.environment_ready(&job.environment_id));
        not_sent
            .reopen_lifecycle_for_retry(
                &job.job_id,
                HubLifecycleRetryProof::ClientNotSent(
                    RuntimeControllerClientErrorCode::Unavailable,
                ),
            )
            .unwrap();
        let pending = not_sent.lifecycle_job(&job.job_id).unwrap();
        assert_eq!(pending.controller_cycles, 1);
        assert!(!pending.controller_outcome_unknown);
        assert!(pending.result.is_none());
        assert!(not_sent.environment_ready(&job.environment_id));
        assert_eq!(
            HubState::restore(&not_sent.bytes().unwrap()).unwrap(),
            not_sent
        );
        assert_eq!(
            not_sent
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap(),
            2
        );

        let mut failed = lifecycle_state();
        failed.accept_lifecycle_job(job.clone()).unwrap();
        failed
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let receipt = controller_failure_receipt(
            failed.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Failed,
            true,
        );
        failed
            .reopen_lifecycle_for_retry(
                &job.job_id,
                HubLifecycleRetryProof::ControllerFailed(&receipt),
            )
            .unwrap();
        assert!(failed.environment_ready(&job.environment_id));
        assert_eq!(
            failed.lifecycle_job(&job.job_id).unwrap().controller_cycles,
            1
        );
        assert!(failed.lifecycle_job(&job.job_id).unwrap().result.is_none());
    }

    #[test]
    fn stop_retry_proofs_keep_the_route_fenced_through_the_final_cycle() {
        for controller_failed in [false, true] {
            let mut state = lifecycle_state();
            let job = lifecycle_job(HubLifecycleAction::Stop);
            state.accept_lifecycle_job(job.clone()).unwrap();
            state.fence_lifecycle_environment(&job.job_id).unwrap();

            for cycle in 1..=MAX_HUB_LIFECYCLE_CYCLES {
                assert_eq!(
                    state
                        .record_lifecycle_controller_cycle(&job.job_id)
                        .unwrap(),
                    cycle
                );
                let receipt = controller_failure_receipt(
                    state.lifecycle_job(&job.job_id).unwrap(),
                    RuntimeControllerOutcome::Failed,
                    true,
                );
                let proof = if controller_failed {
                    HubLifecycleRetryProof::ControllerFailed(&receipt)
                } else {
                    HubLifecycleRetryProof::ClientNotSent(
                        RuntimeControllerClientErrorCode::Unavailable,
                    )
                };
                state
                    .reopen_lifecycle_for_retry(&job.job_id, proof)
                    .unwrap();

                let stored = state.lifecycle_job(&job.job_id).unwrap();
                assert_eq!(stored.controller_cycles, cycle);
                assert!(!stored.controller_outcome_unknown);
                assert!(!state.environment_ready(&job.environment_id));
                if cycle < MAX_HUB_LIFECYCLE_CYCLES {
                    assert!(stored.result.is_none());
                } else if controller_failed {
                    assert_eq!(
                        stored.result,
                        Some(HubLifecycleResult::Controller {
                            receipt: Box::new(receipt.clone()),
                            recovery_complete: false,
                        })
                    );
                } else {
                    assert_eq!(
                        stored.result,
                        Some(HubLifecycleResult::ClientFailure {
                            failure: RuntimeControllerClientErrorCode::Unavailable,
                        })
                    );
                }
                let once = state.bytes().unwrap();
                state
                    .reopen_lifecycle_for_retry(&job.job_id, proof)
                    .unwrap();
                assert_eq!(state.bytes().unwrap(), once);
                assert_eq!(HubState::restore(&once).unwrap(), state);
            }
            let exhausted = state.bytes().unwrap();
            assert_eq!(
                state
                    .record_lifecycle_controller_cycle(&job.job_id)
                    .unwrap(),
                MAX_HUB_LIFECYCLE_CYCLES
            );
            assert_eq!(state.bytes().unwrap(), exhausted);
        }
    }

    #[test]
    fn unknown_client_or_controller_outcome_remains_durably_fenced() {
        let mut client_unknown = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        client_unknown.accept_lifecycle_job(job.clone()).unwrap();
        client_unknown
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let before = client_unknown.bytes().unwrap();
        assert_eq!(
            client_unknown
                .reopen_lifecycle_for_retry(
                    &job.job_id,
                    HubLifecycleRetryProof::ClientNotSent(
                        RuntimeControllerClientErrorCode::OutcomeUnknown,
                    ),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(client_unknown.bytes().unwrap(), before);
        client_unknown
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        assert!(!client_unknown.environment_ready(&job.environment_id));
        assert!(
            client_unknown
                .lifecycle_job(&job.job_id)
                .unwrap()
                .controller_outcome_unknown
        );

        let mut controller_uncertain = lifecycle_state();
        controller_uncertain
            .accept_lifecycle_job(job.clone())
            .unwrap();
        controller_uncertain
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let receipt = controller_failure_receipt(
            controller_uncertain.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Uncertain,
            true,
        );
        controller_uncertain
            .apply_lifecycle_receipt(&job.job_id, receipt)
            .unwrap();
        assert!(!controller_uncertain.environment_ready(&job.environment_id));
        assert!(
            controller_uncertain
                .lifecycle_job(&job.job_id)
                .unwrap()
                .controller_outcome_unknown
        );
        assert_eq!(
            HubState::restore(&controller_uncertain.bytes().unwrap()).unwrap(),
            controller_uncertain
        );
    }

    #[test]
    fn forward_local_registration_supersedes_only_a_delivered_unknown_outcome() {
        let job = lifecycle_job(HubLifecycleAction::Restart);
        let mut recovered = lifecycle_state();
        recovered.accept_lifecycle_job(job.clone()).unwrap();
        recovered
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        recovered
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        recovered
            .record_lifecycle_delivery_attempt(&job.job_id, true)
            .unwrap();
        recovered
            .complete_lifecycle_delivery(&job.job_id, id("provider-message-1"))
            .unwrap();
        let retained_job = recovered.lifecycle_job(&job.job_id).unwrap().clone();

        recovered
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        assert!(recovered.environment_ready(&job.environment_id));
        assert_eq!(recovered.lifecycle_job(&job.job_id), Some(&retained_job));
        assert_eq!(
            HubState::restore(&recovered.bytes().unwrap()).unwrap(),
            recovered
        );

        let mut same_generation = lifecycle_state();
        same_generation.accept_lifecycle_job(job.clone()).unwrap();
        same_generation
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        same_generation
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        same_generation
            .record_lifecycle_delivery_attempt(&job.job_id, true)
            .unwrap();
        same_generation
            .complete_lifecycle_delivery(&job.job_id, id("provider-message-1"))
            .unwrap();
        let same_generation_bytes = same_generation.bytes().unwrap();
        let mut changed_plan_only = environment("p1", "environment-p1", 2);
        changed_plan_only.environment_generation = 1;
        changed_plan_only.app_server_process_generation = 1;
        changed_plan_only.plan_fingerprint = Digest::of_text("changed-plan");
        assert_eq!(
            same_generation
                .bind_environment(Some(1), changed_plan_only)
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
        assert_eq!(same_generation.bytes().unwrap(), same_generation_bytes);
        assert!(!same_generation.environment_ready(&job.environment_id));

        let mut undelivered = lifecycle_state();
        undelivered.accept_lifecycle_job(job.clone()).unwrap();
        undelivered
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        undelivered
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        assert_eq!(
            undelivered
                .bind_environment(Some(1), environment("p1", "environment-p1", 2))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert!(!undelivered.environment_ready(&job.environment_id));
    }

    #[test]
    fn lifecycle_admission_serializes_mutation_and_recovery_per_environment() {
        let mut state = lifecycle_state();
        let first = lifecycle_job(HubLifecycleAction::Restart);
        let mut second = lifecycle_job(HubLifecycleAction::Restart);
        second.job_id = id("lifecycle-job-2");
        second.provider_thread_id = id("provider-thread-2");
        second.content_digest = Digest::of_text("restart-again");

        state.accept_lifecycle_job(first.clone()).unwrap();
        assert_eq!(
            state.accept_lifecycle_job(second.clone()).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        state
            .record_lifecycle_controller_cycle(&first.job_id)
            .unwrap();
        let durable = state.lifecycle_job(&first.job_id).unwrap().clone();
        state
            .apply_lifecycle_receipt(
                &first.job_id,
                controller_receipt(&durable, RuntimeControllerOutcome::Restarted, 2, 2),
            )
            .unwrap();
        assert_eq!(
            state.accept_lifecycle_job(second.clone()).unwrap_err().code,
            RadioErrorCode::Conflict
        );

        state.complete_lifecycle_recovery(&first.job_id).unwrap();
        assert_eq!(
            state.accept_lifecycle_job(second.clone()).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        state
            .record_lifecycle_delivery_attempt(&first.job_id, true)
            .unwrap();
        state
            .complete_lifecycle_delivery(&first.job_id, id("lifecycle-message-1"))
            .unwrap();
        assert_eq!(
            state.accept_lifecycle_job(second.clone()).unwrap_err().code,
            RadioErrorCode::Authority
        );
        second.expected_environment_generation = 2;
        second.expected_app_server_process_generation = 2;
        second.controller_capability_revision = lifecycle_capability_revision(&second).unwrap();
        assert!(state.accept_lifecycle_job(second).unwrap());
    }

    #[test]
    fn delivered_stop_allows_a_restart_from_the_stopped_capability() {
        let mut state = lifecycle_state();
        let stop = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(stop.clone()).unwrap();
        state
            .record_lifecycle_controller_cycle(&stop.job_id)
            .unwrap();
        let durable = state.lifecycle_job(&stop.job_id).unwrap().clone();
        state
            .apply_lifecycle_receipt(
                &stop.job_id,
                controller_receipt(&durable, RuntimeControllerOutcome::StoppedRetained, 1, 1),
            )
            .unwrap();
        state
            .record_lifecycle_delivery_attempt(&stop.job_id, true)
            .unwrap();
        state
            .complete_lifecycle_delivery(&stop.job_id, id("lifecycle-stop-message"))
            .unwrap();

        let mut restart = lifecycle_job(HubLifecycleAction::Restart);
        restart.job_id = id("lifecycle-job-restart-after-stop");
        restart.provider_thread_id = id("provider-thread-restart-after-stop");
        restart.content_digest = Digest::of_text("restart-after-stop");
        restart.controller_capability_running = false;
        restart.controller_capability_revision = lifecycle_capability_revision(&restart).unwrap();

        assert!(state.accept_lifecycle_job(restart).unwrap());
    }

    #[test]
    fn precompute_stop_rejection_preserves_its_fence_and_is_idempotent() {
        let mut state = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(job.clone()).unwrap();
        state.fence_lifecycle_environment(&job.job_id).unwrap();
        let result = HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::Rejected,
        };

        state
            .complete_lifecycle_controller(&job.job_id, result.clone())
            .unwrap();

        assert!(!state.environment_ready(&job.environment_id));
        let stored = state.lifecycle_job(&job.job_id).unwrap();
        assert_eq!(stored.controller_cycles, 0);
        assert!(!stored.controller_outcome_unknown);
        assert_eq!(stored.result, Some(result.clone()));
        let once = state.bytes().unwrap();
        state
            .complete_lifecycle_controller(&job.job_id, result)
            .unwrap();
        assert_eq!(state.bytes().unwrap(), once);
        assert_eq!(HubState::restore(&once).unwrap(), state);
    }

    #[test]
    fn known_stop_failures_keep_the_fence_and_allow_a_fresh_stop_after_delivery() {
        for controller_failed in [false, true] {
            let mut state = lifecycle_state();
            let job = lifecycle_job(HubLifecycleAction::Stop);
            state.accept_lifecycle_job(job.clone()).unwrap();
            state
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap();
            if controller_failed {
                let receipt = controller_failure_receipt(
                    state.lifecycle_job(&job.job_id).unwrap(),
                    RuntimeControllerOutcome::Failed,
                    false,
                );
                state.apply_lifecycle_receipt(&job.job_id, receipt).unwrap();
            } else {
                state
                    .complete_lifecycle_controller(
                        &job.job_id,
                        HubLifecycleResult::ClientFailure {
                            failure: RuntimeControllerClientErrorCode::Rejected,
                        },
                    )
                    .unwrap();
            }
            assert!(!state.environment_ready(&job.environment_id));
            assert!(
                !state
                    .lifecycle_job(&job.job_id)
                    .unwrap()
                    .controller_outcome_unknown
            );
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);

            let mut fresh = lifecycle_job(HubLifecycleAction::Stop);
            fresh.job_id = id("fresh-stop-job");
            fresh.provider_thread_id = id("fresh-stop-provider-thread");
            fresh.content_digest = Digest::of_text("fresh-stop");
            assert_eq!(
                state.accept_lifecycle_job(fresh.clone()).unwrap_err().code,
                RadioErrorCode::Conflict
            );
            state
                .record_lifecycle_delivery_attempt(&job.job_id, true)
                .unwrap();
            state
                .complete_lifecycle_delivery(&job.job_id, id("failed-stop-message"))
                .unwrap();

            let mut crossed = fresh.clone();
            crossed.controller_capability_revision = Digest::of_text("crossed-capability");
            assert_eq!(
                state.accept_lifecycle_job(crossed).unwrap_err().code,
                RadioErrorCode::Authority
            );
            assert!(state.accept_lifecycle_job(fresh).unwrap());
            assert!(!state.environment_ready(&job.environment_id));
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        }
    }

    #[test]
    fn unavailable_route_without_a_known_failed_stop_does_not_grant_stop_admission() {
        let mut generic = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Stop);
        generic
            .mark_environment_unavailable(&job.project_id, &job.environment_id, 1)
            .unwrap();
        assert_eq!(
            generic.accept_lifecycle_job(job.clone()).unwrap_err().code,
            RadioErrorCode::Authority
        );

        let mut unknown = lifecycle_state();
        unknown.accept_lifecycle_job(job.clone()).unwrap();
        unknown
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        unknown
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        unknown
            .record_lifecycle_delivery_attempt(&job.job_id, true)
            .unwrap();
        unknown
            .complete_lifecycle_delivery(&job.job_id, id("unknown-stop-message"))
            .unwrap();
        let mut fresh = job;
        fresh.job_id = id("fresh-stop-after-unknown");
        fresh.provider_thread_id = id("fresh-stop-provider-thread");
        fresh.content_digest = Digest::of_text("fresh-stop");
        let before = unknown.bytes().unwrap();
        assert_eq!(
            unknown.accept_lifecycle_job(fresh).unwrap_err().code,
            RadioErrorCode::Authority
        );
        assert_eq!(unknown.bytes().unwrap(), before);
    }

    #[test]
    fn lifecycle_restart_atomically_rebases_routes_then_opens_after_recovery() {
        let mut state = populated();
        state
            .register_lifecycle_profile(None, lifecycle_profile("p1", 1))
            .unwrap();
        state
            .reserve_provider_attachment(reservation("reserved", "p1", "environment-p1"))
            .unwrap();
        let before_thread = state.thread(&id("thread-p1-1")).unwrap().clone();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        state.accept_lifecycle_job(job.clone()).unwrap();
        state
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let durable_job = state.lifecycle_job(&job.job_id).unwrap().clone();
        let receipt = controller_receipt(&durable_job, RuntimeControllerOutcome::Restarted, 2, 2);

        state
            .apply_lifecycle_receipt(&job.job_id, receipt.clone())
            .unwrap();

        let environment = state.environment(&id("environment-p1")).unwrap();
        assert_eq!(environment.route_generation, 2);
        assert_eq!(environment.environment_generation, 2);
        assert_eq!(environment.app_server_process_generation, 2);
        assert!(!state.environment_ready(&id("environment-p1")));
        let thread = state.thread(&id("thread-p1-1")).unwrap();
        assert_eq!(thread.codex_thread_id, before_thread.codex_thread_id);
        assert_eq!(thread.environment_route_generation, 2);
        assert_eq!(thread.route_generation, 2);
        assert_eq!(thread.thread_generation, before_thread.thread_generation);
        assert_eq!(thread.radio_fence, before_thread.radio_fence);
        assert!(matches!(
            state.provider_attachment(&id("reserved")).unwrap().target,
            HubAttachmentTarget::Reserved {
                environment_route_generation: 2
            }
        ));
        assert!(matches!(
            &state.lifecycle_job(&job.job_id).unwrap().result,
            Some(HubLifecycleResult::Controller {
                receipt: stored,
                recovery_complete: false,
            }) if stored.as_ref() == &receipt && stored.outcome == RuntimeControllerOutcome::Restarted
        ));
        assert!(state.lifecycle_job(&job.job_id).unwrap().recovery_pending());
        assert!(
            !state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_pending()
        );
        assert!(
            !state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_terminal()
        );

        state.complete_lifecycle_recovery(&job.job_id).unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
        assert!(!state.lifecycle_job(&job.job_id).unwrap().recovery_pending());
        assert!(
            state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_pending()
        );
        assert!(matches!(
            &state.lifecycle_job(&job.job_id).unwrap().result,
            Some(HubLifecycleResult::Controller {
                recovery_complete: true,
                ..
            })
        ));
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn stale_and_crossed_lifecycle_receipts_leave_state_bytes_unchanged() {
        let mut crossed = populated();
        crossed
            .register_lifecycle_profile(None, lifecycle_profile("p1", 1))
            .unwrap();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        crossed.accept_lifecycle_job(job.clone()).unwrap();
        crossed
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let mut wrong_identity = controller_receipt(
            crossed.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Restarted,
            2,
            2,
        );
        wrong_identity.idempotency_key = HostControlId::new("crossed-receipt").unwrap();
        let before_crossed = crossed.bytes().unwrap();
        assert_eq!(
            crossed
                .apply_lifecycle_receipt(&job.job_id, wrong_identity)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(crossed.bytes().unwrap(), before_crossed);

        let valid_but_stale = controller_receipt(
            crossed.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Restarted,
            2,
            1,
        );
        let before_stale = crossed.bytes().unwrap();
        assert_eq!(
            crossed
                .apply_lifecycle_receipt(&job.job_id, valid_but_stale)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(crossed.bytes().unwrap(), before_stale);
    }

    #[test]
    fn forward_environment_bind_uses_the_same_dependent_route_cascade() {
        let mut state = populated();
        state
            .reserve_provider_attachment(reservation("reserved", "p1", "environment-p1"))
            .unwrap();

        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();

        assert_eq!(
            state
                .thread(&id("thread-p1-1"))
                .unwrap()
                .environment_route_generation,
            2
        );
        assert_eq!(
            state.thread(&id("thread-p1-1")).unwrap().route_generation,
            2
        );
        assert!(matches!(
            state.provider_attachment(&id("reserved")).unwrap().target,
            HubAttachmentTarget::Reserved {
                environment_route_generation: 2
            }
        ));
    }

    #[test]
    fn permanent_lifecycle_presentation_failure_is_terminal_and_collectable() {
        let mut state = lifecycle_state();
        let ingress = lifecycle_job(HubLifecycleAction::Restart);
        state.accept_lifecycle_job(ingress.clone()).unwrap();
        state
            .complete_lifecycle_controller(
                &ingress.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Unavailable,
                },
            )
            .unwrap();
        state
            .record_lifecycle_delivery_attempt(&ingress.job_id, true)
            .unwrap();
        state.fail_lifecycle_delivery(&ingress.job_id).unwrap();
        assert!(
            state
                .lifecycle_job(&ingress.job_id)
                .unwrap()
                .presentation_terminal()
        );
        assert!(!state.accept_lifecycle_job(ingress).unwrap());
        state
            .projects
            .get_mut(&id("p1"))
            .unwrap()
            .default_environment_id = None;
        state.environments.remove(&id("environment-p1"));
        state.unavailable_environments.remove(&id("environment-p1"));
        state.detach_project(&id("p1")).unwrap();
        assert!(state.lifecycle_job(&id("lifecycle-job-1")).is_none());
    }

    #[test]
    fn forward_local_registration_reopens_an_unavailable_environment() {
        let mut state = lifecycle_state();
        state
            .set_environment_ready(&id("p1"), &id("environment-p1"), false)
            .unwrap();
        assert!(!state.environment_ready(&id("environment-p1")));
        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
    }

    #[test]
    fn exact_local_registration_revalidates_without_advancing_route_fences() {
        let mut state = populated();
        let route = state.environment(&id("environment-p1")).unwrap().clone();
        state
            .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
            .unwrap();
        let threads = state.threads.clone();
        let attachments = state.attachments.clone();

        state.bind_environment(Some(1), route.clone()).unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
        assert_eq!(state.environment(&id("environment-p1")), Some(&route));
        assert_eq!(state.threads, threads);
        assert_eq!(state.attachments, attachments);

        let unchanged = state.clone();
        state.bind_environment(Some(1), route).unwrap();
        assert_eq!(state, unchanged);
    }

    #[test]
    fn cleanup_pending_environment_cannot_be_rebound() {
        let mut state = lifecycle_state();
        let route = state.environment(&id("environment-p1")).unwrap().clone();
        state
            .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
            .unwrap();
        state
            .begin_environment_cleanup(
                &id("p1"),
                &id("environment-p1"),
                1,
                &id("credential-environment-p1"),
            )
            .unwrap();
        let fenced = state.clone();

        assert_eq!(
            state.bind_environment(Some(1), route).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(
            state
                .bind_environment(Some(1), environment("p1", "environment-p1", 2))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        let mut job = lifecycle_job(HubLifecycleAction::Restart);
        job.controller_capability_running = false;
        job.controller_capability_revision = lifecycle_capability_revision(&job).unwrap();
        assert_eq!(
            state.accept_lifecycle_job(job).unwrap_err().code,
            RadioErrorCode::Authority
        );
        assert_eq!(state, fenced);
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn completed_stop_does_not_wait_for_slack_before_local_revalidation() {
        let mut state = lifecycle_state();
        let route = state.environment(&id("environment-p1")).unwrap().clone();
        let job = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(job.clone()).unwrap();
        state
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let receipt = controller_receipt(
            state.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::StoppedRetained,
            1,
            1,
        );
        state.apply_lifecycle_receipt(&job.job_id, receipt).unwrap();
        assert!(
            state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_pending()
        );
        assert!(!state.environment_ready(&route.environment_id));

        state
            .bind_environment(Some(route.route_generation), route.clone())
            .unwrap();

        assert!(state.environment_ready(&route.environment_id));
        assert!(
            state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_pending()
        );
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    // TC-ACC-HOST-CONTROL-001; TC-CON-HOST-CONTROL-001
    fn every_terminal_controller_result_permits_later_owned_environment_cleanup() {
        let cases = [
            (
                HubLifecycleAction::Stop,
                RuntimeControllerOutcome::StoppedRetained,
            ),
            (
                HubLifecycleAction::Restart,
                RuntimeControllerOutcome::Restarted,
            ),
            (HubLifecycleAction::Stop, RuntimeControllerOutcome::Failed),
            (
                HubLifecycleAction::Restart,
                RuntimeControllerOutcome::Uncertain,
            ),
        ];

        for (index, (action, outcome)) in cases.into_iter().enumerate() {
            let mut state = lifecycle_state();
            let mut job = lifecycle_job(action);
            job.job_id = id(format!("lifecycle-job-{index}"));
            state.accept_lifecycle_job(job.clone()).unwrap();
            state
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap();
            let durable = state.lifecycle_job(&job.job_id).unwrap().clone();
            let receipt = match outcome {
                RuntimeControllerOutcome::StoppedRetained => {
                    controller_receipt(&durable, outcome, 1, 1)
                }
                RuntimeControllerOutcome::Restarted => controller_receipt(&durable, outcome, 2, 2),
                RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain => {
                    controller_failure_receipt(&durable, outcome, false)
                }
                RuntimeControllerOutcome::Observed => unreachable!("not a lifecycle result"),
            };
            state.apply_lifecycle_receipt(&job.job_id, receipt).unwrap();
            if outcome == RuntimeControllerOutcome::Restarted {
                state.complete_lifecycle_recovery(&job.job_id).unwrap();
            }
            state
                .record_lifecycle_delivery_attempt(&job.job_id, true)
                .unwrap();
            state
                .complete_lifecycle_delivery(&job.job_id, id(format!("lifecycle-result-{index}")))
                .unwrap();
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);

            let route_generation = state
                .environment(&job.environment_id)
                .unwrap()
                .route_generation;
            let was_ready = state.environment_ready(&job.environment_id);
            assert_eq!(
                state
                    .mark_environment_unavailable(
                        &job.project_id,
                        &job.environment_id,
                        route_generation,
                    )
                    .unwrap(),
                was_ready
            );
            assert!(
                state
                    .begin_environment_cleanup(
                        &job.project_id,
                        &job.environment_id,
                        route_generation,
                        &id("credential-environment-p1"),
                    )
                    .unwrap()
            );
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
            assert_eq!(
                state
                    .unregister_environment(
                        &job.project_id,
                        &job.environment_id,
                        Some(route_generation),
                        &id("credential-environment-p1"),
                    )
                    .unwrap(),
                Some(id("credential-environment-p1"))
            );
            assert!(state.environment(&job.environment_id).is_none());
            assert!(state.lifecycle_job(&job.job_id).is_none());
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        }
    }

    #[test]
    fn environment_unavailable_transition_is_idempotent_generation_fenced_and_isolated() {
        let mut state = populated();
        let before = state.clone();
        assert_eq!(
            state
                .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 2)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before);
        assert_eq!(
            state
                .mark_environment_unavailable(&id("p2"), &id("environment-p1"), 1)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before);

        assert!(
            state
                .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
                .unwrap()
        );
        assert!(
            !state
                .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
                .unwrap()
        );
        assert!(!state.environment_ready(&id("environment-p1")));
        assert!(state.environment_ready(&id("environment-p2")));

        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
    }

    #[test]
    fn environment_unregister_cascades_only_environment_owned_state() {
        let mut state = populated();
        state
            .register_lifecycle_profile(None, lifecycle_profile("p1", 1))
            .unwrap();
        state
            .register_lifecycle_profile(None, lifecycle_profile("p2", 1))
            .unwrap();

        let p1_job = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(p1_job.clone()).unwrap();
        let mut p2_job = p1_job.clone();
        p2_job.job_id = id("lifecycle-job-2");
        p2_job.project_id = id("p2");
        p2_job.provider_thread_id = id("provider-thread-a2");
        p2_job.content_digest = Digest::of_text("stop-p2");
        p2_job.environment_id = id("environment-p2");
        p2_job.profile_id = id("profile-p2-environment-p2");
        p2_job.controller_capability_revision = lifecycle_capability_revision(&p2_job).unwrap();
        state.accept_lifecycle_job(p2_job.clone()).unwrap();

        for (presentation_id, attachment_id) in [("out-p1", "a1"), ("out-p2", "a2")] {
            state
                .queue_outbound(HubOutboxMetadata {
                    presentation_id: id(presentation_id),
                    provider_attachment_id: id(attachment_id),
                    environment_route_generation: 1,
                    thread_route_generation: 1,
                    delivery_attempts: 0,
                    delivery_unknown: false,
                })
                .unwrap();
        }
        for project_id in ["p1", "p2"] {
            state
                .remember_event(
                    &id("provider-1"),
                    &id(format!("channel-{project_id}")),
                    id(format!("event-{project_id}")),
                    Digest::of_text(project_id),
                )
                .unwrap();
        }

        let provider = state.provider(&id("provider-1")).unwrap().clone();
        let p2_project = state.project(&id("p2")).unwrap().clone();
        let p2_environment = state.environment(&id("environment-p2")).unwrap().clone();
        let p2_profile = state
            .lifecycle_profile(&id("p2"), &id("environment-p2"))
            .unwrap()
            .clone();
        let event_dedup = state.event_dedup.clone();
        let before_stale = state.clone();
        assert_eq!(
            state
                .unregister_environment(
                    &id("p2"),
                    &id("environment-p1"),
                    Some(1),
                    &id("credential-environment-p1"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before_stale);
        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-p1"),
                    Some(2),
                    &id("credential-environment-p1"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before_stale);

        state.fence_lifecycle_environment(&p1_job.job_id).unwrap();
        state
            .record_lifecycle_controller_cycle(&p1_job.job_id)
            .unwrap();
        let receipt = controller_receipt(
            state.lifecycle_job(&p1_job.job_id).unwrap(),
            RuntimeControllerOutcome::StoppedRetained,
            1,
            1,
        );
        state
            .apply_lifecycle_receipt(&p1_job.job_id, receipt)
            .unwrap();
        state
            .begin_environment_cleanup(
                &id("p1"),
                &id("environment-p1"),
                1,
                &id("credential-environment-p1"),
            )
            .unwrap();
        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-p1"),
                    Some(1),
                    &id("credential-environment-p1"),
                )
                .unwrap(),
            Some(id("credential-environment-p1"))
        );
        assert_eq!(state.provider(&id("provider-1")), Some(&provider));
        assert!(state.project(&id("p1")).is_some());
        assert_eq!(
            state.project(&id("p1")).unwrap().default_environment_id,
            None
        );
        assert_eq!(state.project(&id("p2")), Some(&p2_project));
        assert!(state.environment(&id("environment-p1")).is_none());
        assert_eq!(
            state.environment(&id("environment-p2")),
            Some(&p2_environment)
        );
        assert!(
            state
                .lifecycle_profile(&id("p1"), &id("environment-p1"))
                .is_none()
        );
        assert_eq!(
            state.lifecycle_profile(&id("p2"), &id("environment-p2")),
            Some(&p2_profile)
        );
        assert!(
            state
                .thread_routes()
                .all(|thread| thread.environment_id == id("environment-p2"))
        );
        assert!(state.provider_attachment(&id("a1")).is_none());
        assert!(state.provider_attachment(&id("a2")).is_some());
        assert!(!state.outbox.contains_key(&id("out-p1")));
        assert!(state.outbox.contains_key(&id("out-p2")));
        assert!(state.lifecycle_job(&id("lifecycle-job-1")).is_none());
        assert_eq!(state.lifecycle_job(&id("lifecycle-job-2")), Some(&p2_job));
        assert_eq!(state.event_dedup, event_dedup);
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);

        let removed = state.clone();
        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-p1"),
                    Some(1),
                    &id("credential-environment-p1"),
                )
                .unwrap(),
            None
        );
        assert_eq!(state, removed);

        let retained_profile = lifecycle_profile("p1", 1);
        state
            .lifecycle_profiles
            .insert(id("environment-p1"), retained_profile);
        state.validate().unwrap();
        let retained = state.clone();
        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-p1"),
                    None,
                    &id("credential-environment-p1-generation-2"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, retained);
        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-p1"),
                    None,
                    &id("credential-environment-p1"),
                )
                .unwrap(),
            None
        );
        assert!(
            state
                .lifecycle_profile(&id("p1"), &id("environment-p1"))
                .is_none()
        );
    }

    #[test]
    fn absent_environment_cannot_remove_another_environments_credential() {
        let mut state = populated();
        state
            .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
            .unwrap();
        state
            .begin_environment_cleanup(
                &id("p1"),
                &id("environment-p1"),
                1,
                &id("credential-environment-p1"),
            )
            .unwrap();
        state
            .unregister_environment(
                &id("p1"),
                &id("environment-p1"),
                Some(1),
                &id("credential-environment-p1"),
            )
            .unwrap();
        let before = state.clone();

        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-missing"),
                    None,
                    &id("credential-environment-p2"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before);
    }

    #[test]
    fn lifecycle_profiles_are_bounded_idempotent_and_exactly_generation_fenced() {
        let mut state = populated();
        let first = lifecycle_profile("p1", 1);
        assert!(
            state
                .register_lifecycle_profile(None, first.clone())
                .unwrap()
        );
        assert!(
            !state
                .register_lifecycle_profile(None, first.clone())
                .unwrap()
        );

        let second = lifecycle_profile("p1", 2);
        assert!(
            state
                .register_lifecycle_profile(Some(1), second.clone())
                .unwrap()
        );
        assert_eq!(
            state.lifecycle_profile(&id("p1"), &id("environment-p1")),
            Some(&second)
        );

        let mut stale = lifecycle_profile("p1", 3);
        assert_eq!(
            state
                .register_lifecycle_profile(Some(1), stale.clone())
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        stale.profile_generation = 4;
        assert_eq!(
            state
                .register_lifecycle_profile(Some(2), stale)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        let mut moved = lifecycle_profile("p1", 3);
        moved.environment_id = id("different-environment");
        assert_eq!(
            state
                .register_lifecycle_profile(Some(2), moved)
                .unwrap_err()
                .code,
            RadioErrorCode::Binding
        );

        let mut collision = lifecycle_profile("p2", 1);
        collision.profile_id = second.profile_id.clone();
        assert!(
            state
                .register_lifecycle_profile(None, collision.clone())
                .unwrap()
        );
        assert_eq!(
            state.lifecycle_profile(&id("p2"), &id("environment-p2")),
            Some(&collision)
        );

        let restored = HubState::restore(&state.bytes().unwrap()).unwrap();
        assert_eq!(
            restored.lifecycle_profile(&id("p1"), &id("environment-p1")),
            Some(&second)
        );
    }

    #[test]
    fn same_project_lifecycle_profiles_route_independently_and_reject_crossed_selectors() {
        let mut state = populated();
        state
            .bind_environment(None, environment("p1", "environment-p1-review", 1))
            .unwrap();
        let first = lifecycle_profile("p1", 1);
        let review = lifecycle_profile_for("p1", "environment-p1-review", 1);
        state
            .register_lifecycle_profile(None, first.clone())
            .unwrap();
        state
            .register_lifecycle_profile(None, review.clone())
            .unwrap();

        assert_eq!(
            state.lifecycle_profile(&id("p1"), &id("environment-p1")),
            Some(&first)
        );
        assert_eq!(
            state.lifecycle_profile(&id("p1"), &id("environment-p1-review")),
            Some(&review)
        );
        assert_eq!(state.default_lifecycle_profile(&id("p1")), Some(&first));
        assert!(
            state
                .lifecycle_profile(&id("p2"), &id("environment-p1-review"))
                .is_none()
        );
        assert!(
            state
                .lifecycle_profile(&id("p1"), &id("environment-missing"))
                .is_none()
        );

        let first_job = lifecycle_job(HubLifecycleAction::Restart);
        let mut review_job = first_job.clone();
        review_job.job_id = id("lifecycle-job-review");
        review_job.provider_thread_id = id("provider-thread-review");
        review_job.content_digest = Digest::of_text("restart-review");
        review_job.environment_id = review.environment_id.clone();
        review_job.profile_id = review.profile_id.clone();
        review_job.controller_capability_revision =
            lifecycle_capability_revision(&review_job).unwrap();
        let mut crossed = review_job.clone();
        crossed.job_id = id("lifecycle-job-crossed");
        crossed.project_id = id("p2");
        assert_eq!(
            state.accept_lifecycle_job(crossed).unwrap_err().code,
            RadioErrorCode::Authority
        );
        assert!(state.accept_lifecycle_job(first_job).unwrap());
        assert!(state.accept_lifecycle_job(review_job).unwrap());
    }

    #[test]
    fn credential_rotation_fences_new_lifecycle_jobs_until_profile_catches_up() {
        let mut state = populated();
        let first = lifecycle_profile("p1", 1);
        state
            .register_lifecycle_profile(None, first.clone())
            .unwrap();

        let mut rotated = environment("p1", "environment-p1", 2);
        rotated.session.credential_ref = id("credential-environment-p1-generation-2");
        state.bind_environment(Some(1), rotated).unwrap();
        assert_eq!(
            state.lifecycle_profile(&id("p1"), &id("environment-p1")),
            Some(&first)
        );
        assert!(
            state
                .active_lifecycle_profile(&id("p1"), &id("environment-p1"))
                .is_none()
        );

        let mut successor = first;
        successor.profile_generation = 2;
        successor.environment_credential_ref = id("credential-environment-p1-generation-2");
        state
            .register_lifecycle_profile(Some(1), successor.clone())
            .unwrap();
        assert_eq!(
            state.active_lifecycle_profile(&id("p1"), &id("environment-p1")),
            Some(&successor)
        );
    }

    #[test]
    fn route_absence_rejects_lifecycle_for_a_retained_profile() {
        let mut state = lifecycle_state();
        state
            .projects
            .get_mut(&id("p1"))
            .unwrap()
            .default_environment_id = None;
        state.environments.remove(&id("environment-p1"));
        assert!(
            state
                .active_lifecycle_profile(&id("p1"), &id("environment-p1"))
                .is_none()
        );
        assert!(HubState::restore(&state.bytes().unwrap()).is_ok());

        state.projects.remove(&id("p1"));
        assert!(HubState::restore(&serde_json::to_vec(&state).unwrap()).is_err());
    }

    #[test]
    fn lifecycle_resource_fingerprint_changes_require_one_successor_generation() {
        let mut state = populated();
        let first = lifecycle_profile("p1", 1);
        state
            .register_lifecycle_profile(None, first.clone())
            .unwrap();

        let mut changed = first.clone();
        changed.resource_set_fingerprint = Digest::of_text("changed-resources");
        assert_eq!(
            state
                .register_lifecycle_profile(Some(1), changed.clone())
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        changed.profile_generation = 2;
        assert!(
            state
                .register_lifecycle_profile(Some(1), changed.clone())
                .unwrap()
        );
        assert_eq!(
            state.lifecycle_profile(&id("p1"), &id("environment-p1")),
            Some(&changed)
        );

        let mut invalid_durable_state: serde_json::Value =
            serde_json::from_slice(&state.bytes().unwrap()).unwrap();
        invalid_durable_state["lifecycleProfiles"]["environment-p1"]
            .as_object_mut()
            .unwrap()
            .remove("resourceSetFingerprint");
        assert_eq!(
            HubState::restore(&serde_json::to_vec(&invalid_durable_state).unwrap())
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );

        let initial_at_two = lifecycle_profile("p2", 2);
        assert_eq!(
            state
                .register_lifecycle_profile(None, initial_at_two)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
    }

    #[test]
    fn detaching_a_project_removes_its_lifecycle_projection() {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        state.register_project(project("p1")).unwrap();
        state
            .bind_environment(None, environment("p1", "environment-p1", 1))
            .unwrap();
        state
            .register_lifecycle_profile(None, lifecycle_profile("p1", 1))
            .unwrap();
        state.environments.remove(&id("environment-p1"));
        state.detach_project(&id("p1")).unwrap();
        assert!(
            state
                .lifecycle_profile(&id("p1"), &id("environment-p1"))
                .is_none()
        );
    }

    #[test]
    fn root_reservation_finalizes_once_to_the_exact_thread() {
        let mut state = populated();
        state
            .reserve_provider_attachment(reservation("new", "p1", "environment-p1"))
            .unwrap();
        state
            .finalize_provider_attachment(&id("new"), &id("thread-p1-2"), 1)
            .unwrap();
        assert_eq!(
            state
                .finalize_provider_attachment(&id("new"), &id("thread-p1-2"), 1)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        state.local_panic();
        assert!(!state.mode().enabled() && state.mode().panic_locked());
        state.local_disable();
        assert!(state.mode().panic_locked());
        state.local_enable();
        assert!(state.mode().enabled() && !state.mode().panic_locked());
    }

    #[test]
    fn existing_thread_attachment_is_single_root_scoped_and_generation_fenced() {
        let mut state = populated();
        let reserved = reservation("resume", "p1", "environment-p1");
        state.reserve_provider_attachment(reserved.clone()).unwrap();
        let route = state
            .attach_existing_provider_root(reserved.clone(), id("thread-p1-2"), 1)
            .unwrap();
        assert_eq!(route.driver_route_id, id("resume"));
        assert_eq!(route.route_generation, 2);
        assert_eq!(route.radio_fence.generation(), 2);
        assert!(matches!(
            state.provider_attachment(&id("resume")).unwrap().target,
            HubAttachmentTarget::Attached { ref codex_thread_id }
                if codex_thread_id == &id("thread-p1-2")
        ));
        let after_first_attach = state.bytes().unwrap();
        assert_eq!(
            state
                .attach_existing_provider_root(reserved, id("thread-p1-2"), 1)
                .unwrap(),
            route
        );
        assert_eq!(state.bytes().unwrap(), after_first_attach);

        let before_duplicate = state.bytes().unwrap();
        assert_eq!(
            state
                .attach_existing_provider_root(
                    reservation("resume-other", "p1", "environment-p1"),
                    id("thread-p1-2"),
                    1,
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), before_duplicate);

        let before_crossed = state.bytes().unwrap();
        assert_eq!(
            state
                .attach_existing_provider_root(
                    reservation("resume-crossed", "p2", "environment-p2"),
                    id("thread-p1-3"),
                    1,
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        assert_eq!(state.bytes().unwrap(), before_crossed);

        state
            .bind_thread(
                id("p1"),
                id("environment-p1"),
                id("thread-p1-3"),
                id("driver-p1-3"),
                Some(1),
                2,
                2,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        let before_stale = state.bytes().unwrap();
        assert_eq!(
            state
                .attach_existing_provider_root(
                    reservation("resume-stale", "p1", "environment-p1"),
                    id("thread-p1-3"),
                    1,
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), before_stale);
    }

    #[test]
    fn fork_projection_adds_a_distinct_root_without_moving_the_source() {
        let mut state = populated();
        let source_route = state.thread(&id("thread-p1-1")).unwrap().clone();
        let source_attachment = state.provider_attachment(&id("a1")).unwrap().clone();

        let fork_route = state
            .attach_existing_provider_root(
                reservation("fork-root", "p1", "environment-p1"),
                id("thread-p1-fork"),
                1,
            )
            .unwrap();
        assert_eq!(state.thread(&id("thread-p1-1")), Some(&source_route));
        assert_eq!(
            state.provider_attachment(&id("a1")),
            Some(&source_attachment)
        );
        assert_ne!(fork_route.driver_route_id, source_route.driver_route_id);
        assert_eq!(fork_route.project_id, source_route.project_id);
        assert_eq!(fork_route.environment_id, source_route.environment_id);
        assert!(matches!(
            state.provider_attachment(&id("fork-root")).unwrap().target,
            HubAttachmentTarget::Attached { ref codex_thread_id }
                if codex_thread_id == &id("thread-p1-fork")
        ));

        let restored = HubState::restore(&state.bytes().unwrap()).unwrap();
        assert_eq!(restored.thread(&id("thread-p1-1")), Some(&source_route));
        assert_eq!(restored.thread(&id("thread-p1-fork")), Some(&fork_route));
    }

    #[test]
    fn thread_tombstones_are_durable_monotonic_and_generation_fenced() {
        let mut state = populated();
        let thread_id = id("thread-p1-1");
        let driver_id = id("driver-p1-1");

        assert!(
            state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    2,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Archived,
                )
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    2,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Archived,
                )
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    1,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Deleted,
                )
                .unwrap()
        );
        assert_eq!(
            state.thread(&thread_id).unwrap().lifecycle,
            ThreadLifecycle::Archived
        );
        assert!(
            state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    2,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Deleted,
                )
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    3,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Archived,
                )
                .unwrap()
        );

        let restored = HubState::restore(&state.bytes().unwrap()).unwrap();
        let route = restored.thread(&thread_id).unwrap();
        assert_eq!(route.lifecycle, ThreadLifecycle::Deleted);
        assert_eq!(route.thread_generation, 2);
        assert_eq!(route.route_generation, 3);
    }

    #[test]
    fn restart_roundtrip_is_atomic_strict_and_canonical() {
        let root = std::env::temp_dir().join(format!("spacesuit-hub-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = HubStateStore::open(&root).unwrap();
        let mut expected = populated();
        let previous_revision = expected.notification_control_revision();
        expected
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        assert_eq!(
            expected.notification_control_revision(),
            previous_revision + 1
        );
        store.write(&expected).unwrap();
        assert_eq!(store.read().unwrap(), Some(expected));
        let path = root.join(STATE_FILE);
        let previous = root.join("hub-state.json.previous");
        let stage = root.join("hub-state.json.new");
        fs::rename(&path, &previous).unwrap();
        fs::write(&stage, b"partial").unwrap();
        assert!(store.read().unwrap().is_some());
        assert!(!stage.exists() && !previous.exists());
        let bytes = fs::read(path).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(bytes, canonical_json_bytes(&value).unwrap());
        let mut incomplete = value.clone();
        incomplete
            .as_object_mut()
            .unwrap()
            .remove("lifecycleProfiles");
        assert!(HubState::restore(&serde_json::to_vec(&incomplete).unwrap()).is_err());
        assert_eq!(
            HubStateStore::open("relative").unwrap_err().code,
            RadioErrorCode::Storage
        );
        let owner = store.acquire_owner_lease().unwrap();
        assert_eq!(
            store.acquire_owner_lease().unwrap_err().code,
            RadioErrorCode::Lease
        );
        drop(owner);
        drop(store.acquire_owner_lease().unwrap());
        let mut invalid = value;
        invalid["unknown"] = serde_json::json!(true);
        assert!(HubState::restore(&serde_json::to_vec(&invalid).unwrap()).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dedup_digest_and_outbox_bounds_fail_closed() {
        let mut state = populated();
        let digest = Digest::of_text("same");
        assert!(
            state
                .remember_event(
                    &id("provider-1"),
                    &id("channel-p1"),
                    id("message"),
                    digest.clone(),
                )
                .unwrap()
        );
        assert!(
            !state
                .remember_event(&id("provider-1"), &id("channel-p1"), id("message"), digest,)
                .unwrap()
        );
        assert_eq!(
            state
                .remember_event(
                    &id("provider-1"),
                    &id("channel-p1"),
                    id("message"),
                    Digest::of_text("changed"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        for number in 0..=MAX_HUB_EVENT_DEDUP {
            state
                .remember_event(
                    &id("provider-1"),
                    &id("channel-p1"),
                    id(format!("message-{number}")),
                    Digest::of_text(&format!("digest-{number}")),
                )
                .unwrap();
        }
        assert_eq!(state.event_dedup.len(), MAX_HUB_EVENT_DEDUP);
        for number in 0..MAX_HUB_OUTBOX_METADATA {
            state
                .queue_outbound(HubOutboxMetadata {
                    presentation_id: id(format!("out-{number}")),
                    provider_attachment_id: id("a1"),
                    environment_route_generation: 1,
                    thread_route_generation: 1,
                    delivery_attempts: 0,
                    delivery_unknown: false,
                })
                .unwrap();
        }
        let mut overflow = state.outbox.get(&id("out-0")).unwrap().clone();
        overflow.presentation_id = id("overflow");
        assert_eq!(
            state.queue_outbound(overflow).unwrap_err().code,
            RadioErrorCode::QueueFull
        );
        state.record_delivery_attempt(&id("out-0"), true).unwrap();
        assert_eq!(state.outbox.get(&id("out-0")).unwrap().delivery_attempts, 1);
        state.complete_outbound(&id("out-0")).unwrap();
    }

    #[test]
    fn stale_environment_thread_and_radio_generations_are_fenced() {
        let mut state = populated();
        assert_eq!(
            state
                .bind_environment(Some(9), environment("p1", "environment-p1", 2))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(RadioFence::new(0).unwrap_err().code, RadioErrorCode::Lease);
        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        let stale = HubOutboxMetadata {
            presentation_id: id("stale"),
            provider_attachment_id: id("a1"),
            environment_route_generation: 2,
            thread_route_generation: 1,
            delivery_attempts: 0,
            delivery_unknown: false,
        };
        assert_eq!(
            state.queue_outbound(stale).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        state
            .bind_thread(
                id("p1"),
                id("environment-p1"),
                id("thread-p1-1"),
                id("driver-p1-new"),
                Some(2),
                3,
                1,
                RadioFence::new(2).unwrap(),
            )
            .unwrap();
        assert_eq!(
            state
                .thread(&id("thread-p1-1"))
                .unwrap()
                .environment_route_generation,
            2
        );
    }
}
