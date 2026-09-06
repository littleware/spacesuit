use serde::Serialize;
use serde_json::{Value, json};
use spacesuit_core::configuration::Digest;

use crate::{
    OpaqueRef, ProjectNotificationPolicy, RadioError, RadioErrorCode, RadioId, RadioTimestamp,
    slack::{
        MISSION_CONTROL_ENVIRONMENT_ACTION_ID, MISSION_CONTROL_INTERRUPT_ACTION_ID,
        MISSION_CONTROL_LIFECYCLE_ACTION_ID, MISSION_CONTROL_MORE_ACTION_ID,
        MISSION_CONTROL_MORE_ARCHIVE, MISSION_CONTROL_MORE_FORK, MISSION_CONTROL_MORE_MODELS,
        MISSION_CONTROL_NAVIGATION_ACTION_ID, MISSION_CONTROL_STATUS_ACTION_ID,
        MISSION_CONTROL_STEER_ACTION_ID, escape_slack_text,
    },
};

const MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT: usize = 8;
const MAX_VISIBLE_AGENTS: usize = 24;
const MAX_HOME_BLOCKS: usize = 100;
const MAX_SELECT_OPTIONS: usize = 100;
const MAX_ACTION_ELEMENTS: usize = 25;
const MAX_BLOCK_TEXT_CHARACTERS: usize = 3_000;
const MAX_TASK_REPORT_CHARACTERS: usize = 1_500;
const MAX_TASK_REPORT_TITLE_CHARACTERS: usize = 96;
const MAX_TASK_REPORT_ID_CHARACTERS: usize = 64;
const MAX_TASK_REPORT_VALUE_CHARACTERS: usize = 128;
const MAX_PROJECT_CARD_TITLE_CHARACTERS: usize = 96;
const MAX_PROJECT_CARD_ID_CHARACTERS: usize = 64;
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlThreadCounts {
    pub working: usize,
    pub idle: usize,
    pub waiting: usize,
    pub failed: usize,
    pub completed: usize,
    pub unavailable: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlThreadState {
    Working,
    Idle,
    Waiting,
    Failed,
    Completed,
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
            MissionControlThreadState::Unavailable => self.unavailable += 1,
        }
    }

    #[must_use]
    pub const fn total(self) -> usize {
        self.working + self.idle + self.waiting + self.failed + self.completed + self.unavailable
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlEnvironmentState {
    Available,
    Unavailable,
    Stopped,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum MissionControlAgentState {
    Working,
    Idle,
    Waiting,
    Failed,
    Completed,
    Unavailable,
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
    pub threads: MissionControlThreadCounts,
    pub agents: Vec<MissionControlAgent>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlSnapshot {
    pub radio_enabled: bool,
    pub runtime_controller_available: bool,
    pub projects: Vec<MissionControlProject>,
}

/// Provider-neutral destination represented by one Hub-signed opaque value at
/// the provider seam. Page cursors are stable route IDs, never offsets.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "view", rename_all = "camelCase")]
pub(crate) enum MissionControlNavigationIntent<'a> {
    Overview,
    Project {
        project_id: &'a RadioId,
        environment_after: Option<&'a RadioId>,
        agent_after: Option<&'a RadioId>,
    },
    Thread {
        project_id: &'a RadioId,
        codex_thread_id: &'a RadioId,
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
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct MissionControlView<'a> {
    pub intent: MissionControlNavigationIntent<'a>,
    #[serde(skip)]
    pub navigation: &'a [MissionControlNavigation<'a>],
    /// Adapter-validated link for the exact selected provider conversation.
    #[serde(skip)]
    pub conversation_url: Option<&'a str>,
}

/// Return every exact navigation intent exposed by one render target. The Hub
/// signs these values; providers receive only the resulting opaque value.
pub(crate) fn mission_control_navigation_intents<'a>(
    snapshot: &'a MissionControlSnapshot,
    intent: MissionControlNavigationIntent<'a>,
) -> Result<Vec<MissionControlNavigationIntent<'a>>, RadioError> {
    match intent {
        MissionControlNavigationIntent::Overview => Ok(sorted_projects(snapshot)?
            .into_iter()
            .map(|project| MissionControlNavigationIntent::Project {
                project_id: &project.project_id,
                environment_after: None,
                agent_after: None,
            })
            .collect()),
        MissionControlNavigationIntent::Project {
            project_id,
            environment_after,
            agent_after,
        } => {
            let project = exact_project(snapshot, project_id)?;
            let (environments, agents) = project_pages(project, environment_after, agent_after)?;
            let mut intents = vec![MissionControlNavigationIntent::Overview];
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
                    agent_after,
                });
            }
            for agent_after in [agents.previous_after, agents.next_after.map(Some)]
                .into_iter()
                .flatten()
            {
                intents.push(MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after,
                    agent_after,
                });
            }
            intents.extend(agents.items.iter().map(|agent| {
                MissionControlNavigationIntent::Thread {
                    project_id: &project.project_id,
                    codex_thread_id: &agent.codex_thread_id,
                }
            }));
            Ok(intents)
        }
        MissionControlNavigationIntent::Thread {
            project_id,
            codex_thread_id,
        } => {
            let project = exact_project(snapshot, project_id)?;
            exact_agent(project, codex_thread_id)?;
            Ok(vec![
                MissionControlNavigationIntent::Overview,
                MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after: None,
                    agent_after: None,
                },
                MissionControlNavigationIntent::Thread {
                    project_id: &project.project_id,
                    codex_thread_id,
                },
            ])
        }
    }
}

/// Render trusted route/controller facts plus bounded semantic fields emitted
/// by the attached app-server. Missing facts remain visibly unavailable.
pub(crate) fn render_slack_app_home(
    snapshot: &MissionControlSnapshot,
    view: MissionControlView<'_>,
) -> Result<Value, RadioError> {
    let blocks = match view.intent {
        MissionControlNavigationIntent::Overview => render_overview(snapshot, view.navigation)?,
        MissionControlNavigationIntent::Project {
            project_id,
            environment_after,
            agent_after,
        } => render_project(
            snapshot,
            exact_project(snapshot, project_id)?,
            environment_after,
            agent_after,
            view.navigation,
        )?,
        MissionControlNavigationIntent::Thread {
            project_id,
            codex_thread_id,
        } => render_thread(
            snapshot,
            exact_project(snapshot, project_id)?,
            codex_thread_id,
            view.navigation,
            view.conversation_url,
        )?,
    };
    let view = json!({"type": "home", "blocks": blocks});
    validate_slack_app_home(&view)?;
    Ok(view)
}

