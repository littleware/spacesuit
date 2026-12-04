use crate::hub_state::ProjectPreference;
pub(crate) use crate::provider_requests::{
    ProviderCreationMode, ProviderCreationSelection, ProviderCreationSource,
};
use serde::Serialize;
#[cfg(test)]
use serde_json::Value;
use serde_json::json;
use spacesuit_core::configuration::Digest;

use crate::{
    OpaqueRef, ProjectNotificationPolicy, RadioError, RadioErrorCode, RadioId, RadioTimestamp,
};

const MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT: usize = 8;
const MAX_VISIBLE_AGENTS: usize = 24;
pub(crate) const MAX_SELECT_OPTIONS: usize = 100;
pub(crate) const PENDING_REQUEST_PAGE_SIZE: usize = 8;
pub(crate) const MAX_PENDING_REQUEST_PREVIEW_CHARACTERS: usize = 240;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlCreationChoice {
    pub label: String,
    pub value: RadioId,
    pub description: Option<String>,
    pub selected: bool,
}

pub(crate) struct MissionControlCreationPage<'a> {
    pub choices: &'a [MissionControlCreationChoice],
    pub previous: Option<&'a RadioId>,
    pub next: Option<&'a RadioId>,
    pub label: &'a str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlCreationExistingTask {
    pub title: String,
    pub detail: String,
}

pub(crate) struct MissionControlCreationTaskPage<'a> {
    pub tasks: &'a [MissionControlCreationExistingTask],
    pub previous: Option<&'a RadioId>,
    pub next: Option<&'a RadioId>,
    pub label: &'a str,
}

/// Shared, transient selection projection. Tokens are authored by the Hub;
/// this view contains neither creation authority nor a copy of its catalog.
pub(crate) struct MissionControlCreationView<'a> {
    pub selection: &'a ProviderCreationSelection,
    pub projects: MissionControlCreationPage<'a>,
    pub targets: MissionControlCreationPage<'a>,
    pub shared_tasks: Option<MissionControlCreationTaskPage<'a>>,
    /// Advisory source from the last registration; launch reads current YAML.
    /// None means that registration used the repository default.
    pub configured_source: Option<&'a str>,
    pub notice: Option<&'a str>,
    pub can_submit: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MissionControlCreationField {
    Project,
    Mode,
    Target,
    Session,
    Source,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlThreadCounts {
    pub working: usize,
    pub idle: usize,
    pub waiting: usize,
    pub failed: usize,
    pub completed: usize,
    pub reply_ready: usize,
    pub unavailable: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlThreadState {
    Working,
    Idle,
    Waiting,
    Failed,
    Completed,
    ReplyReady,
    Unavailable,
}

impl MissionControlThreadCounts {
    pub fn record(&mut self, state: MissionControlThreadState) {
        match state {
            MissionControlThreadState::Working => self.working += 1,
            MissionControlThreadState::Idle => self.idle += 1,
            MissionControlThreadState::Waiting => self.waiting += 1,
            MissionControlThreadState::Failed => self.failed += 1,
            MissionControlThreadState::Completed => self.completed += 1,
            MissionControlThreadState::ReplyReady => self.reply_ready += 1,
            MissionControlThreadState::Unavailable => self.unavailable += 1,
        }
    }

    #[must_use]
    pub const fn total(self) -> usize {
        self.working
            + self.idle
            + self.waiting
            + self.failed
            + self.completed
            + self.reply_ready
            + self.unavailable
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlEnvironmentState {
    Available,
    Unavailable,
    StopPending,
    DeletePending,
    DeleteUncertain,
    Stopped,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlAgentState {
    Working,
    Idle,
    Waiting,
    Failed,
    Completed,
    ReplyReady,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlAttention {
    None,
    Approval,
    Question,
    Blocked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlPendingRequestKind {
    Question,
    Approval,
}

/// Bounded display joined to current core authority by the Hub. The complete
/// native request body stays with the driver and is not part of the snapshot.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlPendingRequest {
    pub kind: MissionControlPendingRequestKind,
    pub preview: String,
    #[serde(skip)]
    pub interaction_correlation_ref: OpaqueRef,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlAgent {
    #[serde(skip)]
    pub status_correlation: RadioId,
    #[serde(skip)]
    pub fork_correlation: RadioId,
    #[serde(skip)]
    pub models_correlation: RadioId,
    #[serde(skip)]
    pub archive_correlation: RadioId,
    #[serde(skip)]
    pub steer_interaction_correlation_ref: Option<OpaqueRef>,
    #[serde(skip)]
    pub interrupt_interaction_correlation_ref: Option<OpaqueRef>,
    pub environment_id: RadioId,
    pub codex_thread_id: RadioId,
    pub shared_environment: bool,
    pub title: Option<String>,
    pub state: MissionControlAgentState,
    pub attention: MissionControlAttention,
    pub pending_requests: Vec<MissionControlPendingRequest>,
    /// Includes current pending requests whose display or interaction is unavailable.
    pub pending_request_count: usize,
    pub objective: Option<String>,
    pub current_step: Option<String>,
    pub blocker: Option<String>,
    pub latest: Option<String>,
    pub next_step: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub updated_at: Option<RadioTimestamp>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlEnvironment {
    pub environment_id: RadioId,
    pub state: MissionControlEnvironmentState,
    pub is_default: bool,
    /// Opaque Hub-authored selector for this exact current environment route.
    /// Absent routes remain visible but cannot become attachment authority.
    #[serde(skip)]
    pub chooser_correlation: Option<RadioId>,
    pub lifecycle_registered: bool,
    #[serde(skip)]
    pub stop_correlation: Option<RadioId>,
    #[serde(skip)]
    pub restart_correlation: Option<RadioId>,
    #[serde(skip)]
    pub delete_correlation: Option<RadioId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlNotificationChoice {
    pub selection: ProjectPreference,
    pub correlation: RadioId,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlProject {
    pub project_id: RadioId,
    pub display_name: String,
    pub environment_count: usize,
    pub environments: Vec<MissionControlEnvironment>,
    pub last_update: Option<RadioTimestamp>,
    pub live_session_count: usize,
    pub notification_policy: ProjectNotificationPolicy,
    pub show_slack_progress: bool,
    #[serde(skip)]
    pub notification_choices: Option<Vec<MissionControlNotificationChoice>>,
    pub threads: MissionControlThreadCounts,
    pub agents: Vec<MissionControlAgent>,
    pub blank_tasks: Vec<MissionControlBlankTask>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlBlankTaskState {
    Starting,
    Ready,
    Failed,
    Unavailable,
}

/// A creation job or reserved provider conversation awaiting its first message.
/// Its destination is never an app-server thread identifier.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlBlankTask {
    pub destination_id: RadioId,
    pub environment_id: Option<RadioId>,
    pub state: MissionControlBlankTaskState,
    pub detail: String,
    pub updated_at: Option<RadioTimestamp>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlSnapshot {
    pub radio_enabled: bool,
    pub runtime_controller_available: bool,
    pub notification_control_revision: u64,
    pub projects: Vec<MissionControlProject>,
}

/// Binds the anchor to the complete ordered task projection. A changed order
/// requires an explicit refresh instead of silently substituting page targets.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlTaskCursor {
    pub project_id: RadioId,
    pub after: MissionControlTaskIdentity,
    pub order_revision: Digest,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "kind", content = "id", rename_all = "camelCase")]
pub(crate) enum MissionControlTaskIdentity {
    Thread(RadioId),
    Blank(RadioId),
}

pub(crate) fn is_first_page(page: &usize) -> bool {
    *page == 0
}

/// Provider-neutral destination represented by one Hub-signed opaque value.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "view", rename_all = "camelCase")]
pub(crate) enum MissionControlNavigationIntent<'a> {
    Overview,
    NeedsYou {
        after: Option<MissionControlTaskCursor>,
    },
    AllWork {
        after: Option<MissionControlTaskCursor>,
    },
    Projects,
    Project {
        project_id: &'a RadioId,
        environment_after: Option<&'a RadioId>,
        task_after: Option<MissionControlTaskCursor>,
    },
    Thread {
        project_id: &'a RadioId,
        codex_thread_id: &'a RadioId,
        #[serde(skip_serializing_if = "is_first_page")]
        request_page: usize,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlNavigation<'a> {
    pub intent: MissionControlNavigationIntent<'a>,
    pub opaque_value: RadioId,
}

/// Explicit render input. The Hub signs the intents returned by
/// `mission_control_navigation_intents`, then supplies those opaque values
/// here; the renderer never authors navigation authority.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlView<'a> {
    pub intent: MissionControlNavigationIntent<'a>,
    #[serde(skip)]
    pub navigation: &'a [MissionControlNavigation<'a>],
    /// Adapter-validated link for the exact selected provider conversation.
    #[serde(skip)]
    pub conversation_url: Option<&'a str>,
    #[serde(skip)]
    pub observed_at: &'a RadioTimestamp,
    #[serde(skip)]
    pub task_links: &'a [MissionControlTaskLink<'a>],
    #[serde(skip)]
    pub blank_task_links: &'a [MissionControlBlankTaskLink<'a>],
    #[serde(skip)]
    pub new_task_correlation: Option<&'a RadioId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlTaskLink<'a> {
    pub project_id: &'a RadioId,
    pub codex_thread_id: &'a RadioId,
    pub url: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlBlankTaskLink<'a> {
    pub project_id: &'a RadioId,
    pub destination_id: &'a RadioId,
    pub url: &'a str,
}

/// Return every exact navigation intent exposed by one render target. The Hub
/// signs these values; providers receive only the resulting opaque value.
pub(crate) fn mission_control_navigation_intents<'a>(
    snapshot: &'a MissionControlSnapshot,
    intent: MissionControlNavigationIntent<'a>,
) -> Result<Vec<MissionControlNavigationIntent<'a>>, RadioError> {
    let mut intents = vec![
        MissionControlNavigationIntent::Overview,
        MissionControlNavigationIntent::AllWork { after: None },
        MissionControlNavigationIntent::Projects,
    ];
    match intent {
        MissionControlNavigationIntent::Overview
        | MissionControlNavigationIntent::NeedsYou { .. }
        | MissionControlNavigationIntent::AllWork { .. } => {
            let (needs_you, after) = task_view_cursor(&intent);
            let page = task_page(snapshot, needs_you, after)?;
            for after in [page.previous_after, page.next_after.map(Some)]
                .into_iter()
                .flatten()
            {
                intents.push(if needs_you {
                    MissionControlNavigationIntent::NeedsYou { after }
                } else {
                    MissionControlNavigationIntent::AllWork { after }
                });
            }
            intents.extend(
                page.items
                    .into_iter()
                    .map(|(project, item)| item.navigation(project)),
            );
        }
        MissionControlNavigationIntent::Projects => intents.extend(
            sorted_projects(snapshot)?
                .into_iter()
                .map(|project| project_intent(project)),
        ),
        MissionControlNavigationIntent::Project {
            project_id,
            environment_after,
            task_after,
        } => {
            let project = exact_project(snapshot, project_id)?;
            let (environments, tasks) =
                project_pages(project, environment_after, task_after.as_ref())?;
            for environment_after in [
                environments.previous_after,
                environments.next_after.map(Some),
            ]
            .into_iter()
            .flatten()
            {
                intents.push(MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after,
                    task_after: task_after.clone(),
                });
            }
            for task_after in [tasks.previous_after, tasks.next_after.map(Some)]
                .into_iter()
                .flatten()
            {
                intents.push(MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after,
                    task_after,
                });
            }
            intents.extend(
                tasks
                    .items
                    .into_iter()
                    .map(|(project, item)| item.navigation(project)),
            );
        }
        MissionControlNavigationIntent::Thread {
            project_id,
            codex_thread_id,
            request_page,
        } => {
            let project = exact_project(snapshot, project_id)?;
            let agent = exact_agent(project, codex_thread_id)?;
            let count = available_pending_requests(agent)?.len();
            let last = count.saturating_sub(1) / PENDING_REQUEST_PAGE_SIZE;
            let page = request_page.min(last);
            intents.push(project_intent(project));
            for request_page in [
                Some(page),
                page.checked_sub(1),
                (page < last).then_some(page + 1),
            ]
            .into_iter()
            .flatten()
            {
                intents.push(MissionControlNavigationIntent::Thread {
                    project_id,
                    codex_thread_id,
                    request_page,
                });
            }
        }
    }
    // Previous-page navigation may be the same target as a primary tab.
    let mut unique = Vec::with_capacity(intents.len());
    for intent in intents {
        if !unique.contains(&intent) {
            unique.push(intent);
        }
    }
    Ok(unique)
}

pub(crate) fn project_intent(
    project: &MissionControlProject,
) -> MissionControlNavigationIntent<'_> {
    MissionControlNavigationIntent::Project {
        project_id: &project.project_id,
        environment_after: None,
        task_after: None,
    }
}

/// Only these exact visible tasks may cause permalink retrieval for this request.
pub(crate) fn visible_mission_control_tasks<'a>(
    snapshot: &'a MissionControlSnapshot,
    intent: &MissionControlNavigationIntent<'_>,
) -> Result<Vec<(&'a MissionControlProject, &'a MissionControlAgent)>, RadioError> {
    Ok(visible_work_items(snapshot, intent)?
        .into_iter()
        .filter_map(|(project, item)| match item {
            WorkItem::Thread(agent) => Some((project, agent)),
            WorkItem::Blank(_) => None,
        })
        .collect())
}

