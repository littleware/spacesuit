use serde_json::{Value, json};

use crate::{
    OpaqueRef, ProjectNotificationPolicy, RadioError, RadioErrorCode, RadioId, RadioTimestamp,
    slack::{
        MISSION_CONTROL_ENVIRONMENT_ACTION_ID, MISSION_CONTROL_INTERRUPT_ACTION_ID,
        MISSION_CONTROL_MORE_ACTION_ID, MISSION_CONTROL_MORE_ARCHIVE, MISSION_CONTROL_MORE_FORK,
        MISSION_CONTROL_MORE_MODELS, MISSION_CONTROL_STATUS_ACTION_ID,
        MISSION_CONTROL_STEER_ACTION_ID, escape_slack_text,
    },
};

const MAX_VISIBLE_PROJECTS: usize = 12;
const MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT: usize = 8;
// Each visible agent consumes two Block Kit blocks. Twenty-four cards leave
// room for the maximum project summaries and the truncation notice while
// staying below Slack's 100-block App Home limit.
const MAX_VISIBLE_AGENTS: usize = 24;
const MAX_HOME_BLOCKS: usize = 100;
const MAX_BLOCK_TEXT_CHARACTERS: usize = 3_000;
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct MissionControlThreadCounts {
    pub working: usize,
    pub idle: usize,
    pub attention: usize,
    pub unavailable: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MissionControlThreadState {
    Working,
    Idle,
    Attention,
    Unavailable,
}

impl MissionControlThreadCounts {
    pub fn record(&mut self, state: MissionControlThreadState) {
        match state {
            MissionControlThreadState::Working => self.working += 1,
            MissionControlThreadState::Idle => self.idle += 1,
            MissionControlThreadState::Attention => self.attention += 1,
            MissionControlThreadState::Unavailable => self.unavailable += 1,
        }
    }

    #[must_use]
    pub const fn total(self) -> usize {
        self.working + self.idle + self.attention + self.unavailable
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MissionControlEnvironmentState {
    Available,
    Unavailable,
    Stopped,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MissionControlAgentState {
    Working,
    Idle,
    Waiting,
    Failed,
    Completed,
    Unavailable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlAgent {
    pub status_correlation: RadioId,
    pub fork_correlation: RadioId,
    pub models_correlation: RadioId,
    pub archive_correlation: RadioId,
    pub steer_interaction_correlation_ref: Option<OpaqueRef>,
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlEnvironment {
    pub environment_id: RadioId,
    pub state: MissionControlEnvironmentState,
    pub is_default: bool,
    /// Opaque Hub-authored selector for this exact current environment route.
    /// Absent routes remain visible but cannot become attachment authority.
    pub chooser_correlation: Option<RadioId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlSnapshot {
    pub radio_enabled: bool,
    pub projects: Vec<MissionControlProject>,
}

/// Render trusted route/controller facts plus bounded semantic fields emitted
/// by the attached app-server. Missing facts remain visibly unavailable.
pub(crate) fn render_slack_app_home(
    snapshot: &MissionControlSnapshot,
) -> Result<Value, RadioError> {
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
    let mut blocks = vec![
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
    ];

    let mut visible_agents = 0_usize;
    for project in snapshot.projects.iter().take(MAX_VISIBLE_PROJECTS) {
        let session_health = if project.environment_count == 0 {
            "unavailable".to_owned()
        } else if project.live_session_count == project.environment_count {
            "available".to_owned()
        } else {
            format!(
                "{} of {} available",
                project.live_session_count, project.environment_count
            )
        };
        let last_update = project.last_update.as_ref().map_or_else(
            || "Unavailable".to_owned(),
            |value| value.as_str().to_owned(),
        );
        let mut environment_lines = project
            .environments
            .iter()
            .take(MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT)
            .map(|environment| {
                format!(
                    "• `{}` · {}{}",
                    environment.environment_id,
                    match environment.state {
                        MissionControlEnvironmentState::Available => "available",
                        MissionControlEnvironmentState::Unavailable => "unavailable",
                        MissionControlEnvironmentState::Stopped => "stopped",
                    },
                    if environment.is_default {
                        " · default"
                    } else {
                        ""
                    },
                )
            })
            .collect::<Vec<_>>();
        if project.environments.len() > MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT {
            environment_lines.push(format!(
                "• {} additional environments",
                project.environments.len() - MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT
            ));
        }
        let environment_details = if environment_lines.is_empty() {
            "No registered environments".to_owned()
        } else {
            format!("Environments:\n{}", environment_lines.join("\n"))
        };
        blocks.push(json!({
            "type": "header",
            "text": {"type": "plain_text", "text": project.display_name}
        }));
        blocks.push(json!({
            "type": "section",
            "text": {
                "type": "mrkdwn",
                "text": format!(
                    "{} environment{} · sessions {}\n{}\nThreads: {} working · {} idle · {} attention · {} unavailable\nNotifications: {}\nUpdated: {}",
                    project.environment_count,
                    plural(project.environment_count),
                    session_health,
                    environment_details,
                    project.threads.working,
                    project.threads.idle,
                    project.threads.attention,
                    project.threads.unavailable,
                    notification_policy_label(project.notification_policy),
                    last_update,
                )
            }
        }));
        let environment_options = project
            .environments
            .iter()
            .take(MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT)
            .filter_map(|environment| {
                environment.chooser_correlation.as_ref().map(|correlation| {
                    json!({
                        "text": {
                            "type": "plain_text",
                            "text": prefix_chars(
                                environment.environment_id.as_str(),
                                75,
                            ),
                            "emoji": false,
                        },
                        "value": correlation.as_str(),
                    })
                })
            })
            .collect::<Vec<_>>();
        if !environment_options.is_empty() {
            blocks.push(json!({
                "type": "actions",
                "elements": [{
                    "type": "static_select",
                    "action_id": MISSION_CONTROL_ENVIRONMENT_ACTION_ID,
                    "placeholder": {
                        "type": "plain_text",
                        "text": "Open environment",
                        "emoji": false,
                    },
                    "options": environment_options,
                }]
            }));
        }
        for agent in project
            .agents
            .iter()
            .take(MAX_VISIBLE_AGENTS.saturating_sub(visible_agents))
        {
            visible_agents += 1;
            let title = escaped_or(agent.title.as_deref(), "Untitled Codex thread");
            let objective = escaped_or(agent.objective.as_deref(), "Unavailable");
            let current_step = escaped_or(agent.current_step.as_deref(), "Unavailable");
            let blocker = escaped_or(agent.blocker.as_deref(), "None reported");
            let latest = escaped_or(agent.latest.as_deref(), "Unavailable");
            let next_step = escaped_or(agent.next_step.as_deref(), "Unavailable");
            let model = escaped_or(agent.model.as_deref(), "default");
            let effort = escaped_or(agent.effort.as_deref(), "default");
            let updated = agent.updated_at.as_ref().map_or_else(
                || "Unavailable".to_owned(),
                |value| value.as_str().to_owned(),
            );
            blocks.push(json!({
                "type": "section",
                "text": {
                    "type": "mrkdwn",
                    "text": format!(
                        "*{}* · `{}`\nEnvironment: `{}` · {} · {}\nObjective: {}\nCurrent: {}\nBlocker: {}\nLatest: {}\nNext: {}\nModel: `{}` · effort `{}` · updated {}",
                        title,
                        agent.codex_thread_id,
                        agent.environment_id,
                        agent_state_label(agent.state),
                        if agent.shared_environment {
                            "shared workspace"
                        } else {
                            "isolated environment"
                        },
                        objective,
                        current_step,
                        blocker,
                        latest,
                        next_step,
                        model,
                        effort,
                        updated,
                    )
                }
            }));
            let mut actions = Vec::with_capacity(4);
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
            blocks.push(json!({
                "type": "actions",
                "elements": actions
            }));
        }
    }
    if snapshot.projects.len() > MAX_VISIBLE_PROJECTS {
        blocks.push(json!({
            "type": "context",
            "elements": [{
                "type": "mrkdwn",
                "text": format!(
                    "{} additional projects are registered. Open their project channels for details.",
                    snapshot.projects.len() - MAX_VISIBLE_PROJECTS
                )
            }]
        }));
    }
    let view = json!({"type": "home", "blocks": blocks});
    validate_slack_app_home(&view)?;
    Ok(view)
}

pub(crate) fn validate_slack_app_home(view: &Value) -> Result<(), RadioError> {
    let blocks = view
        .get("blocks")
        .and_then(Value::as_array)
        .filter(|blocks| blocks.len() <= MAX_HOME_BLOCKS)
        .ok_or_else(malformed_home)?;
    if view.get("type").and_then(Value::as_str) != Some("home")
        || blocks.iter().any(block_exceeds_text_bound)
    {
        return Err(malformed_home());
    }
    Ok(())
}

fn block_exceeds_text_bound(block: &Value) -> bool {
    match block {
        Value::String(value) => value.chars().count() > MAX_BLOCK_TEXT_CHARACTERS,
        Value::Array(values) => values.iter().any(block_exceeds_text_bound),
        Value::Object(values) => values.values().any(block_exceeds_text_bound),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

fn escaped_or(value: Option<&str>, fallback: &str) -> String {
    value.map_or_else(|| fallback.to_owned(), escape_slack_text)
}

fn prefix_chars(value: &str, maximum: usize) -> String {
    value.chars().take(maximum).collect()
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
    use super::{
        MAX_HOME_BLOCKS, MissionControlAgent, MissionControlAgentState, MissionControlEnvironment,
        MissionControlEnvironmentState, MissionControlProject, MissionControlSnapshot,
        MissionControlThreadCounts, render_slack_app_home,
    };
    use crate::{
        OpaqueRef, ProjectNotificationPolicy, RadioId,
        slack::{
            MISSION_CONTROL_ENVIRONMENT_ACTION_ID, MISSION_CONTROL_INTERRUPT_ACTION_ID,
            MISSION_CONTROL_MORE_ACTION_ID, MISSION_CONTROL_STATUS_ACTION_ID,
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
                },
                MissionControlEnvironment {
                    environment_id: RadioId::new("environment-review").unwrap(),
                    state: MissionControlEnvironmentState::Stopped,
                    is_default: false,
                    chooser_correlation: None,
                },
            ],
            last_update: Some(crate::RadioTimestamp::new("2026-08-30T01:02:03Z").unwrap()),
            live_session_count: 1,
            notification_policy: ProjectNotificationPolicy::NeedsAttention,
            threads: MissionControlThreadCounts {
                working: 1,
                idle: 2,
                attention: 3,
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
            projects: vec![project.clone(); 64],
        };
        let view = render_slack_app_home(&snapshot).unwrap();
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
        assert!(text.contains("64 projects · 128 environments · 640 threads"));
        assert!(text.contains("Spacesuit"));
        assert!(text.contains("`environment-primary` · available · default"));
        assert!(text.contains("`environment-review` · stopped"));
        assert!(text.contains("Fix &lt;unsafe&gt; &amp; ship"));
        assert!(text.contains("Objective: Finish the bounded control plane"));
        assert!(text.contains("Current: Run Windows qualification"));
        assert!(text.contains("Next: Verify restart recovery"));
        assert!(text.contains("52 additional projects"));
        assert!(!text.contains("sha256:"));
        assert!(!text.contains("app-server"));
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
                MISSION_CONTROL_STEER_ACTION_ID,
                MISSION_CONTROL_INTERRUPT_ACTION_ID,
                MISSION_CONTROL_STATUS_ACTION_ID,
                MISSION_CONTROL_MORE_ACTION_ID,
            ]
        );
        assert_eq!(
            agent_actions["elements"][0]["value"],
            "steer-control-correlation-1"
        );
        assert_eq!(
            agent_actions["elements"][1]["value"],
            "interrupt-control-correlation-1"
        );
        assert_eq!(agent_actions["elements"][2]["value"], "mcc.status-token");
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
        let idle_view = render_slack_app_home(&MissionControlSnapshot {
            radio_enabled: true,
            projects: vec![no_active_controls],
        })
        .unwrap();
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

        project.agents = vec![project.agents[0].clone(); 64];
        let maximum_view = render_slack_app_home(&MissionControlSnapshot {
            radio_enabled: true,
            projects: vec![project; 64],
        })
        .unwrap();
        assert!(maximum_view["blocks"].as_array().unwrap().len() <= MAX_HOME_BLOCKS);
    }
}