fn render_overview(
    snapshot: &MissionControlSnapshot,
    navigation: &[MissionControlNavigation<'_>],
) -> Result<Vec<Value>, RadioError> {
    let mut blocks = mission_control_header(snapshot);
    let projects = sorted_projects(snapshot)?;
    if projects.is_empty() {
        blocks.push(json!({
            "type": "context",
            "elements": [{"type": "mrkdwn", "text": "No registered projects"}]
        }));
        return Ok(blocks);
    }
    let options = projects
        .iter()
        .map(|project| {
            let intent = MissionControlNavigationIntent::Project {
                project_id: &project.project_id,
                environment_after: None,
                agent_after: None,
            };
            Ok(json!({
                "text": {
                    "type": "plain_text",
                    "text": bounded_text(
                        &format!("{} · {}", project.display_name, project.project_id),
                        75,
                    ),
                    "emoji": false,
                },
                "value": navigation_value(navigation, intent)?,
            }))
        })
        .collect::<Result<Vec<_>, RadioError>>()?;
    blocks.push(json!({
        "type": "actions",
        "elements": [{
            "type": "static_select",
            "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
            "placeholder": {
                "type": "plain_text",
                "text": "Open project",
                "emoji": false,
            },
            "options": options,
        }]
    }));
    blocks.extend(projects.into_iter().map(project_overview_card));
    Ok(blocks)
}

fn project_overview_card(project: &MissionControlProject) -> Value {
    let last_update = project
        .last_update
        .as_ref()
        .map_or("No thread activity", RadioTimestamp::as_str);
    json!({
        "type": "section",
        "text": {
            "type": "mrkdwn",
            "text": format!(
                "*{}* · \x60{}\x60\nRadio sessions: {}\nThreads: {} working · {} idle · {} waiting · {} failed · {} completed · {} unavailable\nUpdated: {} · Notifications: {}",
                bounded_text(
                    &escape_slack_text(&project.display_name),
                    MAX_PROJECT_CARD_TITLE_CHARACTERS,
                ),
                bounded_text(project.project_id.as_str(), MAX_PROJECT_CARD_ID_CHARACTERS),
                project_radio_session_status(project),
                project.threads.working,
                project.threads.idle,
                project.threads.waiting,
                project.threads.failed,
                project.threads.completed,
                project.threads.unavailable,
                last_update,
                notification_policy_label(project.notification_policy),
            )
        }
    })
}

fn render_project<'a>(
    snapshot: &MissionControlSnapshot,
    project: &'a MissionControlProject,
    environment_after: Option<&'a RadioId>,
    agent_after: Option<&'a RadioId>,
    navigation: &[MissionControlNavigation<'a>],
) -> Result<Vec<Value>, RadioError> {
    let (environments, agents) = project_pages(project, environment_after, agent_after)?;
    let mut blocks = mission_control_header(snapshot);
    blocks.push(json!({
        "type": "header",
        "text": {"type": "plain_text", "text": bounded_text(&project.display_name, 150)}
    }));
    blocks.push(project_summary(snapshot, project, &environments));
    push_environment_actions(
        &mut blocks,
        snapshot.runtime_controller_available,
        &environments.items,
    );
    blocks.push(json!({
        "type": "context",
        "elements": [{
            "type": "mrkdwn",
            "text": page_label("Agents", agents.start, agents.items.len(), agents.total)
        }]
    }));

    let mut navigation_actions = vec![navigation_button(
        "All projects",
        navigation_value(navigation, MissionControlNavigationIntent::Overview)?,
    )];
    for (label, cursor) in [
        ("Previous environments", environments.previous_after),
        ("Next environments", environments.next_after.map(Some)),
    ] {
        if let Some(environment_after) = cursor {
            navigation_actions.push(navigation_button(
                label,
                navigation_value(
                    navigation,
                    MissionControlNavigationIntent::Project {
                        project_id: &project.project_id,
                        environment_after,
                        agent_after,
                    },
                )?,
            ));
        }
    }
    for (label, cursor) in [
        ("Previous agents", agents.previous_after),
        ("Next agents", agents.next_after.map(Some)),
    ] {
        if let Some(agent_after) = cursor {
            navigation_actions.push(navigation_button(
                label,
                navigation_value(
                    navigation,
                    MissionControlNavigationIntent::Project {
                        project_id: &project.project_id,
                        environment_after,
                        agent_after,
                    },
                )?,
            ));
        }
    }
    blocks.extend(
        navigation_actions
            .into_iter()
            .map(|element| json!({"type": "actions", "elements": [element]})),
    );

    for agent in agents.items {
        let intent = MissionControlNavigationIntent::Thread {
            project_id: &project.project_id,
            codex_thread_id: &agent.codex_thread_id,
        };
        push_agent_card(
            &mut blocks,
            agent,
            Some(navigation_value(navigation, intent)?),
        );
    }
    Ok(blocks)
}

fn render_thread<'a>(
    snapshot: &MissionControlSnapshot,
    project: &'a MissionControlProject,
    codex_thread_id: &'a RadioId,
    navigation: &[MissionControlNavigation<'a>],
    conversation_url: Option<&str>,
) -> Result<Vec<Value>, RadioError> {
    let agent = exact_agent(project, codex_thread_id)?;
    let mut blocks = mission_control_header(snapshot);
    blocks.push(json!({
        "type": "header",
        "text": {"type": "plain_text", "text": bounded_text(&project.display_name, 150)}
    }));
    blocks.extend(
        [
            navigation_button(
                "Project",
                navigation_value(
                    navigation,
                    MissionControlNavigationIntent::Project {
                        project_id: &project.project_id,
                        environment_after: None,
                        agent_after: None,
                    },
                )?,
            ),
            navigation_button(
                "All projects",
                navigation_value(navigation, MissionControlNavigationIntent::Overview)?,
            ),
        ]
        .into_iter()
        .map(|element| json!({"type": "actions", "elements": [element]})),
    );
    push_agent_card(&mut blocks, agent, None);
    if let Some(url) = conversation_url {
        let mut open = navigation_button(
            "Open conversation",
            navigation_value(
                navigation,
                MissionControlNavigationIntent::Thread {
                    project_id: &project.project_id,
                    codex_thread_id,
                },
            )?,
        );
        open["url"] = json!(url);
        blocks.push(json!({"type": "actions", "elements": [open]}));
    } else {
        blocks.push(json!({
            "type": "context",
            "elements": [{
                "type": "plain_text",
                "text": "Conversation link unavailable. Reopen Details to try again.",
            }],
        }));
    }
    Ok(blocks)
}

fn mission_control_header(snapshot: &MissionControlSnapshot) -> Vec<Value> {
    let environment_count = snapshot
        .projects
        .iter()
        .map(|project| project.environment_count)
        .sum::<usize>();
    let thread_count = snapshot
        .projects
        .iter()
        .map(|project| project.threads.total())
        .sum::<usize>();
    vec![
        json!({
            "type": "header",
            "text": {"type": "plain_text", "text": "Spacesuit Mission Control"}
        }),
        json!({
            "type": "section",
            "text": {
                "type": "mrkdwn",
                "text": format!(
                    "*Radio:* {}\n{} project{} · {} environment{} · {} thread{}",
                    if snapshot.radio_enabled { "available" } else { "disabled" },
                    snapshot.projects.len(),
                    plural(snapshot.projects.len()),
                    environment_count,
                    plural(environment_count),
                    thread_count,
                    plural(thread_count),
                )
            }
        }),
    ]
}

fn project_summary(
    snapshot: &MissionControlSnapshot,
    project: &MissionControlProject,
    environments: &KeysetPage<'_, MissionControlEnvironment>,
) -> Value {
    let session_status = project_radio_session_status(project);
    let environment_details = if environments.items.is_empty() {
        "No registered environments".to_owned()
    } else {
        format!(
            "{}\n{}",
            page_label(
                "Environments",
                environments.start,
                environments.items.len(),
                environments.total,
            ),
            environments
                .items
                .iter()
                .map(|environment| format!(
                    "• \x60{}\x60 · {}{}",
                    environment.environment_id,
                    environment_state_label(&environment.state),
                    if environment.is_default {
                        " · default"
                    } else {
                        ""
                    },
                ))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    let lifecycle_environment_count = project
        .environments
        .iter()
        .filter(|environment| environment.lifecycle_registered)
        .count();
    let last_update = project
        .last_update
        .as_ref()
        .map_or("No thread activity", RadioTimestamp::as_str);
    json!({
        "type": "section",
        "text": {
            "type": "mrkdwn",
            "text": format!(
                "{} environment{} · Radio sessions: {}\n{}\nRuntime Controller: {} · {} registered environment{}\nThreads: {} working · {} idle · {} waiting · {} failed · {} completed · {} unavailable\nNotifications: {}\nUpdated: {}",
                project.environment_count,
                plural(project.environment_count),
                session_status,
                environment_details,
                if snapshot.runtime_controller_available { "available" } else { "unavailable" },
                lifecycle_environment_count,
                plural(lifecycle_environment_count),
                project.threads.working,
                project.threads.idle,
                project.threads.waiting,
                project.threads.failed,
                project.threads.completed,
                project.threads.unavailable,
                notification_policy_label(project.notification_policy),
                last_update,
            )
        }
    })
}

fn project_radio_session_status(project: &MissionControlProject) -> String {
    let available_environments = project
        .environments
        .iter()
        .filter(|environment| environment.state == MissionControlEnvironmentState::Available)
        .count();
    format!(
        "{} active · {} of {} environments available",
        project.live_session_count, available_environments, project.environment_count
    )
}

fn push_environment_actions(
    blocks: &mut Vec<Value>,
    controller_available: bool,
    environments: &[&MissionControlEnvironment],
) {
    let environment_options = environments
        .iter()
        .filter_map(|environment| {
            environment.chooser_correlation.as_ref().map(|correlation| {
                json!({
                    "text": {
                        "type": "plain_text",
                        "text": prefix_chars(environment.environment_id.as_str(), 75),
                        "emoji": false,
                    },
                    "value": correlation.as_str(),
                })
            })
        })
        .collect::<Vec<_>>();
    let lifecycle_options = if controller_available {
        environments
            .iter()
            .flat_map(|environment| {
                let label = prefix_chars(environment.environment_id.as_str(), 55);
                [
                    environment.stop_correlation.as_ref().map(|correlation| {
                        json!({
                            "text": {"type": "plain_text", "text": format!("Stop {label}")},
                            "value": format!("stop|{correlation}"),
                        })
                    }),
                    environment.restart_correlation.as_ref().map(|correlation| {
                        json!({
                            "text": {"type": "plain_text", "text": format!("Restart {label}")},
                            "value": format!("restart|{correlation}"),
                        })
                    }),
                ]
                .into_iter()
                .flatten()
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let mut actions = Vec::with_capacity(2);
    if !environment_options.is_empty() {
        actions.push(json!({
            "type": "static_select",
            "action_id": MISSION_CONTROL_ENVIRONMENT_ACTION_ID,
            "placeholder": {"type": "plain_text", "text": "Open environment"},
            "options": environment_options,
        }));
    }
    if !lifecycle_options.is_empty() {
        actions.push(json!({
            "type": "static_select",
            "action_id": MISSION_CONTROL_LIFECYCLE_ACTION_ID,
            "placeholder": {"type": "plain_text", "text": "Environment lifecycle"},
            "options": lifecycle_options,
        }));
    }
    if !actions.is_empty() {
        blocks.push(json!({"type": "actions", "elements": actions}));
    }
}

fn push_agent_card(blocks: &mut Vec<Value>, agent: &MissionControlAgent, open: Option<&str>) {
    blocks.push(json!({
        "type": "section",
        "text": {"type": "mrkdwn", "text": render_agent_task_report(agent)}
    }));
    let mut actions = Vec::with_capacity(5);
    if let Some(value) = open {
        actions.push(navigation_button("Details", value));
    }
    if let Some(correlation) = &agent.steer_interaction_correlation_ref {
        actions.push(json!({
            "type": "button",
            "action_id": MISSION_CONTROL_STEER_ACTION_ID,
            "text": {"type": "plain_text", "text": "Steer"},
            "value": correlation.as_str()
        }));
    }
    if let Some(correlation) = &agent.interrupt_interaction_correlation_ref {
        actions.push(json!({
            "type": "button",
            "action_id": MISSION_CONTROL_INTERRUPT_ACTION_ID,
            "text": {"type": "plain_text", "text": "Interrupt"},
            "style": "danger",
            "value": correlation.as_str()
        }));
    }
    actions.push(json!({
        "type": "button",
        "action_id": MISSION_CONTROL_STATUS_ACTION_ID,
        "text": {"type": "plain_text", "text": "Status"},
        "value": agent.status_correlation.as_str()
    }));
    actions.push(json!({
        "type": "static_select",
        "action_id": MISSION_CONTROL_MORE_ACTION_ID,
        "placeholder": {"type": "plain_text", "text": "More"},
        "options": [
            {
                "text": {"type": "plain_text", "text": "Fork thread"},
                "value": format!("{MISSION_CONTROL_MORE_FORK}|{}", agent.fork_correlation)
            },
            {
                "text": {"type": "plain_text", "text": "List models"},
                "value": format!("{MISSION_CONTROL_MORE_MODELS}|{}", agent.models_correlation)
            },
            {
                "text": {"type": "plain_text", "text": "Archive thread"},
                "value": format!("{MISSION_CONTROL_MORE_ARCHIVE}|{}", agent.archive_correlation)
            }
        ]
    }));
    blocks.push(json!({"type": "actions", "elements": actions}));
}

fn navigation_button(label: &str, value: &str) -> Value {
    json!({
        "type": "button",
        "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
        "text": {"type": "plain_text", "text": label},
        "value": value,
    })
}

fn navigation_value<'a>(
    navigation: &'a [MissionControlNavigation<'_>],
    intent: MissionControlNavigationIntent<'_>,
) -> Result<&'a str, RadioError> {
    let mut matches = navigation
        .iter()
        .filter(|candidate| candidate.intent == intent);
    let value = matches
        .next()
        .map(|candidate| candidate.opaque_value.as_str())
        .ok_or_else(malformed_home)?;
    if matches.next().is_some() {
        return Err(malformed_home());
    }
    Ok(value)
}

fn sorted_projects(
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

fn exact_project<'a>(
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

fn exact_agent<'a>(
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

struct KeysetPage<'a, T> {
    items: Vec<&'a T>,
    start: usize,
    total: usize,
    previous_after: Option<Option<&'a RadioId>>,
    next_after: Option<&'a RadioId>,
}

fn project_pages<'a>(
    project: &'a MissionControlProject,
    environment_after: Option<&RadioId>,
    agent_after: Option<&RadioId>,
) -> Result<
    (
        KeysetPage<'a, MissionControlEnvironment>,
        KeysetPage<'a, MissionControlAgent>,
    ),
    RadioError,
> {
    Ok((
        keyset_page(
            project.environments.iter().collect(),
            environment_after,
            MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT,
            |environment| &environment.environment_id,
        )?,
        keyset_page(
            project.agents.iter().collect(),
            agent_after,
            MAX_VISIBLE_AGENTS,
            |agent| &agent.codex_thread_id,
        )?,
    ))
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

fn page_label(label: &str, start: usize, visible: usize, total: usize) -> String {
    if total == 0 {
        format!("{label}: none")
    } else {
        format!("{label}: {}-{} of {total}", start + 1, start + visible)
    }
}

fn environment_state_label(state: &MissionControlEnvironmentState) -> &'static str {
    match state {
        MissionControlEnvironmentState::Available => "available",
        MissionControlEnvironmentState::Unavailable => "unavailable",
        MissionControlEnvironmentState::Stopped => "stopped",
    }
}

pub(crate) fn validate_slack_app_home(view: &Value) -> Result<(), RadioError> {
    let blocks = view
        .get("blocks")
        .and_then(Value::as_array)
        .filter(|blocks| blocks.len() <= MAX_HOME_BLOCKS)
        .ok_or_else(malformed_home)?;
    if view.get("type").and_then(Value::as_str) != Some("home")
        || blocks.iter().any(block_exceeds_bound)
    {
        return Err(malformed_home());
    }
    Ok(())
}

fn block_exceeds_bound(block: &Value) -> bool {
    match block {
        Value::String(value) => value.chars().count() > MAX_BLOCK_TEXT_CHARACTERS,
        Value::Array(values) => values.iter().any(block_exceeds_bound),
        Value::Object(values) => {
            values
                .get("elements")
                .and_then(Value::as_array)
                .is_some_and(|elements| {
                    values.get("type").and_then(Value::as_str) == Some("actions")
                        && elements.len() > MAX_ACTION_ELEMENTS
                })
                || values
                    .get("options")
                    .and_then(Value::as_array)
                    .is_some_and(|options| options.len() > MAX_SELECT_OPTIONS)
                || values.values().any(block_exceeds_bound)
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

pub(crate) fn mission_control_revision(
    snapshot: &MissionControlSnapshot,
) -> Result<Digest, RadioError> {
    serde_json::to_value(snapshot)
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

fn prefix_chars(value: &str, maximum: usize) -> String {
    value.chars().take(maximum).collect()
}

fn bounded_text(value: &str, maximum: usize) -> String {
    let mut characters = value.chars();
    let mut bounded = characters.by_ref().take(maximum).collect::<String>();
    if characters.next().is_some() && maximum > 0 {
        bounded.pop();
        bounded.push('…');
    }
    bounded
}

fn render_agent_task_report(agent: &MissionControlAgent) -> String {
    let mut lines = Vec::with_capacity(9);
    if let Some(title) = agent.title.as_deref() {
        lines.push(format!(
            "*{}*",
            bounded_text(&escape_slack_text(title), MAX_TASK_REPORT_TITLE_CHARACTERS,)
        ));
    }
    lines.push(format!(
        "Environment: `{}` · {} · {}",
        bounded_text(agent.environment_id.as_str(), MAX_TASK_REPORT_ID_CHARACTERS),
        agent_state_label(agent.state),
        if agent.shared_environment {
            "shared workspace"
        } else {
            "isolated environment"
        },
    ));
    for (label, value) in [
        ("Objective", agent.objective.as_deref()),
        ("Current", agent.current_step.as_deref()),
        ("Blocker", agent.blocker.as_deref()),
        ("Latest", agent.latest.as_deref()),
        ("Next", agent.next_step.as_deref()),
    ] {
        if let Some(value) = value {
            lines.push(format!(
                "{label}: {}",
                bounded_text(&escape_slack_text(value), MAX_TASK_REPORT_VALUE_CHARACTERS)
            ));
        }
    }
    let mut runtime = Vec::with_capacity(3);
    if let Some(model) = agent.model.as_deref() {
        runtime.push(format!(
            "Model: `{}`",
            bounded_text(&escape_slack_text(model), MAX_TASK_REPORT_VALUE_CHARACTERS)
        ));
    }
    if let Some(effort) = agent.effort.as_deref() {
        runtime.push(format!(
            "effort `{}`",
            bounded_text(&escape_slack_text(effort), MAX_TASK_REPORT_VALUE_CHARACTERS)
        ));
    }
    if let Some(updated_at) = agent.updated_at.as_ref() {
        runtime.push(format!(
            "updated {}",
            bounded_text(updated_at.as_str(), MAX_TASK_REPORT_VALUE_CHARACTERS)
        ));
    }
    if !runtime.is_empty() {
        lines.push(runtime.join(" · "));
    }
    let report = lines.join("\n");
    debug_assert!(report.chars().count() <= MAX_TASK_REPORT_CHARACTERS);
    report
}

const fn agent_state_label(state: MissionControlAgentState) -> &'static str {
    match state {
        MissionControlAgentState::Working => "working",
        MissionControlAgentState::Idle => "idle",
        MissionControlAgentState::Waiting => "waiting",
        MissionControlAgentState::Failed => "failed",
        MissionControlAgentState::Completed => "completed",
        MissionControlAgentState::Unavailable => "unavailable",
    }
}

const fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

const fn notification_policy_label(policy: ProjectNotificationPolicy) -> &'static str {
    match policy {
        ProjectNotificationPolicy::Off => "Off",
        ProjectNotificationPolicy::NeedsAttention => "Needs attention",
        ProjectNotificationPolicy::NeedsAttentionAndCompletion => "Attention and completion",
    }
}

fn malformed_home() -> RadioError {
    RadioError::new(
        RadioErrorCode::ProviderInteraction,
        false,
        "Slack App Home projection exceeds its fixed bounds",
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        MAX_HOME_BLOCKS, MAX_TASK_REPORT_CHARACTERS, MissionControlAgent, MissionControlAgentState,
        MissionControlEnvironment, MissionControlEnvironmentState, MissionControlNavigation,
        MissionControlNavigationIntent, MissionControlProject, MissionControlSnapshot,
        MissionControlThreadCounts, MissionControlView, mission_control_navigation_intents,
        mission_control_revision, render_slack_app_home,
    };
    use crate::{
        OpaqueRef, ProjectNotificationPolicy, RadioId,
        slack::{
            MISSION_CONTROL_ENVIRONMENT_ACTION_ID, MISSION_CONTROL_INTERRUPT_ACTION_ID,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID, MISSION_CONTROL_MORE_ACTION_ID,
            MISSION_CONTROL_NAVIGATION_ACTION_ID, MISSION_CONTROL_STATUS_ACTION_ID,
            MISSION_CONTROL_STEER_ACTION_ID,
        },
    };
    use serde_json::Value;

    // Keep this alias local to make the assertion read like the Slack limit it protects.
    const MAX_SLACK_BLOCK_TEXT_CHARACTERS: usize = super::MAX_BLOCK_TEXT_CHARACTERS;

    fn strings(value: &Value, output: &mut Vec<String>) {
        match value {
            Value::String(value) => output.push(value.clone()),
            Value::Array(values) => values.iter().for_each(|value| strings(value, output)),
            Value::Object(values) => values.values().for_each(|value| strings(value, output)),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    fn has_action(view: &Value, action_id: &str) -> bool {
        view["blocks"].as_array().is_some_and(|blocks| {
            blocks.iter().any(|block| {
                block["elements"].as_array().is_some_and(|elements| {
                    elements
                        .iter()
                        .any(|element| element["action_id"] == action_id)
                })
            })
        })
    }

    fn assert_unique_action_ids_per_block(view: &Value) {
        for block in view["blocks"].as_array().unwrap() {
            let Some(elements) = block["elements"].as_array() else {
                continue;
            };
            let mut action_ids = BTreeSet::new();
            for action_id in elements
                .iter()
                .filter_map(|element| element["action_id"].as_str())
            {
                assert!(
                    action_ids.insert(action_id),
                    "duplicate action_id {action_id:?} in one Slack block"
                );
            }
        }
    }

    fn render_view(
        snapshot: &MissionControlSnapshot,
        intent: MissionControlNavigationIntent<'_>,
    ) -> Value {
        render_view_with_conversation(snapshot, intent, None)
    }

    fn render_view_with_conversation(
        snapshot: &MissionControlSnapshot,
        intent: MissionControlNavigationIntent<'_>,
        conversation_url: Option<&str>,
    ) -> Value {
        let intents = mission_control_navigation_intents(snapshot, intent).unwrap();
        let navigation = intents
            .iter()
            .enumerate()
            .map(|(index, intent)| MissionControlNavigation {
                intent: *intent,
                opaque_value: RadioId::new(format!("navigation-{index}")).unwrap(),
            })
            .collect::<Vec<_>>();
        render_slack_app_home(
            snapshot,
            MissionControlView {
                intent,
                navigation: &navigation,
                conversation_url,
            },
        )
        .unwrap()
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
            title: Some(format!("Agent {index:03}")),
            state: MissionControlAgentState::Idle,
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
                .map(|environment| MissionControlEnvironment {
                    environment_id: RadioId::new(format!("environment-{environment:03}")).unwrap(),
                    state: MissionControlEnvironmentState::Available,
                    is_default: environment == 0,
                    chooser_correlation: None,
                    lifecycle_registered: false,
                    stop_correlation: None,
                    restart_correlation: None,
                })
                .collect(),
            last_update: None,
            live_session_count: environment_count,
            notification_policy: ProjectNotificationPolicy::NeedsAttention,
            threads: MissionControlThreadCounts {
                idle: agent_count,
                ..Default::default()
            },
            agents: (0..agent_count).map(sample_agent).collect(),
        }
    }

    #[test]
    fn app_home_is_mobile_bounded_and_contains_only_facts() {
        let mut project = MissionControlProject {
            project_id: RadioId::new("project-spacesuit").unwrap(),
            display_name: "Spacesuit".to_owned(),
            environment_count: 2,
            environments: vec![
                MissionControlEnvironment {
                    environment_id: RadioId::new("environment-primary").unwrap(),
                    state: MissionControlEnvironmentState::Available,
                    is_default: true,
                    chooser_correlation: Some(RadioId::new("environment-choice-primary").unwrap()),
                    lifecycle_registered: true,
                    stop_correlation: Some(RadioId::new("lifecycle-stop-primary").unwrap()),
                    restart_correlation: Some(RadioId::new("lifecycle-restart-primary").unwrap()),
                },
                MissionControlEnvironment {
                    environment_id: RadioId::new("environment-review").unwrap(),
                    state: MissionControlEnvironmentState::Stopped,
                    is_default: false,
                    chooser_correlation: None,
                    lifecycle_registered: true,
                    stop_correlation: None,
                    restart_correlation: Some(RadioId::new("lifecycle-restart-review").unwrap()),
                },
            ],
            last_update: Some(crate::RadioTimestamp::new("2026-08-30T01:02:03Z").unwrap()),
            live_session_count: 1,
            notification_policy: ProjectNotificationPolicy::NeedsAttention,
            threads: MissionControlThreadCounts {
                working: 1,
                idle: 2,
                waiting: 1,
                failed: 1,
                completed: 1,
                unavailable: 4,
            },
            agents: vec![MissionControlAgent {
                status_correlation: RadioId::new("mcc.status-token").unwrap(),
                fork_correlation: RadioId::new("mcc.fork-token").unwrap(),
                models_correlation: RadioId::new("mcc.models-token").unwrap(),
                archive_correlation: RadioId::new("mcc.archive-token").unwrap(),
                steer_interaction_correlation_ref: Some(
                    OpaqueRef::new("steer-control-correlation-1").unwrap(),
                ),
                interrupt_interaction_correlation_ref: Some(
                    OpaqueRef::new("interrupt-control-correlation-1").unwrap(),
                ),
                environment_id: RadioId::new("environment-primary").unwrap(),
                codex_thread_id: RadioId::new("thread-1").unwrap(),
                shared_environment: true,
                title: Some("Fix <unsafe> & ship".to_owned()),
                state: MissionControlAgentState::Working,
                objective: Some("Finish the bounded control plane".to_owned()),
                current_step: Some("Run Windows qualification".to_owned()),
                blocker: None,
                latest: Some("Docker controller is healthy".to_owned()),
                next_step: Some("Verify restart recovery".to_owned()),
                model: Some("gpt-5.6-sol".to_owned()),
                effort: Some("high".to_owned()),
                updated_at: Some(crate::RadioTimestamp::new("2026-08-30T01:02:03Z").unwrap()),
            }],
        };
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: true,
            projects: vec![project.clone()],
        };
        let revision = mission_control_revision(&snapshot).unwrap();
        let mut derived_controls_changed = snapshot.clone();
        derived_controls_changed.projects[0].agents[0].status_correlation =
            RadioId::new("new-derived-control").unwrap();
        assert_eq!(
            revision,
            mission_control_revision(&derived_controls_changed).unwrap()
        );
        let mut authoritative_state_changed = snapshot.clone();
        authoritative_state_changed.projects[0].agents[0].state = MissionControlAgentState::Idle;
        assert_ne!(
            revision,
            mission_control_revision(&authoritative_state_changed).unwrap()
        );
        let view = render_view(
            &snapshot,
            MissionControlNavigationIntent::Project {
                project_id: &snapshot.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        );
        let blocks = view["blocks"].as_array().unwrap();
        assert!(blocks.len() <= MAX_HOME_BLOCKS);
        let mut rendered = Vec::new();
        strings(&view, &mut rendered);
        assert!(
            rendered
                .iter()
                .all(|value| value.chars().count() <= MAX_SLACK_BLOCK_TEXT_CHARACTERS)
        );
        let text = rendered.join("\n");
        assert!(text.contains("1 project · 2 environments · 10 threads"));
        assert!(text.contains("Spacesuit"));
        assert!(text.contains("`environment-primary` · available · default"));
        assert!(text.contains("`environment-review` · stopped"));
        assert!(text.contains("Runtime Controller: available · 2 registered environments"));
        assert!(text.contains("Fix &lt;unsafe&gt; &amp; ship"));
        assert!(text.contains("Objective: Finish the bounded control plane"));
        assert!(text.contains("Current: Run Windows qualification"));
        assert!(text.contains("Next: Verify restart recovery"));
        assert!(!text.contains("Blocker:"));
        assert!(!text.contains("None reported"));
        assert!(!text.contains("sha256:"));
        assert!(!text.contains("app-server"));
        assert!(!text.contains("thread-1"));
        assert!(!text.contains("diff"));
        assert!(text.contains("Environment: `environment-primary` · working · shared workspace"));
        let environment_action = blocks
            .iter()
            .find(|block| {
                block["type"] == "actions"
                    && block["elements"][0]["action_id"] == MISSION_CONTROL_ENVIRONMENT_ACTION_ID
            })
            .unwrap();
        let environment_options = environment_action["elements"][0]["options"]
            .as_array()
            .unwrap();
        assert_eq!(environment_options.len(), 1);
        assert_eq!(
            environment_options[0]["text"]["text"],
            "environment-primary"
        );
        assert_eq!(
            environment_options[0]["value"],
            "environment-choice-primary"
        );
        let lifecycle_action = blocks
            .iter()
            .find_map(|block| {
                block["elements"].as_array().and_then(|elements| {
                    elements
                        .iter()
                        .find(|element| element["action_id"] == MISSION_CONTROL_LIFECYCLE_ACTION_ID)
                })
            })
            .unwrap();
        let lifecycle_values = lifecycle_action["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|option| option["value"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            lifecycle_values,
            vec![
                "stop|lifecycle-stop-primary",
                "restart|lifecycle-restart-primary",
                "restart|lifecycle-restart-review",
            ]
        );
        let agent_actions = blocks
            .iter()
            .find(|block| {
                block["type"] == "actions"
                    && block["elements"].as_array().is_some_and(|elements| {
                        elements
                            .iter()
                            .any(|element| element["action_id"] == MISSION_CONTROL_STATUS_ACTION_ID)
                    })
            })
            .unwrap();
        let action_ids = agent_actions["elements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|element| element["action_id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            action_ids,
            vec![
                MISSION_CONTROL_NAVIGATION_ACTION_ID,
                MISSION_CONTROL_STEER_ACTION_ID,
                MISSION_CONTROL_INTERRUPT_ACTION_ID,
                MISSION_CONTROL_STATUS_ACTION_ID,
                MISSION_CONTROL_MORE_ACTION_ID,
            ]
        );
        assert_eq!(
            agent_actions["elements"][1]["value"],
            "steer-control-correlation-1"
        );
        assert_eq!(
            agent_actions["elements"][2]["value"],
            "interrupt-control-correlation-1"
        );
        assert_eq!(agent_actions["elements"][3]["value"], "mcc.status-token");
        let rendered_values = agent_actions["elements"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|element| {
                element["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|option| option["value"].as_str())
                    .chain(element["value"].as_str())
            })
            .collect::<Vec<_>>();
        assert!(
            rendered_values
                .iter()
                .all(|value| !value.contains("attachment-1"))
        );

        let mut no_active_controls = project.clone();
        no_active_controls.agents[0].steer_interaction_correlation_ref = None;
        no_active_controls.agents[0].interrupt_interaction_correlation_ref = None;
        let idle_snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: true,
            projects: vec![no_active_controls],
        };
        let idle_view = render_view(
            &idle_snapshot,
            MissionControlNavigationIntent::Project {
                project_id: &idle_snapshot.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        );
        let idle_actions = idle_view["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|block| {
                block["type"] == "actions"
                    && block["elements"].as_array().is_some_and(|elements| {
                        elements
                            .iter()
                            .any(|element| element["action_id"] == MISSION_CONTROL_STATUS_ACTION_ID)
                    })
            })
            .unwrap();
        assert!(
            idle_actions["elements"]
                .as_array()
                .unwrap()
                .iter()
                .all(|element| !matches!(
                    element["action_id"].as_str(),
                    Some(MISSION_CONTROL_STEER_ACTION_ID | MISSION_CONTROL_INTERRUPT_ACTION_ID)
                ))
        );

        let mut sparse_project = project.clone();
        let sparse_agent = &mut sparse_project.agents[0];
        sparse_agent.title = None;
        sparse_agent.objective = None;
        sparse_agent.current_step = None;
        sparse_agent.blocker = None;
        sparse_agent.latest = None;
        sparse_agent.next_step = None;
        sparse_agent.model = None;
        sparse_agent.effort = None;
        sparse_agent.updated_at = None;
        let sparse_snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: true,
            projects: vec![sparse_project],
        };
        let sparse_view = render_view(
            &sparse_snapshot,
            MissionControlNavigationIntent::Project {
                project_id: &sparse_snapshot.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        );
        let sparse_report = sparse_view["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|block| {
                block["text"]["text"]
                    .as_str()
                    .filter(|text| text.starts_with("Environment:"))
            })
            .unwrap();
        assert_eq!(
            sparse_report,
            "Environment: `environment-primary` · working · shared workspace"
        );

        let long = "<&>🚀".repeat(400);
        let agent = &mut project.agents[0];
        agent.environment_id = RadioId::new("e".repeat(255)).unwrap();
        agent.codex_thread_id = RadioId::new("t".repeat(255)).unwrap();
        agent.title = Some(long.clone());
        agent.objective = Some(long.clone());
        agent.current_step = Some(long.clone());
        agent.blocker = Some(long.clone());
        agent.latest = Some(long.clone());
        agent.next_step = Some(long.clone());
        agent.model = Some(long.clone());
        agent.effort = Some(long);
        let bounded_snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: true,
            projects: vec![project.clone()],
        };
        let bounded_view = render_view(
            &bounded_snapshot,
            MissionControlNavigationIntent::Project {
                project_id: &bounded_snapshot.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        );
        let report = bounded_view["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|block| {
                block["text"]["text"]
                    .as_str()
                    .filter(|text| text.contains("Objective:"))
            })
            .unwrap();
        assert!(report.chars().count() <= MAX_TASK_REPORT_CHARACTERS);
        assert!(report.contains("Next:") && report.contains("effort") && report.contains('…'));

        let template = project.agents[0].clone();
        project.agents = (0..64)
            .map(|index| {
                let mut agent = template.clone();
                agent.codex_thread_id = RadioId::new(format!("thread-{index:03}")).unwrap();
                agent
            })
            .collect();
        let maximum_snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: true,
            projects: vec![project],
        };
        let maximum_view = render_view(
            &maximum_snapshot,
            MissionControlNavigationIntent::Project {
                project_id: &maximum_snapshot.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        );
        assert!(maximum_view["blocks"].as_array().unwrap().len() <= MAX_HOME_BLOCKS);
    }

    #[test]
    fn lifecycle_controls_require_controller_availability_and_registration() {
        let environment = MissionControlEnvironment {
            environment_id: RadioId::new("environment-primary").unwrap(),
            state: MissionControlEnvironmentState::Available,
            is_default: true,
            chooser_correlation: None,
            lifecycle_registered: true,
            stop_correlation: Some(RadioId::new("lifecycle-stop-primary").unwrap()),
            restart_correlation: Some(RadioId::new("lifecycle-restart-primary").unwrap()),
        };
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: true,
            projects: vec![MissionControlProject {
                project_id: RadioId::new("project-spacesuit").unwrap(),
                display_name: "Spacesuit".to_owned(),
                environment_count: 1,
                environments: vec![environment],
                last_update: None,
                live_session_count: 0,
                notification_policy: ProjectNotificationPolicy::NeedsAttention,
                threads: MissionControlThreadCounts::default(),
                agents: Vec::new(),
            }],
        };

        let available_view = render_view(
            &snapshot,
            MissionControlNavigationIntent::Project {
                project_id: &snapshot.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        );
        assert!(has_action(
            &available_view,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID
        ));

        let mut unavailable = snapshot.clone();
        unavailable.runtime_controller_available = false;
        let unavailable_view = render_view(
            &unavailable,
            MissionControlNavigationIntent::Project {
                project_id: &unavailable.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        );
        assert!(!has_action(
            &unavailable_view,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID
        ));
        let mut rendered = Vec::new();
        strings(&unavailable_view, &mut rendered);
        assert!(
            rendered
                .join("\n")
                .contains("Runtime Controller: unavailable")
        );
        assert_ne!(
            mission_control_revision(&snapshot).unwrap(),
            mission_control_revision(&unavailable).unwrap()
        );

        let mut unregistered = snapshot.clone();
        let environment = &mut unregistered.projects[0].environments[0];
        environment.lifecycle_registered = false;
        environment.stop_correlation = None;
        environment.restart_correlation = None;
        let unregistered_view = render_view(
            &unregistered,
            MissionControlNavigationIntent::Project {
                project_id: &unregistered.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        );
        assert!(!has_action(
            &unregistered_view,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID
        ));
        assert_ne!(
            mission_control_revision(&snapshot).unwrap(),
            mission_control_revision(&unregistered).unwrap()
        );
    }

    #[test]
    fn overview_summarizes_every_project_and_retains_bounded_drill_down() {
        let mut projects = (0..64)
            .rev()
            .map(|index| sample_project(index, if index == 0 { 2 } else { 0 }, 0))
            .collect::<Vec<_>>();
        let featured = projects
            .iter_mut()
            .find(|project| project.project_id.as_str() == "project-000")
            .unwrap();
        featured.display_name = "Project <000>".to_owned();
        featured.live_session_count = 1;
        featured.last_update = Some(crate::RadioTimestamp::new("2026-08-31T01:02:03Z").unwrap());
        featured.notification_policy = ProjectNotificationPolicy::NeedsAttentionAndCompletion;
        featured.threads = MissionControlThreadCounts {
            working: 1,
            idle: 2,
            waiting: 3,
            failed: 4,
            completed: 5,
            unavailable: 6,
        };
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: false,
            projects,
        };
        let intents =
            mission_control_navigation_intents(&snapshot, MissionControlNavigationIntent::Overview)
                .unwrap();
        assert_eq!(intents.len(), 64);
        assert!(matches!(
            intents.first(),
            Some(MissionControlNavigationIntent::Project { project_id, .. })
                if project_id.as_str() == "project-000"
        ));
        assert!(matches!(
            intents.last(),
            Some(MissionControlNavigationIntent::Project { project_id, .. })
                if project_id.as_str() == "project-063"
        ));
        let view = render_view(&snapshot, MissionControlNavigationIntent::Overview);
        let blocks = view["blocks"].as_array().unwrap();
        assert!(blocks.len() <= MAX_HOME_BLOCKS);
        let options = blocks
            .iter()
            .find_map(|block| block["elements"][0]["options"].as_array())
            .unwrap();
        assert_eq!(options.len(), 64);
        assert_eq!(options[0]["value"], "navigation-0");
        assert_eq!(options[63]["value"], "navigation-63");

        let cards = blocks
            .iter()
            .filter_map(|block| block["text"]["text"].as_str())
            .filter(|text| text.contains("\nRadio sessions:"))
            .collect::<Vec<_>>();
        assert_eq!(cards.len(), 64);
        assert!(cards[0].starts_with("*Project &lt;000&gt;* · `project-000`"));
        assert!(cards[0].contains("Radio sessions: 1 active · 2 of 2 environments available"));
        assert!(cards[0].contains(
            "Threads: 1 working · 2 idle · 3 waiting · 4 failed · 5 completed · 6 unavailable"
        ));
        assert!(
            cards[0].contains(
                "Updated: 2026-08-31T01:02:03Z · Notifications: Attention and completion"
            )
        );
        assert!(cards[63].starts_with("*Project 063* · `project-063`"));
        assert!(cards[63].contains("Radio sessions: 0 active · 0 of 0 environments available"));
        assert!(cards[63].contains("Updated: No thread activity · Notifications: Needs attention"));
    }

    #[test]
    fn project_keyset_pages_make_every_environment_and_agent_reachable() {
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: false,
            projects: vec![sample_project(0, 19, 53)],
        };
        let project = &snapshot.projects[0];
        let environment_cursors = [
            None,
            Some(&project.environments[7].environment_id),
            Some(&project.environments[15].environment_id),
        ];
        let agent_cursors = [
            None,
            Some(&project.agents[23].codex_thread_id),
            Some(&project.agents[47].codex_thread_id),
        ];

        let mut environment_text = String::new();
        for cursor in environment_cursors {
            let view = render_view(
                &snapshot,
                MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after: cursor,
                    agent_after: None,
                },
            );
            let mut rendered = Vec::new();
            strings(&view, &mut rendered);
            environment_text.push_str(&rendered.join("\n"));
        }
        for index in 0..19 {
            assert!(environment_text.contains(&format!("environment-{index:03}")));
        }

        let mut agent_text = String::new();
        for cursor in agent_cursors {
            let view = render_view(
                &snapshot,
                MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after: None,
                    agent_after: cursor,
                },
            );
            let mut rendered = Vec::new();
            strings(&view, &mut rendered);
            agent_text.push_str(&rendered.join("\n"));
        }
        for index in 0..53 {
            assert!(agent_text.contains(&format!("Agent {index:03}")));
        }
    }

    #[test]
    fn thread_view_renders_exactly_one_full_agent_card() {
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: false,
            projects: vec![sample_project(0, 1, 3)],
        };
        let project = &snapshot.projects[0];
        let view = render_view(
            &snapshot,
            MissionControlNavigationIntent::Thread {
                project_id: &project.project_id,
                codex_thread_id: &project.agents[1].codex_thread_id,
            },
        );
        let mut rendered = Vec::new();
        strings(&view, &mut rendered);
        let text = rendered.join("\n");
        assert!(text.contains("Agent 001"));
        assert!(text.contains("Objective: Objective 001"));
        assert!(!text.contains("Agent 000"));
        assert!(!text.contains("Agent 002"));
        assert!(text.contains("Conversation link unavailable. Reopen Details to try again."));
        assert!(!view.to_string().contains("\"url\""));
        assert_eq!(
            view["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .filter(
                    |block| block["elements"].as_array().is_some_and(|elements| {
                        elements
                            .iter()
                            .any(|element| element["action_id"] == MISSION_CONTROL_STATUS_ACTION_ID)
                    })
                )
                .count(),
            1
        );
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: exact conversation access from mobile details.
    #[test]
    fn thread_conversation_link_preserves_the_selected_signed_navigation() {
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: false,
            projects: vec![sample_project(0, 1, 3)],
        };
        let project = &snapshot.projects[0];
        let intent = MissionControlNavigationIntent::Thread {
            project_id: &project.project_id,
            codex_thread_id: &project.agents[1].codex_thread_id,
        };
        let navigation = mission_control_navigation_intents(&snapshot, intent)
            .unwrap()
            .into_iter()
            .enumerate()
            .map(|(index, target)| MissionControlNavigation {
                intent: target,
                opaque_value: RadioId::new(if target == intent {
                    "selected-thread-correlation".to_owned()
                } else {
                    format!("other-navigation-{index}")
                })
                .unwrap(),
            })
            .collect::<Vec<_>>();
        let url = "https://workspace.slack.com/archives/C123/p1750000000000001";
        let view = render_slack_app_home(
            &snapshot,
            MissionControlView {
                intent,
                navigation: &navigation,
                conversation_url: Some(url),
            },
        )
        .unwrap();
        let links = view["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|block| block["elements"].as_array())
            .flatten()
            .filter(|element| element.get("url").is_some())
            .collect::<Vec<_>>();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0]["text"]["text"], "Open conversation");
        assert_eq!(links[0]["url"], url);
        assert_eq!(links[0]["action_id"], MISSION_CONTROL_NAVIGATION_ACTION_ID);
        assert_eq!(links[0]["value"], "selected-thread-correlation");
        let text = view.to_string();
        assert!(text.contains("Agent 001"));
        assert!(!text.contains("Agent 000"));
        assert!(!text.contains("Agent 002"));
        assert!(!text.contains("Conversation link unavailable"));
        assert_unique_action_ids_per_block(&view);
    }

    #[test]
    fn conversation_link_is_exposed_only_in_thread_details() {
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: false,
            projects: vec![sample_project(0, 1, 1)],
        };
        let intents = [
            MissionControlNavigationIntent::Overview,
            MissionControlNavigationIntent::Project {
                project_id: &snapshot.projects[0].project_id,
                environment_after: None,
                agent_after: None,
            },
        ];
        for intent in intents {
            let view = render_view_with_conversation(
                &snapshot,
                intent,
                Some("https://workspace.slack.com/archives/C123/p1750000000000001"),
            );
            let text = view.to_string();
            assert!(!text.contains("\"url\""));
            assert!(!text.contains("Conversation link unavailable"));
            if matches!(intent, MissionControlNavigationIntent::Project { .. }) {
                assert!(text.contains("Details"));
            }
        }
    }

    #[test]
    fn navigation_action_ids_are_unique_within_every_actions_block() {
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            runtime_controller_available: false,
            projects: vec![sample_project(0, 19, 53)],
        };
        let project = &snapshot.projects[0];
        let views = [
            render_view(&snapshot, MissionControlNavigationIntent::Overview),
            render_view(
                &snapshot,
                MissionControlNavigationIntent::Project {
                    project_id: &project.project_id,
                    environment_after: Some(&project.environments[7].environment_id),
                    agent_after: Some(&project.agents[23].codex_thread_id),
                },
            ),
            render_view_with_conversation(
                &snapshot,
                MissionControlNavigationIntent::Thread {
                    project_id: &project.project_id,
                    codex_thread_id: &project.agents[0].codex_thread_id,
                },
                Some("https://workspace.slack.com/archives/C123/p1750000000000001"),
            ),
        ];

        for view in &views {
            assert_unique_action_ids_per_block(view);
        }

        let thread_navigation_blocks = views[2]["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|block| {
                block["elements"].as_array().is_some_and(|elements| {
                    elements
                        .iter()
                        .any(|element| element["action_id"] == MISSION_CONTROL_NAVIGATION_ACTION_ID)
                })
            })
            .count();
        assert_eq!(thread_navigation_blocks, 3);
    }
}