pub(crate) fn visible_mission_control_blank_tasks<'a>(
    snapshot: &'a MissionControlSnapshot,
    intent: &MissionControlNavigationIntent<'_>,
) -> Result<Vec<(&'a MissionControlProject, &'a MissionControlBlankTask)>, RadioError> {
    Ok(visible_work_items(snapshot, intent)?
        .into_iter()
        .filter_map(|(project, item)| match item {
            WorkItem::Blank(task) => Some((project, task)),
            WorkItem::Thread(_) => None,
        })
        .collect())
}

fn visible_work_items<'a>(
    snapshot: &'a MissionControlSnapshot,
    intent: &MissionControlNavigationIntent<'_>,
) -> Result<Vec<(&'a MissionControlProject, WorkItem<'a>)>, RadioError> {
    match intent {
        MissionControlNavigationIntent::Overview
        | MissionControlNavigationIntent::NeedsYou { .. }
        | MissionControlNavigationIntent::AllWork { .. } => {
            let (needs_you, after) = task_view_cursor(intent);
            Ok(task_page(snapshot, needs_you, after)?.items)
        }
        MissionControlNavigationIntent::Projects => Ok(Vec::new()),
        MissionControlNavigationIntent::Project {
            project_id,
            environment_after,
            task_after,
        } => {
            let project = exact_project(snapshot, project_id)?;
            let (_, tasks) = project_pages(project, *environment_after, task_after.as_ref())?;
            Ok(tasks.items)
        }
        MissionControlNavigationIntent::Thread {
            project_id,
            codex_thread_id,
            ..
        } => {
            let project = exact_project(snapshot, project_id)?;
            Ok(vec![(
                project,
                WorkItem::Thread(exact_agent(project, codex_thread_id)?),
            )])
        }
    }
}

/// Render trusted route/controller facts plus bounded semantic fields emitted
/// by the attached app-server. Missing facts remain visibly unavailable.
pub(crate) fn available_pending_requests(
    agent: &MissionControlAgent,
) -> Result<Vec<&MissionControlPendingRequest>, RadioError> {
    if agent.pending_requests.len() > agent.pending_request_count
        || agent
            .pending_requests
            .iter()
            .any(|request| request.preview.chars().count() > MAX_PENDING_REQUEST_PREVIEW_CHARACTERS)
    {
        return Err(malformed_home());
    }
    Ok(agent
        .pending_requests
        .iter()
        .filter(|request| !request.preview.trim().is_empty())
        .collect())
}

pub(crate) fn sorted_projects(
    snapshot: &MissionControlSnapshot,
) -> Result<Vec<&MissionControlProject>, RadioError> {
    let mut projects = snapshot.projects.iter().collect::<Vec<_>>();
    projects.sort_by(|left, right| left.project_id.as_str().cmp(right.project_id.as_str()));
    if projects.len() > MAX_SELECT_OPTIONS
        || projects
            .windows(2)
            .any(|pair| pair[0].project_id == pair[1].project_id)
    {
        return Err(malformed_home());
    }
    Ok(projects)
}

pub(crate) fn exact_project<'a>(
    snapshot: &'a MissionControlSnapshot,
    project_id: &RadioId,
) -> Result<&'a MissionControlProject, RadioError> {
    let mut matches = snapshot
        .projects
        .iter()
        .filter(|project| &project.project_id == project_id);
    let project = matches.next().ok_or_else(malformed_home)?;
    if matches.next().is_some() {
        return Err(malformed_home());
    }
    Ok(project)
}

pub(crate) fn exact_agent<'a>(
    project: &'a MissionControlProject,
    codex_thread_id: &RadioId,
) -> Result<&'a MissionControlAgent, RadioError> {
    let mut matches = project
        .agents
        .iter()
        .filter(|agent| &agent.codex_thread_id == codex_thread_id);
    let agent = matches.next().ok_or_else(malformed_home)?;
    if matches.next().is_some() {
        return Err(malformed_home());
    }
    Ok(agent)
}

pub(crate) struct KeysetPage<'a, T> {
    pub(crate) items: Vec<&'a T>,
    pub(crate) start: usize,
    pub(crate) total: usize,
    pub(crate) previous_after: Option<Option<&'a RadioId>>,
    pub(crate) next_after: Option<&'a RadioId>,
}

pub(crate) fn project_pages<'a>(
    project: &'a MissionControlProject,
    environment_after: Option<&RadioId>,
    task_after: Option<&MissionControlTaskCursor>,
) -> Result<(KeysetPage<'a, MissionControlEnvironment>, TaskPage<'a>), RadioError> {
    Ok((
        keyset_page(
            project.environments.iter().collect(),
            environment_after,
            MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT,
            |environment| &environment.environment_id,
        )?,
        work_page(project_work_items(project).collect(), task_after)?,
    ))
}

#[derive(Clone, Copy)]
pub(crate) enum WorkItem<'a> {
    Thread(&'a MissionControlAgent),
    Blank(&'a MissionControlBlankTask),
}

impl<'a> WorkItem<'a> {
    pub(crate) fn identity(self) -> MissionControlTaskIdentity {
        match self {
            Self::Thread(agent) => {
                MissionControlTaskIdentity::Thread(agent.codex_thread_id.clone())
            }
            Self::Blank(task) => MissionControlTaskIdentity::Blank(task.destination_id.clone()),
        }
    }

    pub(crate) fn identity_key(self) -> (u8, &'a str) {
        match self {
            Self::Thread(agent) => (0, agent.codex_thread_id.as_str()),
            Self::Blank(task) => (1, task.destination_id.as_str()),
        }
    }

    pub(crate) fn updated_at(self) -> Option<&'a RadioTimestamp> {
        match self {
            Self::Thread(agent) => agent.updated_at.as_ref(),
            Self::Blank(task) => task.updated_at.as_ref(),
        }
    }

    pub(crate) fn environment_id(self) -> Option<&'a RadioId> {
        match self {
            Self::Thread(agent) => Some(&agent.environment_id),
            Self::Blank(task) => task.environment_id.as_ref(),
        }
    }

    pub(crate) fn priority(self) -> u8 {
        match self {
            Self::Thread(agent) => task_priority(agent),
            Self::Blank(task) => blank_task_priority(task),
        }
    }

    pub(crate) fn navigation(
        self,
        project: &'a MissionControlProject,
    ) -> MissionControlNavigationIntent<'a> {
        match self {
            Self::Thread(agent) => MissionControlNavigationIntent::Thread {
                project_id: &project.project_id,
                codex_thread_id: &agent.codex_thread_id,
                request_page: 0,
            },
            Self::Blank(_) => project_intent(project),
        }
    }
}

fn project_work_items(
    project: &MissionControlProject,
) -> impl Iterator<Item = (&MissionControlProject, WorkItem<'_>)> {
    project
        .agents
        .iter()
        .map(WorkItem::Thread)
        .chain(project.blank_tasks.iter().map(WorkItem::Blank))
        .map(move |item| (project, item))
}

pub(crate) struct TaskPage<'a> {
    pub(crate) items: Vec<(&'a MissionControlProject, WorkItem<'a>)>,
    pub(crate) start: usize,
    pub(crate) total: usize,
    pub(crate) previous_after: Option<Option<MissionControlTaskCursor>>,
    pub(crate) next_after: Option<MissionControlTaskCursor>,
}

pub(crate) fn task_view_cursor<'a>(
    intent: &'a MissionControlNavigationIntent<'_>,
) -> (bool, Option<&'a MissionControlTaskCursor>) {
    match intent {
        MissionControlNavigationIntent::NeedsYou { after } => (true, after.as_ref()),
        MissionControlNavigationIntent::AllWork { after } => (false, after.as_ref()),
        _ => (true, None),
    }
}

pub(crate) fn task_page<'a>(
    snapshot: &'a MissionControlSnapshot,
    needs_you: bool,
    after: Option<&MissionControlTaskCursor>,
) -> Result<TaskPage<'a>, RadioError> {
    let items = sorted_projects(snapshot)?
        .into_iter()
        .flat_map(project_work_items)
        .filter(|(_, item)| !needs_you || item.priority() == 0)
        .collect::<Vec<_>>();
    work_page(items, after)
}

fn work_page<'a>(
    mut items: Vec<(&'a MissionControlProject, WorkItem<'a>)>,
    after: Option<&MissionControlTaskCursor>,
) -> Result<TaskPage<'a>, RadioError> {
    sort_tasks(&mut items)?;
    let revision = task_order_revision(&items)?;
    let start = if let Some(after) = after {
        if after.order_revision != revision {
            return Err(stale_page());
        }
        items
            .iter()
            .position(|(project, item)| {
                project.project_id == after.project_id && item.identity() == after.after
            })
            .map(|index| index + 1)
            .ok_or_else(stale_page)?
    } else {
        0
    };
    let total = items.len();
    let end = start.saturating_add(MAX_VISIBLE_AGENTS).min(total);
    let cursor = |index: usize| MissionControlTaskCursor {
        project_id: items[index].0.project_id.clone(),
        after: items[index].1.identity(),
        order_revision: revision.clone(),
    };
    let previous_after = (start > 0).then(|| {
        start
            .saturating_sub(MAX_VISIBLE_AGENTS)
            .checked_sub(1)
            .map(cursor)
    });
    let next_after = (end < total).then(|| cursor(end - 1));
    Ok(TaskPage {
        items: items[start..end].to_vec(),
        start,
        total,
        previous_after,
        next_after,
    })
}

