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
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerOperation, RuntimeControllerOutcome,
        RuntimeControllerReceipt, RuntimeControllerRequest,
    },
};

use crate::{
    AcceptedDriverCompatibility, RadioError, RadioErrorCode, RadioId,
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
    #[serde(alias = "none")]
    Off,
    #[default]
    #[serde(alias = "attention")]
    NeedsAttention,
    #[serde(alias = "all")]
    NeedsAttentionAndCompletion,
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
    // Keep the original wire name until the Hub admin contract is versioned;
    // older launchers reject unknown response fields. Newer state produced by
    // the short-lived multi-environment implementation remains readable.
    #[serde(rename = "primaryEnvironmentId", alias = "environmentId")]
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
    pub writer_fence: u64,
    #[serde(default)]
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
    Launch,
    Stop,
    Restart,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HubLifecycleResult {
    Controller {
        outcome: RuntimeControllerOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        receipt: Option<RuntimeControllerReceipt>,
        #[serde(default)]
        recovery_complete: bool,
    },
    ClientFailure {
        failure: RuntimeControllerClientErrorCode,
    },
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
    pub profile_generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_environment_generation: Option<u64>,
    pub controller_cycles: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<HubLifecycleResult>,
    pub delivery_attempts: u32,
    pub delivery_unknown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_message_id: Option<RadioId>,
}

impl HubLifecycleJob {
    #[must_use]
    pub fn recovery_pending(&self) -> bool {
        matches!(
            &self.result,
            Some(HubLifecycleResult::Controller {
                outcome: RuntimeControllerOutcome::Launched | RuntimeControllerOutcome::Restarted,
                receipt: Some(_),
                recovery_complete: false,
            })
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

    pub fn observe_request(&self) -> Result<RuntimeControllerRequest, RadioError> {
        Ok(RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::ObserveEnvironment,
            runtime_id: host_id(&self.runtime_id)?,
            project_id: None,
            environment_id: host_id(&self.environment_id)?,
            profile_generation: None,
            expected_environment_generation: None,
            idempotency_key: host_id(&self.derived_id("observe")?)?,
            approved_ref: None,
            resources: None,
            retain_state: None,
        })
    }

    pub fn mutation_request(&self) -> Result<RuntimeControllerRequest, RadioError> {
        let (operation, retain_state) = match self.action {
            HubLifecycleAction::Launch => (
                RuntimeControllerOperation::LaunchRegisteredEnvironment,
                None,
            ),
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
            expected_environment_generation: self.expected_environment_generation,
            idempotency_key: host_id(&self.derived_id("mutate")?)?,
            approved_ref: None,
            resources: None,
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
    providers: BTreeMap<RadioId, HubProviderRegistration>,
    projects: BTreeMap<RadioId, HubProjectRoute>,
    #[serde(default)]
    lifecycle_profiles: BTreeMap<RadioId, HubLifecycleProfile>,
    environments: BTreeMap<RadioId, HubEnvironmentRoute>,
    #[serde(default)]
    unavailable_environments: BTreeSet<RadioId>,
    threads: BTreeMap<RadioId, HubThreadRoute>,
    attachments: BTreeMap<RadioId, HubProviderAttachment>,
    event_dedup: VecDeque<EventReceipt>,
    outbox: BTreeMap<RadioId, HubOutboxMetadata>,
    #[serde(default)]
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
            providers: BTreeMap::new(),
            projects: BTreeMap::new(),
            lifecycle_profiles: BTreeMap::new(),
            environments: BTreeMap::new(),
            unavailable_environments: BTreeSet::new(),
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
        self.projects.insert(route.project_id.clone(), route);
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
        self.lifecycle_jobs
            .retain(|job| &job.project_id != project_id || !job.presentation_terminal());
        self.lifecycle_profiles
            .retain(|_, profile| &profile.project_id != project_id);
        self.projects.remove(project_id);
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
                    && (current.profile_id == profile.profile_id
                        || current.environment_id == profile.environment_id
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
        self.projects
            .get_mut(project_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "project is not registered"))?
            .notification_policy = policy;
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
        next.bind_environment_in_place(expected, route, None)?;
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
                    && !job.presentation_terminal()
                    && lifecycle_owner != Some(&job.job_id)
            }) {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment route recovery is incomplete",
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
        writer_fence: u64,
    ) -> Result<(), RadioError> {
        let environment = self
            .environments
            .get(&environment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "thread environment is missing"))?;
        if environment.project_id != project_id
            || route_generation == 0
            || thread_generation == 0
            || writer_fence == 0
        {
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
                || writer_fence < old.writer_fence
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
                writer_fence,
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
        writer_fence: u64,
        lifecycle: ThreadLifecycle,
    ) -> Result<bool, RadioError> {
        if !lifecycle.is_terminal() || thread_generation == 0 || writer_fence == 0 {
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
            || writer_fence < route.writer_fence
        {
            return Ok(false);
        }
        if environment_route_generation != route.environment_route_generation
            || writer_fence != route.writer_fence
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

    /// Move one Slack attachment to a newly forked Codex thread in the same
    /// environment. The source thread is removed only from Hub routing; its
    /// authoritative Codex data is not archived or deleted.
    pub fn reattach_forked_thread(
        &mut self,
        attachment_id: &RadioId,
        source_thread_id: &RadioId,
        fork_thread_id: &RadioId,
        thread_generation: u64,
        writer_fence: u64,
    ) -> Result<bool, RadioError> {
        if source_thread_id == fork_thread_id || thread_generation == 0 || writer_fence == 0 {
            return Err(error(
                RadioErrorCode::Binding,
                "fork attachment transition is invalid",
            ));
        }
        let attachment = self
            .attachments
            .get(attachment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "fork attachment is missing"))?
            .clone();
        let attached_thread_id = match &attachment.target {
            HubAttachmentTarget::Attached { codex_thread_id } => codex_thread_id,
            HubAttachmentTarget::Reserved { .. } => {
                return Err(error(
                    RadioErrorCode::InvalidState,
                    "fork attachment is not finalized",
                ));
            }
        };
        if attached_thread_id == fork_thread_id {
            let route = self.threads.get(fork_thread_id);
            return if route.is_some_and(|route| {
                route.project_id == attachment.project_id
                    && route.environment_id == attachment.environment_id
                    && route.driver_route_id == *attachment_id
                    && route.thread_generation == thread_generation
                    && route.writer_fence == writer_fence
            }) {
                Ok(false)
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "fork attachment retry contradicts its route",
                ))
            };
        }
        if attached_thread_id != source_thread_id
            || self
                .outbox
                .values()
                .any(|item| item.provider_attachment_id == *attachment_id)
        {
            return Err(error(
                RadioErrorCode::InvalidState,
                "fork attachment is stale or still has pending delivery",
            ));
        }
        let source = self
            .threads
            .get(source_thread_id)
            .filter(|route| {
                route.project_id == attachment.project_id
                    && route.environment_id == attachment.environment_id
                    && route.driver_route_id == *attachment_id
                    && route.lifecycle == ThreadLifecycle::Active
                    && route.writer_fence == writer_fence
            })
            .cloned()
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Conflict,
                    "fork source route does not match its attachment",
                )
            })?;
        if self.threads.contains_key(fork_thread_id) {
            return Err(error(
                RadioErrorCode::Conflict,
                "fork result thread is already routed",
            ));
        }
        let route_generation = source
            .route_generation
            .checked_add(1)
            .ok_or_else(|| error(RadioErrorCode::Conflict, "fork route generation overflowed"))?;
        self.threads.remove(source_thread_id);
        self.threads.insert(
            fork_thread_id.clone(),
            HubThreadRoute {
                project_id: source.project_id,
                environment_id: source.environment_id,
                codex_thread_id: fork_thread_id.clone(),
                driver_route_id: source.driver_route_id,
                environment_route_generation: source.environment_route_generation,
                route_generation,
                thread_generation,
                writer_fence,
                lifecycle: ThreadLifecycle::Active,
            },
        );
        self.attachments
            .get_mut(attachment_id)
            .expect("checked fork attachment remains present")
            .target = HubAttachmentTarget::Attached {
            codex_thread_id: fork_thread_id.clone(),
        };
        Ok(true)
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
        Ok(if ready {
            self.unavailable_environments.remove(environment_id)
        } else {
            self.unavailable_environments.insert(environment_id.clone())
        })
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
        if self.environments.contains_key(&job.environment_id) {
            self.unavailable_environments
                .insert(job.environment_id.clone());
        }
        self.lifecycle_jobs.push_back(job);
        Ok(true)
    }

    /// Persist the observed generation before the first stop/restart mutation.
    /// Replays must use exactly this generation and the derived idempotency key.
    pub fn prepare_lifecycle_generation(
        &mut self,
        job_id: &RadioId,
        generation: u64,
    ) -> Result<bool, RadioError> {
        if generation == 0 {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle environment generation is invalid",
            ));
        }
        let job = self.lifecycle_job_mut(job_id)?;
        if job.action == HubLifecycleAction::Launch || job.result.is_some() {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle generation is not expected",
            ));
        }
        if let Some(old) = job.expected_environment_generation {
            return if old == generation {
                Ok(false)
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle environment generation changed",
                ))
            };
        }
        job.expected_environment_generation = Some(generation);
        Ok(true)
    }

    pub fn record_lifecycle_controller_cycle(
        &mut self,
        job_id: &RadioId,
    ) -> Result<u8, RadioError> {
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
        Ok(job.controller_cycles)
    }

    /// Atomically apply one exact Runtime Controller receipt. Successful
    /// launch/restart receipts move the environment route and every dependent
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
                    receipt: Some(old_receipt),
                    ..
                } if old_receipt == &receipt => Ok(()),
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
        let request = job.mutation_request()?;
        receipt.validate_for_request(&request).map_err(|_| {
            error(
                RadioErrorCode::Conflict,
                "lifecycle controller receipt is crossed",
            )
        })?;
        let result = HubLifecycleResult::Controller {
            outcome: receipt.outcome,
            receipt: Some(receipt.clone()),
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
            RuntimeControllerOutcome::Launched | RuntimeControllerOutcome::Restarted => {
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
                if job
                    .expected_environment_generation
                    .is_some_and(|generation| route.environment_generation != generation)
                    || receipt
                        .environment_generation
                        .is_none_or(|generation| generation < route.environment_generation)
                    || receipt
                        .app_server_process_generation
                        .is_none_or(|generation| generation <= route.app_server_process_generation)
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
                let route = next
                    .environments
                    .get(&job.environment_id)
                    .filter(|route| route.project_id == job.project_id)
                    .ok_or_else(|| {
                        error(
                            RadioErrorCode::Binding,
                            "lifecycle environment route is missing",
                        )
                    })?;
                if job.expected_environment_generation != Some(route.environment_generation) {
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
        next.lifecycle_job_mut(job_id)?.result = Some(result);
        if next.environments.contains_key(&job.environment_id) {
            next.unavailable_environments
                .insert(job.environment_id.clone());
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
            outcome,
            receipt: Some(receipt),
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
        if !matches!(
            outcome,
            RuntimeControllerOutcome::Launched | RuntimeControllerOutcome::Restarted
        ) {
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

    /// Reject a just-accepted lifecycle request before any Controller cycle
    /// while reopening the exact route that acceptance suppressed. The result
    /// and availability transition are one durable state replacement, so a
    /// crash cannot strand an otherwise untouched environment offline.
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
            || job.expected_environment_generation.is_some()
            || self
                .environments
                .get(&job.environment_id)
                .is_none_or(|route| route.project_id != job.project_id)
            || !self.unavailable_environments.contains(&job.environment_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle busy rejection is stale",
            ));
        }

        let mut next = self.clone();
        next.lifecycle_job_mut(job_id)?.result = Some(result);
        next.unavailable_environments.remove(&job.environment_id);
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
            outcome,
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
            let receipt = receipt.ok_or_else(|| {
                error(
                    RadioErrorCode::InvalidState,
                    "lifecycle controller receipt is missing",
                )
            })?;
            if receipt.outcome != outcome {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller outcome contradicts its receipt",
                ));
            }
            return self.apply_lifecycle_receipt(job_id, receipt);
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
            && job.expected_environment_generation.is_none()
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
        let mut next = self.clone();
        next.lifecycle_job_mut(job_id)?.result = Some(result);
        if next.environments.contains_key(&job.environment_id) {
            next.unavailable_environments
                .insert(job.environment_id.clone());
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
        let _project = self.projects.get(&job.project_id).ok_or_else(|| {
            error(
                RadioErrorCode::Binding,
                "lifecycle project is not registered",
            )
        })?;
        let profile = self.active_lifecycle_profile(&job.project_id, &job.environment_id);
        if profile.is_none_or(|profile| {
            profile.runtime_id != job.runtime_id
                || profile.project_id != job.project_id
                || profile.profile_generation != job.profile_generation
        }) || job.profile_generation == 0
            || job.expected_environment_generation.is_some()
            || job.controller_cycles != 0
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
        let mut state: Self = decode_strict_json(bytes)
            .map_err(|_| error(RadioErrorCode::Integrity, "Hub state JSON is not strict"))?;
        let mut lifecycle_profiles = BTreeMap::new();
        for (stored_key, profile) in std::mem::take(&mut state.lifecycle_profiles) {
            if stored_key != profile.project_id && stored_key != profile.environment_id {
                return Err(error(
                    RadioErrorCode::Integrity,
                    "Hub lifecycle profile key is inconsistent",
                ));
            }
            let environment_id = profile.environment_id.clone();
            if lifecycle_profiles.insert(environment_id, profile).is_some() {
                return Err(error(
                    RadioErrorCode::Integrity,
                    "Hub lifecycle profile identity conflicts",
                ));
            }
        }
        state.lifecycle_profiles = lifecycle_profiles;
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
            || self.threads.iter().any(|(id, route)| {
                id != &route.codex_thread_id
                    || route.route_generation == 0
                    || route.thread_generation == 0
                    || route.writer_fence == 0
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
    let mut profile_ids = BTreeSet::new();
    let mut environment_ids = BTreeSet::new();
    let mut credential_refs = BTreeSet::new();
    profiles.into_iter().any(|profile| {
        !profile_ids.insert(&profile.profile_id)
            || !environment_ids.insert(&profile.environment_id)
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
        && left.profile_generation == right.profile_generation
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
    let environment_exists = state.environments.contains_key(&job.environment_id);
    let unavailable = state.unavailable_environments.contains(&job.environment_id);
    match &job.result {
        Some(HubLifecycleResult::Controller {
            outcome: RuntimeControllerOutcome::Launched | RuntimeControllerOutcome::Restarted,
            receipt: Some(_),
            recovery_complete: true,
        }) => environment_exists && !unavailable,
        Some(HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::Rejected,
        }) if job.controller_cycles == 0 && job.expected_environment_generation.is_none() => {
            environment_exists && !unavailable
        }
        _ => !environment_exists || unavailable,
    }
}

fn lifecycle_job_matches(state: &HubState, job: &HubLifecycleJob) -> bool {
    let Some(profile) = state.lifecycle_profiles.get(&job.environment_id) else {
        return false;
    };
    if !state.projects.contains_key(&job.project_id)
        || profile.runtime_id != job.runtime_id
        || profile.project_id != job.project_id
        || job.profile_generation > profile.profile_generation
        || job.profile_generation == 0
        || job.controller_cycles > MAX_HUB_LIFECYCLE_CYCLES
        || !lifecycle_availability_matches(state, job)
        || (job.action == HubLifecycleAction::Launch
            && job.expected_environment_generation.is_some())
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

fn lifecycle_result_matches(job: &HubLifecycleJob, result: &HubLifecycleResult) -> bool {
    match result {
        HubLifecycleResult::Controller {
            outcome,
            receipt,
            recovery_complete,
        } => {
            receipt.as_ref().is_none_or(|receipt| {
                receipt.outcome == *outcome
                    && job
                        .mutation_request()
                        .is_ok_and(|request| receipt.validate_for_request(&request).is_ok())
            }) && matches!(
                (job.action, outcome),
                (
                    HubLifecycleAction::Launch,
                    &RuntimeControllerOutcome::Launched
                ) | (
                    HubLifecycleAction::Stop,
                    &RuntimeControllerOutcome::StoppedRetained
                ) | (
                    HubLifecycleAction::Restart,
                    &RuntimeControllerOutcome::Restarted
                ) | (
                    _,
                    &RuntimeControllerOutcome::Failed | &RuntimeControllerOutcome::Uncertain
                )
            ) && (!recovery_complete
                || (receipt.is_some()
                    && matches!(
                        (job.action, outcome),
                        (
                            HubLifecycleAction::Launch,
                            &RuntimeControllerOutcome::Launched
                        ) | (
                            HubLifecycleAction::Restart,
                            &RuntimeControllerOutcome::Restarted
                        )
                    )))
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
            plan_fingerprint: Digest::of_text(&format!("plan-{generation}")),
            resource_set_fingerprint: Digest::of_text(&format!("resources-{generation}")),
            environment_credential_ref: id(format!("credential-{environment}")),
        }
    }

    fn lifecycle_profile(project: &str, generation: u64) -> HubLifecycleProfile {
        lifecycle_profile_for(project, &format!("environment-{project}"), generation)
    }

    fn lifecycle_job(action: HubLifecycleAction) -> HubLifecycleJob {
        HubLifecycleJob {
            job_id: id("lifecycle-job-1"),
            project_id: id("p1"),
            provider_thread_id: id("provider-thread-1"),
            content_digest: Digest::of_text("restart"),
            action,
            runtime_id: id("local-runtime"),
            environment_id: id("environment-p1"),
            profile_generation: 1,
            expected_environment_generation: None,
            controller_cycles: 0,
            result: None,
            delivery_attempts: 0,
            delivery_unknown: false,
            provider_message_id: None,
        }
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
                        1,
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
        assert!(
            state
                .prepare_lifecycle_generation(&ingress.job_id, 7)
                .unwrap()
        );
        let request = state
            .lifecycle_job(&ingress.job_id)
            .unwrap()
            .mutation_request()
            .unwrap();
        assert_eq!(request.expected_environment_generation, Some(7));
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
    fn lifecycle_acceptance_suppresses_the_exact_profile_environment() {
        let mut state = lifecycle_state();
        assert!(
            state
                .accept_lifecycle_job(lifecycle_job(HubLifecycleAction::Stop))
                .unwrap()
        );
        assert!(!state.environment_ready(&id("environment-p1")));
        assert!(HubState::restore(&state.bytes().unwrap()).is_ok());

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
    fn retained_lifecycle_results_from_initial_contract_remain_readable() {
        let mut state = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(job.clone()).unwrap();
        state.prepare_lifecycle_generation(&job.job_id, 1).unwrap();
        let durable = state.lifecycle_job(&job.job_id).unwrap().clone();
        state
            .apply_lifecycle_receipt(
                &job.job_id,
                controller_receipt(&durable, RuntimeControllerOutcome::StoppedRetained, 1, 1),
            )
            .unwrap();

        let mut legacy: serde_json::Value =
            serde_json::from_slice(&state.bytes().unwrap()).unwrap();
        legacy["lifecycleJobs"][0]["result"]
            .as_object_mut()
            .unwrap()
            .remove("receipt");
        legacy["lifecycleJobs"][0]["result"]
            .as_object_mut()
            .unwrap()
            .remove("recoveryComplete");
        let restored = HubState::restore(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert!(matches!(
            restored.lifecycle_job(&job.job_id).unwrap().result,
            Some(HubLifecycleResult::Controller {
                outcome: RuntimeControllerOutcome::StoppedRetained,
                receipt: None,
                recovery_complete: false,
            })
        ));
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
            .prepare_lifecycle_generation(&first.job_id, 1)
            .unwrap();
        let durable = state.lifecycle_job(&first.job_id).unwrap().clone();
        state
            .apply_lifecycle_receipt(
                &first.job_id,
                controller_receipt(&durable, RuntimeControllerOutcome::Restarted, 1, 2),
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
        assert!(state.accept_lifecycle_job(second).unwrap());
    }

    #[test]
    fn busy_lifecycle_rejection_atomically_reopens_the_unmodified_environment() {
        let mut state = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        state.accept_lifecycle_job(job.clone()).unwrap();
        assert!(!state.environment_ready(&job.environment_id));

        state.reject_lifecycle_while_busy(&job.job_id).unwrap();

        assert!(state.environment_ready(&job.environment_id));
        assert_eq!(
            state.lifecycle_job(&job.job_id).unwrap().result,
            Some(HubLifecycleResult::ClientFailure {
                failure: RuntimeControllerClientErrorCode::Rejected,
            })
        );
        let once = state.bytes().unwrap();
        state.reject_lifecycle_while_busy(&job.job_id).unwrap();
        assert_eq!(state.bytes().unwrap(), once);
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
        state.prepare_lifecycle_generation(&job.job_id, 1).unwrap();
        let durable_job = state.lifecycle_job(&job.job_id).unwrap().clone();
        let receipt = controller_receipt(&durable_job, RuntimeControllerOutcome::Restarted, 1, 2);

        state
            .apply_lifecycle_receipt(&job.job_id, receipt.clone())
            .unwrap();

        let environment = state.environment(&id("environment-p1")).unwrap();
        assert_eq!(environment.route_generation, 2);
        assert_eq!(environment.environment_generation, 1);
        assert_eq!(environment.app_server_process_generation, 2);
        assert!(!state.environment_ready(&id("environment-p1")));
        let thread = state.thread(&id("thread-p1-1")).unwrap();
        assert_eq!(thread.codex_thread_id, before_thread.codex_thread_id);
        assert_eq!(thread.environment_route_generation, 2);
        assert_eq!(thread.route_generation, 2);
        assert_eq!(thread.thread_generation, before_thread.thread_generation);
        assert_eq!(thread.writer_fence, before_thread.writer_fence);
        assert!(matches!(
            state.provider_attachment(&id("reserved")).unwrap().target,
            HubAttachmentTarget::Reserved {
                environment_route_generation: 2
            }
        ));
        assert!(matches!(
            &state.lifecycle_job(&job.job_id).unwrap().result,
            Some(HubLifecycleResult::Controller {
                outcome: RuntimeControllerOutcome::Restarted,
                receipt: Some(stored),
                recovery_complete: false,
            }) if stored == &receipt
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
            .prepare_lifecycle_generation(&job.job_id, 1)
            .unwrap();
        let mut wrong_identity = controller_receipt(
            crossed.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Restarted,
            1,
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
            1,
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
        let ingress = lifecycle_job(HubLifecycleAction::Launch);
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
    fn lifecycle_availability_requires_explicit_recovery_after_rebind() {
        let mut state = lifecycle_state();
        state
            .set_environment_ready(&id("p1"), &id("environment-p1"), false)
            .unwrap();
        assert!(!state.environment_ready(&id("environment-p1")));
        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        assert!(!state.environment_ready(&id("environment-p1")));
        state
            .set_environment_ready(&id("p1"), &id("environment-p1"), true)
            .unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
    }

    #[test]
    fn notification_policy_uses_canonical_names_and_reads_previous_dev_names() {
        for (canonical, legacy, expected) in [
            ("off", "none", ProjectNotificationPolicy::Off),
            (
                "needs-attention",
                "attention",
                ProjectNotificationPolicy::NeedsAttention,
            ),
            (
                "needs-attention-and-completion",
                "all",
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
            ),
        ] {
            assert_eq!(
                serde_json::from_str::<ProjectNotificationPolicy>(&format!("\"{legacy}\""))
                    .unwrap(),
                expected
            );
            assert_eq!(
                serde_json::to_string(&expected).unwrap(),
                format!("\"{canonical}\"")
            );
        }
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
        assert_eq!(
            state
                .register_lifecycle_profile(None, collision)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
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
    fn legacy_project_keyed_lifecycle_profile_restores_to_environment_identity() {
        let mut state = populated();
        let profile = lifecycle_profile("p1", 1);
        state
            .register_lifecycle_profile(None, profile.clone())
            .unwrap();
        let mut legacy: serde_json::Value =
            serde_json::from_slice(&state.bytes().unwrap()).unwrap();
        let mut encoded_profile = legacy["lifecycleProfiles"]
            .as_object_mut()
            .unwrap()
            .remove("environment-p1")
            .unwrap();
        let object = encoded_profile.as_object_mut().unwrap();
        let environment_id = object.remove("primaryEnvironmentId").unwrap();
        object.insert("environmentId".to_owned(), environment_id);
        legacy["lifecycleProfiles"]
            .as_object_mut()
            .unwrap()
            .insert("p1".to_owned(), encoded_profile);

        let restored = HubState::restore(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert_eq!(
            restored.lifecycle_profile(&id("p1"), &id("environment-p1")),
            Some(&profile)
        );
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
    fn fork_reattaches_one_root_without_mutating_the_source_thread_upstream() {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        state.register_project(project("p1")).unwrap();
        state
            .bind_environment(None, environment("p1", "environment-p1", 1))
            .unwrap();
        state
            .reserve_provider_attachment(reservation("a1", "p1", "environment-p1"))
            .unwrap();
        state
            .bind_thread(
                id("p1"),
                id("environment-p1"),
                id("thread-source"),
                id("a1"),
                None,
                1,
                1,
                1,
            )
            .unwrap();
        state
            .finalize_provider_attachment(&id("a1"), &id("thread-source"), 1)
            .unwrap();

        assert!(
            state
                .reattach_forked_thread(&id("a1"), &id("thread-source"), &id("thread-fork"), 1, 1,)
                .unwrap()
        );
        assert!(state.thread(&id("thread-source")).is_none());
        let fork = state.thread(&id("thread-fork")).unwrap();
        assert_eq!(fork.route_generation, 2);
        assert_eq!(fork.lifecycle, ThreadLifecycle::Active);
        assert!(matches!(
            state.provider_attachment(&id("a1")).unwrap().target,
            HubAttachmentTarget::Attached { ref codex_thread_id }
                if codex_thread_id == &id("thread-fork")
        ));
        assert!(
            !state
                .reattach_forked_thread(&id("a1"), &id("thread-source"), &id("thread-fork"), 1, 1,)
                .unwrap()
        );

        let restored = HubState::restore(&state.bytes().unwrap()).unwrap();
        assert!(restored.thread(&id("thread-source")).is_none());
        assert!(restored.thread(&id("thread-fork")).is_some());
    }

    #[test]
    fn fork_cannot_reuse_a_thread_identity_owned_by_another_project() {
        let mut state = populated();
        let before = state.bytes().unwrap();

        assert_eq!(
            state
                .reattach_forked_thread(&id("a1"), &id("thread-p1-1"), &id("thread-p2-1"), 1, 1,)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), before);
    }

    #[test]
    fn thread_tombstones_are_durable_monotonic_and_generation_fenced() {
        let mut state = populated();
        let thread_id = id("thread-p1-1");
        let driver_id = id("driver-p1-1");

        assert!(
            state
                .tombstone_thread(&thread_id, &driver_id, 1, 2, 1, ThreadLifecycle::Archived,)
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(&thread_id, &driver_id, 1, 2, 1, ThreadLifecycle::Archived,)
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(&thread_id, &driver_id, 1, 1, 1, ThreadLifecycle::Deleted,)
                .unwrap()
        );
        assert_eq!(
            state.thread(&thread_id).unwrap().lifecycle,
            ThreadLifecycle::Archived
        );
        assert!(
            state
                .tombstone_thread(&thread_id, &driver_id, 1, 2, 1, ThreadLifecycle::Deleted,)
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(&thread_id, &driver_id, 1, 3, 1, ThreadLifecycle::Archived,)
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
        let expected = populated();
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
        let mut prior = value.clone();
        prior.as_object_mut().unwrap().remove("lifecycleProfiles");
        assert!(HubState::restore(&serde_json::to_vec(&prior).unwrap()).is_ok());
        assert_eq!(
            HubStateStore::open("relative").unwrap_err().code,
            RadioErrorCode::Storage
        );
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
    fn stale_environment_thread_and_writer_generations_are_fenced() {
        let mut state = populated();
        assert_eq!(
            state
                .bind_environment(Some(9), environment("p1", "environment-p1", 2))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(
            state
                .bind_thread(
                    id("p1"),
                    id("environment-p1"),
                    id("thread-p1-1"),
                    id("driver-p1-new"),
                    Some(1),
                    2,
                    1,
                    0,
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Binding
        );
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
                2,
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
