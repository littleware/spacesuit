use serde_json::{Value, json};

use crate::{ProjectNotificationPolicy, RadioError, RadioErrorCode, RadioId, RadioTimestamp};

const MAX_VISIBLE_PROJECTS: usize = 12;
const MAX_VISIBLE_ENVIRONMENTS_PER_PROJECT: usize = 8;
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlEnvironment {
    pub environment_id: RadioId,
    pub state: MissionControlEnvironmentState,
    pub is_default: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlProject {
    pub display_name: String,
    pub environment_count: usize,
    pub environments: Vec<MissionControlEnvironment>,
    pub last_update: Option<RadioTimestamp>,
    pub live_session_count: usize,
    pub notification_policy: ProjectNotificationPolicy,
    pub threads: MissionControlThreadCounts,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionControlSnapshot {
    pub radio_enabled: bool,
    pub projects: Vec<MissionControlProject>,
}

/// Render only trusted route/controller facts. Semantic task fields are omitted
/// until an authoritative bounded source exists for them.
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
        MAX_HOME_BLOCKS, MissionControlEnvironment, MissionControlEnvironmentState,
        MissionControlProject, MissionControlSnapshot, MissionControlThreadCounts,
        render_slack_app_home,
    };
    use crate::{ProjectNotificationPolicy, RadioId};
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
        let project = MissionControlProject {
            display_name: "Spacesuit".to_owned(),
            environment_count: 2,
            environments: vec![
                MissionControlEnvironment {
                    environment_id: RadioId::new("environment-primary").unwrap(),
                    state: MissionControlEnvironmentState::Available,
                    is_default: true,
                },
                MissionControlEnvironment {
                    environment_id: RadioId::new("environment-review").unwrap(),
                    state: MissionControlEnvironmentState::Stopped,
                    is_default: false,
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
        };
        let snapshot = MissionControlSnapshot {
            radio_enabled: true,
            projects: vec![project; 64],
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
        assert!(text.contains("52 additional projects"));
        assert!(!text.contains("sha256:"));
        assert!(!text.contains("app-server"));
        assert!(!text.contains("diff"));
    }
}