pub(crate) fn task_priority(agent: &MissionControlAgent) -> u8 {
    if agent.attention != MissionControlAttention::None
        || matches!(
            agent.state,
            MissionControlAgentState::Failed | MissionControlAgentState::Unavailable
        )
    {
        0
    } else if agent.state == MissionControlAgentState::Working {
        1
    } else {
        2
    }
}

pub(crate) fn blank_task_priority(task: &MissionControlBlankTask) -> u8 {
    match task.state {
        MissionControlBlankTaskState::Failed | MissionControlBlankTaskState::Unavailable => 0,
        MissionControlBlankTaskState::Starting => 1,
        MissionControlBlankTaskState::Ready => 2,
    }
}

fn sort_tasks(items: &mut [(&MissionControlProject, WorkItem<'_>)]) -> Result<(), RadioError> {
    let mut identities = std::collections::BTreeSet::new();
    if items.iter().any(|(project, item)| {
        !identities.insert((project.project_id.as_str(), item.identity_key()))
    }) {
        return Err(malformed_home());
    }
    items.sort_by(|(left_project, left), (right_project, right)| {
        left.priority()
            .cmp(&right.priority())
            .then_with(|| {
                right
                    .updated_at()
                    .map(RadioTimestamp::instant)
                    .cmp(&left.updated_at().map(RadioTimestamp::instant))
            })
            .then_with(|| {
                left_project
                    .project_id
                    .as_str()
                    .cmp(right_project.project_id.as_str())
            })
            .then_with(|| left.identity_key().cmp(&right.identity_key()))
    });
    Ok(())
}

fn task_order_revision(
    items: &[(&MissionControlProject, WorkItem<'_>)],
) -> Result<Digest, RadioError> {
    let keys = items
        .iter()
        .map(|(project, item)| {
            json!([
                item.priority(),
                item.updated_at().map(|at| at.instant().to_string()),
                project.project_id,
                item.environment_id(),
                item.identity(),
            ])
        })
        .collect::<Vec<_>>();
    Digest::of_json(&json!(keys)).map_err(|_| malformed_home())
}

fn stale_page() -> RadioError {
    RadioError::new(
        RadioErrorCode::ProviderInteraction,
        false,
        "Task order changed or this page is no longer available. Reopen Needs you, All work, or the project to refresh.",
    )
}
fn keyset_page<'a, T>(
    mut items: Vec<&'a T>,
    after: Option<&RadioId>,
    size: usize,
    key: impl Copy + Fn(&T) -> &RadioId,
) -> Result<KeysetPage<'a, T>, RadioError> {
    items.sort_by(|left, right| key(left).as_str().cmp(key(right).as_str()));
    if items.windows(2).any(|pair| key(pair[0]) == key(pair[1])) {
        return Err(malformed_home());
    }
    let start = after.map_or(Ok(0), |after| {
        items
            .binary_search_by(|item| key(item).as_str().cmp(after.as_str()))
            .map(|index| index + 1)
            .map_err(|_| malformed_home())
    })?;
    let end = start.saturating_add(size).min(items.len());
    let previous_after = (start > 0).then(|| {
        start
            .saturating_sub(size)
            .checked_sub(1)
            .map(|index| key(items[index]))
    });
    let next_after = (end < items.len()).then(|| key(items[end - 1]));
    let total = items.len();
    Ok(KeysetPage {
        items: items[start..end].to_vec(),
        start,
        total,
        previous_after,
        next_after,
    })
}

pub(crate) fn mission_control_revision(
    snapshot: &MissionControlSnapshot,
) -> Result<Digest, RadioError> {
    // Replacing a request can preserve all descriptive fields. Include its
    // exact selection in the refresh revision without serializing the token
    // into the descriptive snapshot or retaining a second request body.
    let correlations = snapshot
        .projects
        .iter()
        .flat_map(|project| &project.agents)
        .flat_map(|agent| &agent.pending_requests)
        .map(|request| request.interaction_correlation_ref.as_str())
        .collect::<Vec<_>>();
    let selection_revision = Digest::of_json(&json!(correlations)).map_err(|_| malformed_home())?;
    serde_json::to_value((snapshot, selection_revision))
        .map_err(|_| malformed_home())
        .and_then(|value| {
            Digest::of_json(&value).map_err(|_| {
                RadioError::new(
                    RadioErrorCode::Integrity,
                    false,
                    "Mission Control state cannot be canonicalized",
                )
            })
        })
}

const fn agent_state_label(state: MissionControlAgentState) -> &'static str {
    match state {
        MissionControlAgentState::Working => "Working",
        MissionControlAgentState::Idle => "Idle",
        MissionControlAgentState::Waiting => "Waiting",
        MissionControlAgentState::Failed => "Failed",
        MissionControlAgentState::Completed => "Goal complete",
        MissionControlAgentState::ReplyReady => "Reply ready",
        MissionControlAgentState::Unavailable => "Unavailable",
    }
}

pub(crate) const fn task_state_label(agent: &MissionControlAgent) -> &'static str {
    match agent.attention {
        MissionControlAttention::Approval => "Approval needed",
        MissionControlAttention::Question => "Answer needed",
        MissionControlAttention::Blocked => "Blocked",
        MissionControlAttention::None => agent_state_label(agent.state),
    }
}

pub(crate) fn malformed_home() -> RadioError {
    RadioError::new(
        RadioErrorCode::ProviderInteraction,
        false,
        "Mission Control projection exceeds its fixed bounds",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slack::*;
    use crate::slack_render::*;
    use std::collections::BTreeSet;

    fn timestamp(value: &str) -> RadioTimestamp {
        RadioTimestamp::new(value).unwrap()
    }

    fn sample_agent(index: usize) -> MissionControlAgent {
        MissionControlAgent {
            status_correlation: RadioId::new(format!("status-{index:03}")).unwrap(),
            fork_correlation: RadioId::new(format!("fork-{index:03}")).unwrap(),
            models_correlation: RadioId::new(format!("models-{index:03}")).unwrap(),
            archive_correlation: RadioId::new(format!("archive-{index:03}")).unwrap(),
            steer_interaction_correlation_ref: None,
            interrupt_interaction_correlation_ref: None,
            environment_id: RadioId::new("environment-000").unwrap(),
            codex_thread_id: RadioId::new(format!("thread-{index:03}")).unwrap(),
            shared_environment: false,
            title: Some(format!("Task {index:03}")),
            state: MissionControlAgentState::Idle,
            attention: MissionControlAttention::None,
            pending_requests: Vec::new(),
            pending_request_count: 0,
            objective: Some(format!("Objective {index:03}")),
            current_step: Some(format!("Current {index:03}")),
            blocker: None,
            latest: Some(format!("Latest {index:03}")),
            next_step: Some(format!("Next {index:03}")),
            model: Some("model".to_owned()),
            effort: Some("medium".to_owned()),
            updated_at: None,
        }
    }

    fn sample_project(
        index: usize,
        environment_count: usize,
        agent_count: usize,
    ) -> MissionControlProject {
        MissionControlProject {
            project_id: RadioId::new(format!("project-{index:03}")).unwrap(),
            display_name: format!("Project {index:03}"),
            environment_count,
            environments: (0..environment_count)
                .map(|index| MissionControlEnvironment {
                    environment_id: RadioId::new(format!("environment-{index:03}")).unwrap(),
                    state: MissionControlEnvironmentState::Available,
                    is_default: index == 0,
                    chooser_correlation: None,
                    lifecycle_registered: false,
                    stop_correlation: None,
                    restart_correlation: None,
                    delete_correlation: None,
                })
                .collect(),
            last_update: None,
            live_session_count: environment_count,
            notification_policy: ProjectNotificationPolicy::NeedsAttention,
            show_slack_progress: false,
            notification_choices: None,
            threads: MissionControlThreadCounts {
                idle: agent_count,
                ..Default::default()
            },
            agents: (0..agent_count).map(sample_agent).collect(),
            blank_tasks: Vec::new(),
        }
    }

    fn snapshot(projects: Vec<MissionControlProject>) -> MissionControlSnapshot {
        MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: true,
            notification_control_revision: 0,
            projects,
        }
    }

    fn render_view(
        snapshot: &MissionControlSnapshot,
        intent: MissionControlNavigationIntent<'_>,
    ) -> Value {
        render_with_links(snapshot, intent, &[], None)
    }

    fn render_with_links(
        snapshot: &MissionControlSnapshot,
        intent: MissionControlNavigationIntent<'_>,
        links: &[MissionControlTaskLink<'_>],
        conversation_url: Option<&str>,
    ) -> Value {
        render_with_blank_links(snapshot, intent, links, &[], conversation_url)
    }

    fn render_with_blank_links(
        snapshot: &MissionControlSnapshot,
        intent: MissionControlNavigationIntent<'_>,
        links: &[MissionControlTaskLink<'_>],
        blank_task_links: &[MissionControlBlankTaskLink<'_>],
        conversation_url: Option<&str>,
    ) -> Value {
        let navigation = mission_control_navigation_intents(snapshot, intent.clone())
            .unwrap()
            .into_iter()
            .enumerate()
            .map(|(index, intent)| MissionControlNavigation {
                intent,
                opaque_value: RadioId::new(format!("navigation-{index}")).unwrap(),
            })
            .collect::<Vec<_>>();
        let observed_at = timestamp("2026-09-05T12:00:00Z");
        let view = render_slack_app_home(
            snapshot,
            MissionControlView {
                intent,
                navigation: &navigation,
                conversation_url,
                observed_at: &observed_at,
                task_links: links,
                blank_task_links,
                new_task_correlation: None,
            },
        )
        .unwrap();
        validate_slack_app_home(&view).unwrap();
        for block in view["blocks"].as_array().unwrap() {
            let mut ids = BTreeSet::new();
            for action in block["elements"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(block.get("accessory"))
            {
                if let Some(id) = action["action_id"].as_str() {
                    assert!(ids.insert(id), "duplicate action id {id}");
                }
            }
        }
        view
    }

    #[test]
    fn new_task_home_launcher_keeps_global_and_exact_project_entry_points_distinct() {
        let snapshot = snapshot(vec![sample_project(0, 1, 0)]);
        let correlation = RadioId::new(format!("mcc.{}", "a".repeat(79))).unwrap();
        let observed_at = timestamp("2026-09-05T12:00:00Z");
        for (intent, expected_action) in [
            (
                MissionControlNavigationIntent::Overview,
                MISSION_CONTROL_NEW_TASK_ACTION_ID,
            ),
            (
                project_intent(&snapshot.projects[0]),
                MISSION_CONTROL_NEW_PROJECT_TASK_ACTION_ID,
            ),
        ] {
            let navigation = mission_control_navigation_intents(&snapshot, intent.clone())
                .unwrap()
                .into_iter()
                .enumerate()
                .map(|(index, intent)| MissionControlNavigation {
                    intent,
                    opaque_value: RadioId::new(format!("navigation-{index}")).unwrap(),
                })
                .collect::<Vec<_>>();
            let rendered = render_slack_app_home(
                &snapshot,
                MissionControlView {
                    intent,
                    navigation: &navigation,
                    conversation_url: None,
                    observed_at: &observed_at,
                    task_links: &[],
                    blank_task_links: &[],
                    new_task_correlation: Some(&correlation),
                },
            )
            .unwrap();
            let button = &rendered["blocks"][1]["elements"][0];
            assert_eq!(button["text"]["text"], "New task");
            assert_eq!(button["action_id"], expected_action);
            assert_eq!(button["value"], correlation.as_str());
            validate_slack_app_home(&rendered).unwrap();
        }
    }

    fn sample_blank_task(
        index: usize,
        state: MissionControlBlankTaskState,
    ) -> MissionControlBlankTask {
        MissionControlBlankTask {
            destination_id: RadioId::new(format!("reserved-{index:03}")).unwrap(),
            environment_id: Some(RadioId::new("environment-000").unwrap()),
            state,
            detail: format!("Creation progress {index:03}"),
            updated_at: None,
        }
    }

    #[test]
    fn blank_tasks_show_startup_and_ready_without_a_codex_thread_or_agent_controls() {
        let mut project = sample_project(0, 0, 0);
        project.blank_tasks = [
            MissionControlBlankTaskState::Starting,
            MissionControlBlankTaskState::Ready,
            MissionControlBlankTaskState::Failed,
            MissionControlBlankTaskState::Unavailable,
        ]
        .into_iter()
        .enumerate()
        .map(|(index, state)| sample_blank_task(index, state))
        .collect();
        project.blank_tasks[0].environment_id = None;
        project.blank_tasks[1].detail = "Ready <workspace> & source".to_owned();
        let snapshot = snapshot(vec![project]);
        let all_work = MissionControlNavigationIntent::AllWork { after: None };
        let visible = visible_mission_control_blank_tasks(&snapshot, &all_work).unwrap();
        assert_eq!(visible.len(), 4);
        assert!(
            visible_mission_control_tasks(&snapshot, &all_work)
                .unwrap()
                .is_empty()
        );
        assert!(
            mission_control_navigation_intents(&snapshot, all_work.clone())
                .unwrap()
                .iter()
                .all(|intent| !matches!(intent, MissionControlNavigationIntent::Thread { .. }))
        );
        let view = render_view(&snapshot, all_work);
        let rendered = text(&view);
        assert!(rendered.contains("*Starting*"));
        assert!(rendered.contains("*Ready*"));
        assert!(rendered.contains("*Setup failed*"));
        assert!(rendered.contains("*Unavailable*"));
        assert!(rendered.contains("Ready &lt;workspace&gt; &amp; source"));
        assert!(rendered.contains("Send your first message in the task conversation to begin."));
        assert!(!has_action(&view, MISSION_CONTROL_MORE_ACTION_ID));
        assert!(!has_action(&view, MISSION_CONTROL_STEER_ACTION_ID));
        assert!(!has_action(&view, MISSION_CONTROL_INTERRUPT_ACTION_ID));
        let needs_you = visible_mission_control_blank_tasks(
            &snapshot,
            &MissionControlNavigationIntent::Overview,
        )
        .unwrap();
        assert_eq!(
            needs_you
                .iter()
                .map(|(_, task)| task.state)
                .collect::<Vec<_>>(),
            vec![
                MissionControlBlankTaskState::Failed,
                MissionControlBlankTaskState::Unavailable
            ]
        );
        let project_view = render_view(&snapshot, project_intent(&snapshot.projects[0]));
        assert!(
            text(&project_view)
                .contains("New tasks: 1 starting · 1 ready · 1 setup failed · 1 unavailable")
        );
    }

    #[test]
    fn blank_and_real_destinations_use_separate_exact_links_even_when_ids_match() {
        let mut project = sample_project(0, 1, 1);
        let mut blank = sample_blank_task(0, MissionControlBlankTaskState::Ready);
        blank.destination_id = project.agents[0].codex_thread_id.clone();
        project.blank_tasks.push(blank);
        let snapshot = snapshot(vec![project]);
        let project = &snapshot.projects[0];
        let real_url = "https://workspace.slack.com/archives/C123/p1750000000000001";
        let blank_url = "https://workspace.slack.com/archives/C123/p1750000000000002";
        let real_links = [MissionControlTaskLink {
            project_id: &project.project_id,
            codex_thread_id: &project.agents[0].codex_thread_id,
            url: real_url,
        }];
        let blank_links = [MissionControlBlankTaskLink {
            project_id: &project.project_id,
            destination_id: &project.blank_tasks[0].destination_id,
            url: blank_url,
        }];
        let intent = MissionControlNavigationIntent::AllWork { after: None };
        let view =
            render_with_blank_links(&snapshot, intent.clone(), &real_links, &blank_links, None);
        let blocks = view["blocks"].as_array().unwrap();
        let blank_row = blocks
            .iter()
            .find(|block| {
                block["text"]["text"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("*New task*"))
            })
            .unwrap();
        assert_eq!(blank_row["accessory"]["url"], blank_url);
        let real_row = blocks
            .iter()
            .find(|block| {
                block["text"]["text"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("*Objective 000*"))
            })
            .unwrap();
        assert_eq!(real_row["accessory"]["url"], real_url);
        assert_eq!(
            visible_mission_control_tasks(&snapshot, &intent)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            visible_mission_control_blank_tasks(&snapshot, &intent)
                .unwrap()
                .len(),
            1
        );
        let view = render_with_links(&snapshot, intent, &real_links, None);
        assert_eq!(
            actions(&view)
                .iter()
                .filter(|action| action.get("url").is_some())
                .count(),
            1
        );
    }

    #[test]
    fn mixed_pages_visit_each_typed_destination_once_and_bound_visible_link_work() {
        let snapshot = snapshot(
            (0..2)
                .map(|index| {
                    let mut project = sample_project(index, 1, 28);
                    project.blank_tasks = (0..27)
                        .map(|index| {
                            sample_blank_task(index, MissionControlBlankTaskState::Starting)
                        })
                        .collect();
                    project
                })
                .collect(),
        );
        let expected = snapshot
            .projects
            .iter()
            .flat_map(project_work_items)
            .map(|(project, item)| (project.project_id.clone(), item.identity()))
            .collect::<BTreeSet<_>>();
        let mut seen = BTreeSet::new();
        let mut after = None;
        let mut blank_cursor_seen = false;
        loop {
            let intent = MissionControlNavigationIntent::AllWork {
                after: after.clone(),
            };
            let page = task_page(&snapshot, false, after.as_ref()).unwrap();
            let real = visible_mission_control_tasks(&snapshot, &intent).unwrap();
            let blank = visible_mission_control_blank_tasks(&snapshot, &intent).unwrap();
            assert_eq!(real.len() + blank.len(), page.items.len());
            assert!(page.items.len() <= MAX_VISIBLE_AGENTS);
            let rendered = render_view(&snapshot, intent);
            validate_slack_app_home(&rendered).unwrap();
            for (project, item) in page.items {
                assert!(seen.insert((project.project_id.clone(), item.identity())));
            }
            if let Some(cursor) = &page.next_after {
                blank_cursor_seen |= matches!(cursor.after, MissionControlTaskIdentity::Blank(_));
                let encoded = serde_json::to_value(cursor).unwrap();
                assert!(matches!(
                    encoded["after"]["kind"].as_str(),
                    Some("thread" | "blank")
                ));
            }
            after = page.next_after;
            if after.is_none() {
                break;
            }
        }
        assert_eq!(seen, expected);
        assert!(blank_cursor_seen);
        for project in &snapshot.projects {
            let mut after = None;
            let mut seen = BTreeSet::new();
            loop {
                let (_, page) = project_pages(project, None, after.as_ref()).unwrap();
                let intent = MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after: None,
                    task_after: after.clone(),
                };
                render_view(&snapshot, intent);
                for (_, item) in page.items {
                    assert!(seen.insert(item.identity()));
                }
                after = page.next_after;
                if after.is_none() {
                    break;
                }
            }
            assert_eq!(seen.len(), 55);
        }
    }

    #[test]
    fn blank_task_cursor_rejects_replaced_state_environment_or_destination() {
        let mut project = sample_project(0, 1, 0);
        project.blank_tasks = (0..27)
            .map(|index| sample_blank_task(index, MissionControlBlankTaskState::Starting))
            .collect();
        let original = snapshot(vec![project]);
        let cursor = task_page(&original, false, None)
            .unwrap()
            .next_after
            .unwrap();
        assert!(matches!(cursor.after, MissionControlTaskIdentity::Blank(_)));
        for change in 0..4 {
            let mut changed = original.clone();
            match change {
                0 => changed.projects[0].blank_tasks[0].state = MissionControlBlankTaskState::Ready,
                1 => {
                    changed.projects[0].blank_tasks[0].environment_id =
                        Some(RadioId::new("replacement-environment").unwrap())
                }
                2 => {
                    changed.projects[0].blank_tasks[0].updated_at =
                        Some(timestamp("2026-09-05T11:59:00Z"))
                }
                _ => {
                    changed.projects[0].blank_tasks.remove(23);
                }
            }
            assert!(task_page(&changed, false, Some(&cursor)).is_err());
        }
    }

    fn text(view: &Value) -> String {
        fn visit(value: &Value, result: &mut Vec<String>) {
            match value {
                Value::String(value) => result.push(value.clone()),
                Value::Array(values) => values.iter().for_each(|value| visit(value, result)),
                Value::Object(values) => values.values().for_each(|value| visit(value, result)),
                _ => {}
            }
        }
        let mut result = Vec::new();
        visit(view, &mut result);
        result.join("\n")
    }

    fn actions(view: &Value) -> Vec<&Value> {
        view["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|block| {
                block["elements"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .chain(block.get("accessory"))
            })
            .filter(|value| value.get("action_id").is_some())
            .collect()
    }

    fn has_action(view: &Value, action_id: &str) -> bool {
        actions(view)
            .iter()
            .any(|value| value["action_id"] == action_id)
    }

    fn notification_choices() -> Vec<MissionControlNotificationChoice> {
        ProjectPreference::choices()
            .enumerate()
            .map(|(index, selection)| MissionControlNotificationChoice {
                selection,
                correlation: RadioId::new(format!("{index}{}", "x".repeat(127))).unwrap(),
            })
            .collect()
    }

    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: preferences depend on
    // project authority, not on an available environment, task, or Controller.
    #[test]
    fn project_notification_selector_preserves_saved_policy_and_exact_choices() {
        for (selected, policy) in ProjectNotificationPolicy::ALL.into_iter().enumerate() {
            for environment_count in [0, 1] {
                let mut project = sample_project(0, environment_count, 0);
                for environment in &mut project.environments {
                    environment.state = MissionControlEnvironmentState::Unavailable;
                }
                project.notification_policy = policy;
                project.show_slack_progress = environment_count != 0;
                project.notification_choices = Some(notification_choices());
                let mut snapshot = snapshot(vec![project]);
                snapshot.runtime_controller_available = false;
                let view = render_view(&snapshot, project_intent(&snapshot.projects[0]));
                let selectors = actions(&view)
                    .into_iter()
                    .filter(|action| {
                        action["action_id"] == MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID
                    })
                    .collect::<Vec<_>>();
                assert_eq!(selectors.len(), 2);
                let progress = selectors[1];
                assert_eq!(
                    progress["placeholder"]["text"],
                    "Show Codex progress in Slack"
                );
                let options = progress["options"].as_array().unwrap();
                assert_eq!(options.len(), 2);
                for (index, label) in ["Off", "On"].into_iter().enumerate() {
                    assert_eq!(options[index]["text"]["text"], label);
                    assert_eq!(
                        options[index]["value"],
                        notification_choices()[3 + index].correlation.as_str()
                    );
                }
                assert_eq!(
                    progress["initial_option"],
                    options[usize::from(environment_count != 0)]
                );
                let selector = selectors[0];
                assert_eq!(selector["type"], "static_select");
                let options = selector["options"].as_array().unwrap();
                assert_eq!(options.len(), 3);
                for (index, label) in ["Off", "Needs attention", "Attention and completion"]
                    .into_iter()
                    .enumerate()
                {
                    assert_eq!(options[index]["text"]["text"], label);
                    let value = options[index]["value"].as_str().unwrap();
                    assert_eq!(value, notification_choices()[index].correlation.as_str());
                    assert!(value.chars().count() <= 150);
                }
                assert_eq!(selector["initial_option"], options[selected]);
            }
        }
    }

    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: a disabled Radio
    // connection or absent authority is display-only, even with a saved policy.
    #[test]
    fn notification_policy_remains_visible_without_editing_authority() {
        for radio_enabled in [false, true] {
            let mut project = sample_project(0, 0, 0);
            project.notification_policy = ProjectNotificationPolicy::Off;
            // A stale descriptor must not override the disabled-mode projection.
            project.notification_choices = (!radio_enabled).then(notification_choices);
            let mut snapshot = snapshot(vec![project]);
            snapshot.radio_enabled = radio_enabled;
            let view = render_view(&snapshot, project_intent(&snapshot.projects[0]));
            assert!(!has_action(
                &view,
                MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID
            ));
            assert!(text(&view).contains("Notifications: Off"));
            if !radio_enabled {
                assert!(
                    text(&view).contains("Enable it locally to change notifications from Slack.")
                );
            }
        }
    }

    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: Off does not hide
    // pending attention, and the selector preserves the existing Home budget.
    #[test]
    fn notification_controls_preserve_needs_you_and_project_block_bounds() {
        let mut project = sample_project(0, 19, 53);
        project.notification_choices = Some(notification_choices());
        project.agents[0].attention = MissionControlAttention::Question;
        for policy in ProjectNotificationPolicy::ALL {
            project.notification_policy = policy;
            let snapshot = snapshot(vec![project.clone()]);
            let needs_you = render_view(&snapshot, MissionControlNavigationIntent::Overview);
            assert!(text(&needs_you).contains("Objective 000"));
            assert!(text(&needs_you).contains("Answer needed"));
            assert!(!has_action(
                &needs_you,
                MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID
            ));
            let detail = render_view(&snapshot, project_intent(&snapshot.projects[0]));
            assert!(has_action(
                &detail,
                MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID
            ));
            assert!(detail["blocks"].as_array().unwrap().len() <= MAX_HOME_BLOCKS);
        }
    }

    #[test]
    fn notification_revision_refreshes_same_policy_without_serializing_choice_tokens() {
        let mut original = snapshot(vec![sample_project(0, 0, 0)]);
        original.projects[0].notification_choices = Some(notification_choices());
        let serialized = serde_json::to_string(&original).unwrap();
        assert!(!serialized.contains("notification_choices"));
        assert!(!serialized.contains(notification_choices()[0].correlation.as_str()));
        let revision = mission_control_revision(&original).unwrap();
        let mut changed = original.clone();
        changed.projects[0].notification_choices.as_mut().unwrap()[0].correlation =
            RadioId::new("fresh-notification-choice").unwrap();
        assert_eq!(revision, mission_control_revision(&changed).unwrap());
        changed.notification_control_revision += 1;
        assert_ne!(revision, mission_control_revision(&changed).unwrap());
    }

    #[test]
    fn notification_selector_rejects_ambiguous_policies_and_correlations() {
        let snapshot = snapshot(vec![sample_project(0, 0, 0)]);
        for duplicate_policy in [false, true] {
            let mut project = snapshot.projects[0].clone();
            let mut choices = notification_choices();
            if duplicate_policy {
                choices[1].selection = choices[0].selection;
            } else {
                choices[1].correlation = choices[0].correlation.clone();
            }
            project.notification_choices = Some(choices);
            assert!(
                project_preference_control(
                    &snapshot,
                    &project,
                    ProjectPreference::Notifications(project.notification_policy)
                )
                .is_err()
            );
        }
    }

    fn pending_request(
        kind: MissionControlPendingRequestKind,
        index: usize,
    ) -> MissionControlPendingRequest {
        MissionControlPendingRequest {
            kind,
            preview: format!("Supplied request text {index}"),
            interaction_correlation_ref: OpaqueRef::new(format!(
                "pending-request-correlation-{index}"
            ))
            .unwrap(),
        }
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: Home launchers preserve
    // the current exact selection and keep the existing row/block budget.
    #[test]
    fn single_pending_request_has_exact_home_and_detail_launchers() {
        for (kind, action_id, label) in [
            (
                MissionControlPendingRequestKind::Question,
                MISSION_CONTROL_ANSWER_ACTION_ID,
                "Answer",
            ),
            (
                MissionControlPendingRequestKind::Approval,
                MISSION_CONTROL_REVIEW_ACTION_ID,
                "Review",
            ),
        ] {
            let mut project = sample_project(0, 1, MAX_VISIBLE_AGENTS);
            for (index, agent) in project.agents.iter_mut().enumerate() {
                agent.state = MissionControlAgentState::Working;
                agent.attention = match kind {
                    MissionControlPendingRequestKind::Question => MissionControlAttention::Question,
                    MissionControlPendingRequestKind::Approval => MissionControlAttention::Approval,
                };
                let mut request = pending_request(kind, index);
                request.interaction_correlation_ref =
                    OpaqueRef::new(format!("{index:04}{}", "x".repeat(1020))).unwrap();
                agent.pending_requests = vec![request];
                agent.pending_request_count = 1;
            }
            let snapshot = snapshot(vec![project]);
            let project = &snapshot.projects[0];
            let url = "https://workspace.slack.com/archives/C123/p1750000000000001";
            let links = [MissionControlTaskLink {
                project_id: &project.project_id,
                codex_thread_id: &project.agents[0].codex_thread_id,
                url,
            }];
            let row = render_with_links(
                &snapshot,
                MissionControlNavigationIntent::Overview,
                &links,
                None,
            );
            assert!(row["blocks"].as_array().unwrap().len() <= 2 * MAX_VISIBLE_AGENTS + 5);
            let launchers = actions(&row)
                .into_iter()
                .filter(|action| action["action_id"] == action_id)
                .collect::<Vec<_>>();
            assert_eq!(launchers.len(), MAX_VISIBLE_AGENTS);
            for agent in &project.agents {
                let correlation = agent.pending_requests[0]
                    .interaction_correlation_ref
                    .as_str();
                let launcher = launchers
                    .iter()
                    .find(|action| action["value"] == correlation)
                    .unwrap();
                assert_eq!(launcher["text"]["text"], label);
                assert!(launcher.get("url").is_none());
            }
            assert!(
                actions(&row).iter().any(|action| {
                    action["text"]["text"] == "Open task" && action["url"] == url
                })
            );
            let detail = render_view(
                &snapshot,
                MissionControlNavigationIntent::Thread {
                    project_id: &project.project_id,
                    codex_thread_id: &project.agents[0].codex_thread_id,
                    request_page: 0,
                },
            );
            let detail_actions = actions(&detail);
            let launcher = detail_actions
                .iter()
                .find(|action| action["action_id"] == action_id)
                .unwrap();
            assert_eq!(
                launcher["value"],
                project.agents[0].pending_requests[0]
                    .interaction_correlation_ref
                    .as_str()
            );
            assert!(text(&detail).contains("Supplied request text 0"));
        }
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: equal text cannot
    // choose a request; several pending requests require explicit selection.
    #[test]
    fn multiple_pending_requests_navigate_to_bounded_explicit_selection() {
        let mut project = sample_project(0, 1, 1);
        let agent = &mut project.agents[0];
        agent.attention = MissionControlAttention::Question;
        agent.pending_request_count = 10;
        agent.pending_requests = (0..PENDING_REQUEST_PAGE_SIZE)
            .map(|index| {
                let kind = if index % 2 == 0 {
                    MissionControlPendingRequestKind::Question
                } else {
                    MissionControlPendingRequestKind::Approval
                };
                let mut request = pending_request(kind, index);
                request.preview = "<&@channel".repeat(24);
                request
            })
            .collect();
        let mut snapshot = snapshot(vec![project]);
        for reverse in [false, true] {
            if reverse {
                snapshot.projects[0].agents[0].pending_requests.reverse();
            }
            let project = &snapshot.projects[0];
            let intent = MissionControlNavigationIntent::Thread {
                project_id: &project.project_id,
                codex_thread_id: &project.agents[0].codex_thread_id,
                request_page: 0,
            };
            let row = render_view(&snapshot, MissionControlNavigationIntent::Overview);
            assert!(!has_action(&row, MISSION_CONTROL_ANSWER_ACTION_ID));
            assert!(!has_action(&row, MISSION_CONTROL_REVIEW_ACTION_ID));
            assert!(actions(&row).iter().any(|action| {
                action["text"]["text"] == "Review requests"
                    && action["action_id"] == MISSION_CONTROL_NAVIGATION_ACTION_ID
            }));
            let detail = render_view(&snapshot, intent);
            let detail_actions = actions(&detail);
            let launchers = detail_actions
                .iter()
                .filter(|action| {
                    action["action_id"] == MISSION_CONTROL_ANSWER_ACTION_ID
                        || action["action_id"] == MISSION_CONTROL_REVIEW_ACTION_ID
                })
                .collect::<Vec<_>>();
            assert_eq!(launchers.len(), PENDING_REQUEST_PAGE_SIZE);
            for request in &project.agents[0].pending_requests {
                let launcher = launchers
                    .iter()
                    .find(|action| action["value"] == request.interaction_correlation_ref.as_str())
                    .unwrap();
                let expected_action = match request.kind {
                    MissionControlPendingRequestKind::Question => MISSION_CONTROL_ANSWER_ACTION_ID,
                    MissionControlPendingRequestKind::Approval => MISSION_CONTROL_REVIEW_ACTION_ID,
                };
                assert_eq!(launcher["action_id"], expected_action);
            }
            let rendered = text(&detail);
            assert!(rendered.contains("Request display unavailable for 2 pending requests"));
            assert!(rendered.contains("Question"));
            assert!(rendered.contains("Approval"));
            assert!(rendered.contains("&lt;&amp;@\u{200b}channel"));
            assert!(!rendered.contains("<&@channel"));
            assert!(detail["blocks"].as_array().unwrap().len() < MAX_HOME_BLOCKS);
        }
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: missing/expired
    // display eligibility preserves descriptive attention and exact recovery.
    #[test]
    fn unavailable_pending_display_keeps_attention_without_a_launcher() {
        for empty_preview in [false, true] {
            let mut project = sample_project(0, 1, 1);
            let agent = &mut project.agents[0];
            agent.attention = MissionControlAttention::Question;
            agent.pending_request_count = 1;
            if empty_preview {
                let mut request = pending_request(MissionControlPendingRequestKind::Question, 0);
                request.preview = " \n\t".to_owned();
                agent.pending_requests.push(request);
            }
            let snapshot = snapshot(vec![project]);
            let project = &snapshot.projects[0];
            let url = "https://workspace.slack.com/archives/C123/p1750000000000001";
            let links = [MissionControlTaskLink {
                project_id: &project.project_id,
                codex_thread_id: &project.agents[0].codex_thread_id,
                url,
            }];
            for (intent, conversation_url) in [
                (MissionControlNavigationIntent::Overview, None),
                (
                    MissionControlNavigationIntent::Thread {
                        project_id: &project.project_id,
                        codex_thread_id: &project.agents[0].codex_thread_id,
                        request_page: 0,
                    },
                    Some(url),
                ),
            ] {
                let view = render_with_links(&snapshot, intent, &links, conversation_url);
                assert!(!has_action(&view, MISSION_CONTROL_ANSWER_ACTION_ID));
                assert!(!has_action(&view, MISSION_CONTROL_REVIEW_ACTION_ID));
                let rendered = text(&view);
                assert!(rendered.contains("Answer needed"));
                assert!(rendered.contains("Request display unavailable for 1 pending request"));
                assert!(actions(&view).iter().any(|action| {
                    action["text"]["text"] == "Open task" && action["url"] == url
                }));
            }
        }
    }

    #[test]
    fn pending_request_replacement_refreshes_home_without_serializing_tokens() {
        let mut original = snapshot(vec![sample_project(0, 1, 1)]);
        original.projects[0].agents[0].pending_request_count = 1;
        original.projects[0].agents[0].pending_requests = vec![pending_request(
            MissionControlPendingRequestKind::Question,
            0,
        )];
        let mut changed = original.clone();
        changed.projects[0].agents[0].pending_requests[0].interaction_correlation_ref =
            OpaqueRef::new("replacement-request-correlation").unwrap();
        assert_eq!(
            serde_json::to_value(&original).unwrap(),
            serde_json::to_value(&changed).unwrap()
        );
        assert_ne!(
            mission_control_revision(&original).unwrap(),
            mission_control_revision(&changed).unwrap()
        );
        assert!(
            !serde_json::to_string(&original)
                .unwrap()
                .contains("pending-request-correlation")
        );
    }

    #[test]
    fn malformed_pending_request_projection_fails_before_rendering_controls() {
        for invalid_count in [true, false] {
            let mut project = sample_project(0, 1, 1);
            let agent = &mut project.agents[0];
            agent.pending_request_count = usize::from(!invalid_count);
            let mut request = pending_request(MissionControlPendingRequestKind::Question, 0);
            if !invalid_count {
                request.preview = "x".repeat(241);
            }
            agent.pending_requests.push(request);
            let snapshot = snapshot(vec![project]);
            let project = &snapshot.projects[0];
            let intent = MissionControlNavigationIntent::Thread {
                project_id: &project.project_id,
                codex_thread_id: &project.agents[0].codex_thread_id,
                request_page: 0,
            };
            assert!(mission_control_navigation_intents(&snapshot, intent).is_err());
        }
    }

    #[test]
    fn every_open_question_has_an_exact_launcher_across_home_pages() {
        let mut project = sample_project(0, 1, 1);
        let agent = &mut project.agents[0];
        agent.pending_request_count = 19;
        agent.pending_requests = (0..19)
            .map(|i| pending_request(MissionControlPendingRequestKind::Question, i))
            .collect();
        let snapshot = snapshot(vec![project]);
        let project = &snapshot.projects[0];
        let agent = &project.agents[0];
        let mut seen = Vec::new();
        for page in 0..3 {
            let intent = MissionControlNavigationIntent::Thread {
                project_id: &project.project_id,
                codex_thread_id: &agent.codex_thread_id,
                request_page: page,
            };
            let view = render_view(&snapshot, intent);
            let controls = actions(&view);
            assert_eq!(
                controls
                    .iter()
                    .any(|a| a["text"]["text"] == "More requests"),
                page < 2
            );
            assert_eq!(
                controls
                    .iter()
                    .any(|a| a["text"]["text"] == "Previous requests"),
                page > 0
            );
            seen.extend(
                controls
                    .iter()
                    .filter(|a| a["action_id"] == MISSION_CONTROL_ANSWER_ACTION_ID)
                    .map(|a| a["value"].as_str().unwrap().to_owned()),
            );
        }
        assert_eq!(
            seen,
            agent
                .pending_requests
                .iter()
                .map(|r| r.interaction_correlation_ref.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn initial_needs_you_uses_authoritative_attention_independent_of_notifications() {
        let mut project = sample_project(0, 1, 8);
        project.notification_policy = ProjectNotificationPolicy::Off;
        project.agents[0].state = MissionControlAgentState::Working;
        project.agents[0].attention = MissionControlAttention::Question;
        project.agents[0].blocker = Some("Choose the deployment target".into());
        project.agents[1].state = MissionControlAgentState::Working;
        project.agents[1].attention = MissionControlAttention::Approval;
        project.agents[2].attention = MissionControlAttention::Blocked;
        project.agents[3].state = MissionControlAgentState::Failed;
        project.agents[4].state = MissionControlAgentState::Unavailable;
        project.agents[5].state = MissionControlAgentState::Working;
        project.agents[6].state = MissionControlAgentState::Waiting;
        project.agents[7].state = MissionControlAgentState::ReplyReady;
        let snapshot = snapshot(vec![project]);
        let view = render_view(&snapshot, MissionControlNavigationIntent::Overview);
        let rendered = text(&view);
        for index in 0..5 {
            assert!(rendered.contains(&format!("Objective {index:03}")));
        }
        for index in 5..8 {
            assert!(!rendered.contains(&format!("Objective {index:03}")));
        }
        assert!(rendered.contains("Answer needed"));
        assert!(rendered.contains("Choose the deployment target"));
        assert!(rendered.contains("Approval needed"));
        assert!(rendered.contains("Blocked"));
        assert!(!rendered.contains("*Working*"));
        assert!(rendered.contains("Needs you: 1-5 of 5"));
        assert_eq!(view["blocks"][0]["text"]["text"], "Your work");
        let tabs = &view["blocks"][1]["elements"];
        assert_eq!(tabs[0]["text"]["text"], "Needs you");
        assert_eq!(tabs[1]["text"]["text"], "All work");
        assert_eq!(tabs[2]["text"]["text"], "Projects");
        assert_eq!(tabs[0]["style"], "primary");
        assert_eq!(
            view["blocks"][2]["elements"][0]["text"],
            "Needs you: 1-5 of 5"
        );
        assert!(
            view["blocks"][3]["text"]["text"]
                .as_str()
                .unwrap()
                .starts_with("*Objective 000*")
        );
    }

    #[test]
    fn all_work_orders_attention_then_working_then_recent_activity_and_immutable_ids() {
        let mut a = sample_project(0, 1, 4);
        let mut b = sample_project(1, 1, 4);
        a.display_name = "Same name".into();
        b.display_name = a.display_name.clone();
        for project in [&mut a, &mut b] {
            project.agents[0].updated_at = Some(timestamp("2026-09-05T10:00:00Z"));
            project.agents[1].updated_at = Some(timestamp("2026-09-05T11:00:00+01:00"));
            project.agents[2].state = MissionControlAgentState::Working;
            project.agents[3].attention = MissionControlAttention::Question;
        }
        b.agents[0].updated_at = Some(timestamp("2026-09-05T11:00:00Z"));
        let snapshot = snapshot(vec![b, a]);
        let visible = visible_mission_control_tasks(
            &snapshot,
            &MissionControlNavigationIntent::AllWork { after: None },
        )
        .unwrap();
        let identities = visible
            .iter()
            .map(|(p, a)| (p.project_id.as_str(), a.codex_thread_id.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            identities,
            vec![
                ("project-000", "thread-003"),
                ("project-001", "thread-003"),
                ("project-000", "thread-002"),
                ("project-001", "thread-002"),
                ("project-001", "thread-000"),
                ("project-000", "thread-000"),
                ("project-000", "thread-001"),
                ("project-001", "thread-001"),
            ]
        );
        let project = &snapshot.projects[1];
        let (_, page) = project_pages(project, None, None).unwrap();
        assert_eq!(
            page.items
                .iter()
                .map(|(_, item)| item.identity_key().1)
                .collect::<Vec<_>>(),
            vec!["thread-003", "thread-002", "thread-000", "thread-001"]
        );
    }

    #[test]
    fn navigation_highlights_one_current_view_and_disabled_updates_are_explicit() {
        let mut snapshot = snapshot(vec![sample_project(0, 1, 1)]);
        let project = &snapshot.projects[0];
        let views = [
            (MissionControlNavigationIntent::Overview, "Needs you"),
            (
                MissionControlNavigationIntent::NeedsYou { after: None },
                "Needs you",
            ),
            (
                MissionControlNavigationIntent::AllWork { after: None },
                "All work",
            ),
            (MissionControlNavigationIntent::Projects, "Projects"),
            (project_intent(project), "Projects"),
            (
                MissionControlNavigationIntent::Thread {
                    project_id: &project.project_id,
                    codex_thread_id: &project.agents[0].codex_thread_id,
                    request_page: 0,
                },
                "All work",
            ),
        ];
        for (intent, label) in views {
            let view = render_view(&snapshot, intent);
            let selected = view["blocks"][1]["elements"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|action| action["style"] == "primary")
                .collect::<Vec<_>>();
            assert_eq!(selected.len(), 1);
            assert_eq!(selected[0]["text"]["text"], label);
        }
        snapshot.radio_enabled = false;
        let disabled = render_view(&snapshot, MissionControlNavigationIntent::Overview);
        assert_eq!(disabled["blocks"][0]["text"]["text"], "Your work");
        assert_eq!(
            disabled["blocks"][1]["elements"][0]["text"],
            "Task updates are disabled. Open Projects for connection details."
        );
    }

    #[test]
    fn project_cards_summarize_tasks_and_default_environment_labels_use_exact_facts() {
        let mut project = sample_project(0, 2, 5);
        project.agents[0].state = MissionControlAgentState::Working;
        project.agents[0].attention = MissionControlAttention::Question;
        project.agents[1].state = MissionControlAgentState::Working;
        project.agents[2].state = MissionControlAgentState::Failed;
        project.agents[3].attention = MissionControlAttention::Blocked;
        project.notification_policy = ProjectNotificationPolicy::Off;
        assert_eq!(
            project_overview_card(&project)["text"]["text"],
            "*Project 000*\n5 tasks · Needs you: 3 · Working: 1\n2 environments · Notifications: Off"
        );
        assert_eq!(
            compact_environment_label(&project, &project.agents[0]),
            "Default environment"
        );
        project.agents[1].environment_id = project.environments[1].environment_id.clone();
        assert_eq!(
            compact_environment_label(&project, &project.agents[1]),
            "environment-001"
        );
        project.agents[2].environment_id = RadioId::new("environment-unregistered").unwrap();
        assert_eq!(
            compact_environment_label(&project, &project.agents[2]),
            "environment-unregistered"
        );
        let exact_environment_id = RadioId::new("e".repeat(256)).unwrap();
        project.environments[0].environment_id = exact_environment_id.clone();
        project.agents[0].environment_id = exact_environment_id.clone();
        project.agents[0].updated_at = Some(timestamp("2026-09-05T11:59:00Z"));
        let snapshot = snapshot(vec![project]);
        let project = &snapshot.projects[0];
        let work = render_view(
            &snapshot,
            MissionControlNavigationIntent::AllWork { after: None },
        );
        assert!(text(&work).contains("Project 000 · Default environment"));
        let detail = render_view(
            &snapshot,
            MissionControlNavigationIntent::Thread {
                project_id: &project.project_id,
                codex_thread_id: &project.agents[0].codex_thread_id,
                request_page: 0,
            },
        );
        assert!(text(&detail).contains(&format!("Environment: `{exact_environment_id}`")));
        let project_detail = render_view(&snapshot, project_intent(project));
        assert!(text(&project_detail).contains("Project: `project-000`"));
    }

    #[test]
    fn pages_reach_every_exact_task_even_when_projects_share_thread_ids() {
        let snapshot = snapshot(vec![sample_project(1, 1, 53), sample_project(0, 1, 53)]);
        let mut after = None;
        let mut seen = BTreeSet::new();
        loop {
            let page = task_page(&snapshot, false, after.as_ref()).unwrap();
            let view = render_view(
                &snapshot,
                MissionControlNavigationIntent::AllWork {
                    after: after.clone(),
                },
            );
            assert!(view["blocks"].as_array().unwrap().len() <= MAX_HOME_BLOCKS);
            for (project, item) in &page.items {
                assert!(seen.insert((project.project_id.clone(), item.identity())));
            }
            if let Some(previous) = page.previous_after {
                let previous_page = task_page(&snapshot, false, previous.as_ref()).unwrap();
                assert_eq!(
                    previous_page.start,
                    page.start.saturating_sub(MAX_VISIBLE_AGENTS)
                );
            }
            after = page.next_after;
            if after.is_none() {
                break;
            }
        }
        assert_eq!(seen.len(), 106);
    }

    #[test]
    fn stale_task_pages_reject_changed_activity_priority_route_or_deleted_anchor() {
        let original = snapshot(vec![sample_project(0, 1, 53)]);
        let after = task_page(&original, false, None)
            .unwrap()
            .next_after
            .unwrap();
        for change in 0..4 {
            let mut changed = original.clone();
            match change {
                0 => {
                    changed.projects[0].agents[0].updated_at =
                        Some(timestamp("2026-09-05T11:59:00Z"))
                }
                1 => changed.projects[0].agents[52].attention = MissionControlAttention::Approval,
                2 => {
                    changed.projects[0].agents[0].environment_id =
                        RadioId::new("replacement-environment").unwrap()
                }
                _ => {
                    changed.projects[0].agents.remove(23);
                }
            }
            let intent = MissionControlNavigationIntent::AllWork {
                after: Some(after.clone()),
            };
            assert!(visible_mission_control_tasks(&changed, &intent).is_err());
            assert!(mission_control_navigation_intents(&changed, intent).is_err());
            assert!(project_pages(&changed.projects[0], None, Some(&after),).is_err());
        }
        let mut wrong_kind = after.clone();
        let MissionControlTaskIdentity::Thread(id) = wrong_kind.after else {
            panic!("expected thread cursor")
        };
        wrong_kind.after = MissionControlTaskIdentity::Blank(id);
        assert!(project_pages(&original.projects[0], None, Some(&wrong_kind)).is_err());
        let mut descriptive_change = original.clone();
        descriptive_change.projects[0].agents[0].latest =
            Some("Same ordering, refreshed wording".into());
        assert!(task_page(&descriptive_change, false, Some(&after)).is_ok());
    }

    #[test]
    fn needs_you_pages_and_missing_anchors_fail_without_target_substitution() {
        let mut project = sample_project(0, 1, 25);
        for agent in &mut project.agents {
            agent.attention = MissionControlAttention::Question;
        }
        let snapshot = snapshot(vec![project]);
        let intents =
            mission_control_navigation_intents(&snapshot, MissionControlNavigationIntent::Overview)
                .unwrap();
        let next = intents
            .into_iter()
            .find(|intent| {
                matches!(
                    intent,
                    MissionControlNavigationIntent::NeedsYou { after: Some(_) }
                )
            })
            .unwrap();
        let visible = visible_mission_control_tasks(&snapshot, &next).unwrap();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].1.codex_thread_id.as_str(), "thread-024");
        let mut cursor = task_page(&snapshot, true, None)
            .unwrap()
            .next_after
            .unwrap();
        cursor.after = MissionControlTaskIdentity::Thread(RadioId::new("missing-thread").unwrap());
        assert!(task_page(&snapshot, true, Some(&cursor)).is_err());
        assert!(text(&render_view(&snapshot, next)).contains("Needs you: 25-25 of 25"));
    }

    #[test]
    fn compact_rows_open_only_the_exact_provided_conversation_and_keep_details() {
        let mut project = sample_project(0, 1, 2);
        project.agents[0].updated_at = Some(timestamp("2026-09-05T11:58:00Z"));
        project.agents[0].state = MissionControlAgentState::ReplyReady;
        project.agents[0].objective = Some("Review <service> & ship".into());
        let snapshot = snapshot(vec![project, sample_project(1, 1, 1)]);
        let project = &snapshot.projects[0];
        let url = "https://workspace.slack.com/archives/C123/p1750000000000001";
        let links = [MissionControlTaskLink {
            project_id: &project.project_id,
            codex_thread_id: &project.agents[0].codex_thread_id,
            url,
        }];
        let view = render_with_links(
            &snapshot,
            MissionControlNavigationIntent::AllWork { after: None },
            &links,
            None,
        );
        let rendered = text(&view);
        assert!(rendered.contains("Review &lt;service&gt; &amp; ship"));
        assert!(rendered.contains("Reply ready"));
        assert!(rendered.contains("2m ago"));
        assert!(rendered.contains("Latest 000"));
        assert!(!rendered.contains("Goal complete"));
        assert!(!has_action(&view, MISSION_CONTROL_STATUS_ACTION_ID));
        let all_actions = actions(&view);
        let open = all_actions
            .iter()
            .filter(|action| action.get("url").is_some())
            .collect::<Vec<_>>();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0]["url"], url);
        assert_eq!(open[0]["text"]["text"], "Open task");
        let selected = open[0]["value"].as_str().unwrap();
        assert!(
            all_actions
                .iter()
                .any(|action| action["text"]["text"] == "Details" && action["value"] == selected)
        );
        assert!(rendered.contains("Conversation link unavailable; open Details to retry."));
        let visible =
            visible_mission_control_tasks(&snapshot, &MissionControlNavigationIntent::Projects)
                .unwrap();
        assert!(visible.is_empty());
        let view = render_with_links(&snapshot, project_intent(project), &links, None);
        assert_eq!(
            actions(&view)
                .iter()
                .filter(|action| action.get("url").is_some())
                .count(),
            1
        );
    }

    #[test]
    fn thread_details_keep_exact_controls_and_distinguish_goal_completion() {
        let mut project = sample_project(0, 1, 3);
        let agent = &mut project.agents[1];
        agent.shared_environment = true;
        agent.state = MissionControlAgentState::Completed;
        agent.steer_interaction_correlation_ref =
            Some(OpaqueRef::new("steer-current-turn").unwrap());
        agent.interrupt_interaction_correlation_ref =
            Some(OpaqueRef::new("interrupt-current-turn").unwrap());
        let snapshot = snapshot(vec![project]);
        let project = &snapshot.projects[0];
        let intent = MissionControlNavigationIntent::Thread {
            project_id: &project.project_id,
            codex_thread_id: &project.agents[1].codex_thread_id,
            request_page: 0,
        };
        let view = render_view(&snapshot, intent.clone());
        let rendered = text(&view);
        assert!(rendered.contains("Task 001"));
        assert!(rendered.contains("Objective: Objective 001"));
        assert!(rendered.contains("Goal complete · shared workspace"));
        assert!(rendered.contains("Stop current turn"));
        assert!(has_action(&view, MISSION_CONTROL_STATUS_ACTION_ID));
        assert!(has_action(&view, MISSION_CONTROL_MORE_ACTION_ID));
        assert!(!rendered.contains("Task 000"));
        assert!(!rendered.contains("Task 002"));
        assert!(rendered.contains("Conversation link unavailable. Retry to request a fresh link."));
        let expected_index = mission_control_navigation_intents(&snapshot, intent.clone())
            .unwrap()
            .iter()
            .position(|target| target == &intent)
            .unwrap();
        let expected_value = format!("navigation-{expected_index}");
        let rendered_actions = actions(&view);
        let retry = rendered_actions
            .iter()
            .find(|action| action["text"]["text"] == "Retry conversation link")
            .unwrap();
        assert_eq!(retry["action_id"], MISSION_CONTROL_NAVIGATION_ACTION_ID);
        assert_eq!(retry["value"], expected_value);
        assert!(retry.get("url").is_none());
        let url = "https://workspace.slack.com/archives/C123/p1750000000000001";
        let linked = render_with_links(&snapshot, intent, &[], Some(url));
        let linked_actions = actions(&linked);
        let link = linked_actions
            .iter()
            .find(|action| action.get("url").is_some())
            .unwrap();
        assert_eq!(link["url"], url);
        assert_eq!(link["action_id"], MISSION_CONTROL_NAVIGATION_ACTION_ID);
        assert_eq!(link["value"], expected_value);
        assert!(!text(&linked).contains("Conversation link unavailable"));
        assert!(!text(&linked).contains("Retry conversation link"));
    }

    #[test]
    fn project_pages_reach_all_environments_and_tasks_with_current_order_revision() {
        let snapshot = snapshot(vec![sample_project(0, 19, 53)]);
        let project = &snapshot.projects[0];
        let mut environment_after = None;
        let mut environment_ids = BTreeSet::new();
        loop {
            let (environments, _) = project_pages(project, environment_after, None).unwrap();
            for environment in environments.items {
                assert!(environment_ids.insert(environment.environment_id.clone()));
            }
            environment_after = environments.next_after;
            if environment_after.is_none() {
                break;
            }
        }
        assert_eq!(environment_ids.len(), 19);
        let mut task_after = None;
        let mut task_ids = BTreeSet::new();
        loop {
            let (_, tasks) = project_pages(project, None, task_after.as_ref()).unwrap();
            let view = render_view(
                &snapshot,
                MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after: None,
                    task_after: task_after.clone(),
                },
            );
            assert!(view["blocks"].as_array().unwrap().len() <= MAX_HOME_BLOCKS);
            for (_, item) in tasks.items {
                assert!(task_ids.insert(item.identity()));
            }
            task_after = tasks.next_after;
            if task_after.is_none() {
                break;
            }
        }
        assert_eq!(task_ids.len(), 53);
    }

    #[test]
    fn lifecycle_controls_require_available_controller_and_current_correlations() {
        let mut project = sample_project(0, 1, 0);
        project.environments[0].lifecycle_registered = true;
        project.environments[0].chooser_correlation =
            Some(RadioId::new("choose-environment").unwrap());
        project.environments[0].stop_correlation = Some(RadioId::new("stop-environment").unwrap());
        project.environments[0].restart_correlation =
            Some(RadioId::new("restart-environment").unwrap());
        let mut snapshot = snapshot(vec![project]);
        let available = render_view(&snapshot, project_intent(&snapshot.projects[0]));
        assert!(has_action(&available, MISSION_CONTROL_LIFECYCLE_ACTION_ID));
        assert!(has_action(
            &available,
            MISSION_CONTROL_ENVIRONMENT_ACTION_ID
        ));
        assert!(text(&available).contains("stop|stop-environment"));
        snapshot.runtime_controller_available = false;
        let unavailable = render_view(&snapshot, project_intent(&snapshot.projects[0]));
        assert!(!has_action(
            &unavailable,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID
        ));
        assert!(text(&unavailable).contains("Runtime Controller: unavailable"));
        snapshot.runtime_controller_available = true;
        snapshot.projects[0].environments[0].stop_correlation = None;
        snapshot.projects[0].environments[0].restart_correlation = None;
        let unregistered = render_view(&snapshot, project_intent(&snapshot.projects[0]));
        assert!(!has_action(
            &unregistered,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID
        ));
    }

    #[test]
    fn delete_confirmation_names_the_exact_environment_and_respects_pending_work() {
        let mut project = sample_project(0, 8, 20);
        project.display_name = "Project ".repeat(20);
        for (index, environment) in project.environments.iter_mut().enumerate() {
            environment.environment_id =
                RadioId::new(format!("{index}{}", "e".repeat(127))).unwrap();
            environment.delete_correlation = Some(RadioId::new(format!("delete-{index}")).unwrap());
        }
        let mut snapshot = snapshot(vec![project]);
        let view = render_view(&snapshot, project_intent(&snapshot.projects[0]));
        assert!(view["blocks"].as_array().unwrap().len() <= MAX_HOME_BLOCKS);
        let controls = actions(&view)
            .into_iter()
            .filter(|action| action["action_id"] == MISSION_CONTROL_LIFECYCLE_ACTION_ID)
            .collect::<Vec<_>>();
        assert_eq!(controls.len(), 8);
        for (control, environment) in controls.iter().zip(&snapshot.projects[0].environments) {
            assert_eq!(control["type"], "button");
            assert_eq!(control["style"], "danger");
            assert_eq!(
                control["value"],
                format!(
                    "delete|{}",
                    environment.delete_correlation.as_ref().unwrap()
                )
            );
            let confirmation = &control["confirm"];
            assert_eq!(confirmation["deny"]["text"], "Cancel");
            assert_eq!(confirmation["confirm"]["text"], "Permanently delete");
            let description = confirmation["text"]["text"].as_str().unwrap();
            assert!(description.contains(environment.environment_id.as_str()));
            assert!(
                description.contains("workspace files, Codex history, and every contained task")
            );
            assert!(description.chars().count() <= 300);
            assert!(
                confirmation["title"]["text"]
                    .as_str()
                    .unwrap()
                    .chars()
                    .count()
                    <= 100
            );
        }
        for state in [
            MissionControlEnvironmentState::StopPending,
            MissionControlEnvironmentState::DeletePending,
            MissionControlEnvironmentState::DeleteUncertain,
        ] {
            for environment in &mut snapshot.projects[0].environments {
                environment.state = state.clone();
            }
            let pending = render_view(&snapshot, project_intent(&snapshot.projects[0]));
            assert!(!has_action(&pending, MISSION_CONTROL_LIFECYCLE_ACTION_ID));
        }
        for environment in &mut snapshot.projects[0].environments {
            environment.state = MissionControlEnvironmentState::Available;
        }
        snapshot.runtime_controller_available = false;
        let unavailable = render_view(&snapshot, project_intent(&snapshot.projects[0]));
        assert!(!has_action(
            &unavailable,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID
        ));
    }

    // FR-RADIO-007-LIFECYCLE / TC-ACC-RADIO-003: a pending environment Stop
    // stays visible and cannot expose another Stop or Restart through stale correlations.
    #[test]
    fn pending_stop_is_visible_and_suppresses_only_its_lifecycle_controls() {
        let mut project = sample_project(0, 2, 0);
        for (index, environment) in project.environments.iter_mut().enumerate() {
            environment.lifecycle_registered = true;
            environment.stop_correlation = Some(RadioId::new(format!("stop-{index}")).unwrap());
            environment.restart_correlation =
                Some(RadioId::new(format!("restart-{index}")).unwrap());
        }
        project.environments[0].state = MissionControlEnvironmentState::StopPending;
        let mut snapshot = snapshot(vec![project]);
        let view = render_view(&snapshot, project_intent(&snapshot.projects[0]));
        assert!(text(&view).contains("`environment-000` · Stop pending"));
        let lifecycle = actions(&view)
            .into_iter()
            .find(|action| action["action_id"] == MISSION_CONTROL_LIFECYCLE_ACTION_ID)
            .unwrap();
        let values = lifecycle["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|option| option["value"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(values, ["stop|stop-1", "restart|restart-1"]);

        snapshot.projects[0].environments[1].state = MissionControlEnvironmentState::StopPending;
        let all_pending = render_view(&snapshot, project_intent(&snapshot.projects[0]));
        assert!(!has_action(
            &all_pending,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID
        ));
        assert!(text(&all_pending).contains("`environment-001` · Stop pending"));
    }

    #[test]
    fn projects_inventory_keeps_every_supported_project_accessible_within_slack_bounds() {
        let snapshot = snapshot(
            (0..100)
                .rev()
                .map(|index| sample_project(index, 1, 0))
                .collect(),
        );
        let view = render_view(&snapshot, MissionControlNavigationIntent::Projects);
        let options = actions(&view)
            .into_iter()
            .find_map(|action| action["options"].as_array())
            .unwrap();
        assert_eq!(options.len(), 100);
        assert_eq!(options[0]["text"]["text"], "Project 000");
        assert_eq!(options[99]["text"]["text"], "Project 099");
        assert!(view["blocks"].as_array().unwrap().len() <= MAX_HOME_BLOCKS);
        let rendered = text(&view);
        for index in 0..100 {
            assert!(rendered.contains(&format!("Project {index:03}")));
        }
        let mut too_many = snapshot;
        too_many.projects.push(sample_project(100, 0, 0));
        assert!(
            mission_control_navigation_intents(&too_many, MissionControlNavigationIntent::Projects)
                .is_err()
        );
    }

    #[test]
    fn sparse_and_long_fields_remain_honest_escaped_and_mobile_bounded() {
        let mut project = sample_project(0, 1, 24);
        let agent = &mut project.agents[0];
        agent.objective = None;
        agent.title = None;
        agent.latest = None;
        agent.current_step = None;
        let mut snapshot = snapshot(vec![project]);
        let empty_attention = render_view(&snapshot, MissionControlNavigationIntent::Overview);
        assert!(text(&empty_attention).contains("in the available task state"));
        let all_work = render_view(
            &snapshot,
            MissionControlNavigationIntent::AllWork { after: None },
        );
        assert!(text(&all_work).contains("Untitled task"));
        assert!(text(&all_work).contains("Activity time unavailable"));
        let long = "<&>🚀".repeat(400);
        let exact_environment_id = RadioId::new("e".repeat(256)).unwrap();
        snapshot.projects[0].environments[0].environment_id = exact_environment_id.clone();
        for agent in &mut snapshot.projects[0].agents {
            agent.environment_id = exact_environment_id.clone();
            agent.updated_at = Some(timestamp("2026-09-05T11:59:00.123456789Z"));
            agent.title = Some(long.clone());
            agent.objective = Some(long.clone());
            agent.current_step = Some(long.clone());
            agent.blocker = Some(long.clone());
            agent.latest = Some(long.clone());
            agent.next_step = Some(long.clone());
            agent.model = Some(long.clone());
            agent.effort = Some(long.clone());
            assert!(render_agent_task_report(agent).chars().count() <= MAX_TASK_REPORT_CHARACTERS);
        }
        let project = &snapshot.projects[0];
        let links = project
            .agents
            .iter()
            .map(|agent| MissionControlTaskLink {
                project_id: &project.project_id,
                codex_thread_id: &agent.codex_thread_id,
                url: "https://workspace.slack.com/archives/C123/p1750000000000001",
            })
            .collect::<Vec<_>>();
        let view = render_with_links(
            &snapshot,
            MissionControlNavigationIntent::AllWork { after: None },
            &links,
            None,
        );
        assert_eq!(
            actions(&view)
                .iter()
                .filter(|action| action.get("url").is_some())
                .count(),
            24
        );
        assert!(text(&view).contains("&lt;&amp;&gt;"));
        assert!(text(&view).contains('…'));
    }

    #[test]
    fn activity_age_uses_meaningful_timestamp_and_handles_missing_or_future_values() {
        let now = timestamp("2026-09-05T12:00:00Z");
        assert_eq!(activity_age(None, &now), "Activity time unavailable");
        assert_eq!(activity_age(Some(&now), &now), "Just now");
        assert_eq!(
            activity_age(Some(&timestamp("2026-09-05T11:59:00Z")), &now),
            "1m ago"
        );
        assert_eq!(
            activity_age(Some(&timestamp("2026-09-05T10:00:00Z")), &now),
            "2h ago"
        );
        assert_eq!(
            activity_age(Some(&timestamp("2026-09-03T12:00:00Z")), &now),
            "2d ago"
        );
        assert_eq!(
            activity_age(Some(&timestamp("2026-09-06T12:00:00Z")), &now),
            "Activity time ahead of this view"
        );
    }

    #[test]
    fn revisions_track_authoritative_attention_and_completion_but_skip_derived_controls() {
        let original = snapshot(vec![sample_project(0, 1, 1)]);
        let revision = mission_control_revision(&original).unwrap();
        let mut changed = original.clone();
        changed.projects[0].agents[0].status_correlation =
            RadioId::new("fresh-correlation").unwrap();
        assert_eq!(revision, mission_control_revision(&changed).unwrap());
        changed.projects[0].agents[0].attention = MissionControlAttention::Approval;
        assert_ne!(revision, mission_control_revision(&changed).unwrap());
        let mut counts = MissionControlThreadCounts::default();
        counts.record(MissionControlThreadState::ReplyReady);
        counts.record(MissionControlThreadState::Completed);
        assert_eq!(counts.reply_ready, 1);
        assert_eq!(counts.completed, 1);
        assert_eq!(counts.total(), 2);
    }
}
