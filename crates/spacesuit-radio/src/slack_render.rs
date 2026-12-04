use crate::hub_state::ProjectPreference;
use crate::mission_control::*;
use crate::{
    ProjectNotificationPolicy, RadioError, RadioId, RadioTimestamp,
    slack::{
        MISSION_CONTROL_ANSWER_ACTION_ID, MISSION_CONTROL_ENVIRONMENT_ACTION_ID,
        MISSION_CONTROL_INTERRUPT_ACTION_ID, MISSION_CONTROL_LIFECYCLE_ACTION_ID,
        MISSION_CONTROL_MORE_ACTION_ID, MISSION_CONTROL_MORE_ARCHIVE, MISSION_CONTROL_MORE_FORK,
        MISSION_CONTROL_MORE_MODELS, MISSION_CONTROL_NAVIGATION_ACTION_ID,
        MISSION_CONTROL_NEW_PROJECT_TASK_ACTION_ID, MISSION_CONTROL_NEW_TASK_ACTION_ID,
        MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID, MISSION_CONTROL_REVIEW_ACTION_ID,
        MISSION_CONTROL_STATUS_ACTION_ID, MISSION_CONTROL_STEER_ACTION_ID, escape_slack_text,
    },
};
use serde_json::{Value, json};

pub(crate) const MAX_HOME_BLOCKS: usize = 100;
const MAX_ACTION_ELEMENTS: usize = 25;
const MAX_BLOCK_TEXT_CHARACTERS: usize = 3_000;
pub(crate) const MAX_TASK_REPORT_CHARACTERS: usize = 1_500;
const MAX_TASK_REPORT_TITLE_CHARACTERS: usize = 96;
const MAX_TASK_REPORT_VALUE_CHARACTERS: usize = 128;
const MAX_PROJECT_CARD_TITLE_CHARACTERS: usize = 96;

pub(crate) fn render_slack_app_home(
    snapshot: &MissionControlSnapshot,
    view: MissionControlView<'_>,
) -> Result<Value, RadioError> {
    render_provider_view(
        crate::provider_requests::ProviderViewPresentation::MissionControl {
            snapshot,
            view: &view,
        },
    )
}

fn render_mission_control(
    snapshot: &MissionControlSnapshot,
    view: &MissionControlView<'_>,
) -> Result<Value, RadioError> {
    let mut blocks = match &view.intent {
        MissionControlNavigationIntent::Overview
        | MissionControlNavigationIntent::NeedsYou { .. }
        | MissionControlNavigationIntent::AllWork { .. } => render_tasks(snapshot, view)?,
        MissionControlNavigationIntent::Projects => render_projects(snapshot, view.navigation)?,
        MissionControlNavigationIntent::Project {
            project_id,
            environment_after,
            task_after,
        } => render_project(
            snapshot,
            exact_project(snapshot, project_id)?,
            *environment_after,
            task_after.as_ref(),
            view,
        )?,
        MissionControlNavigationIntent::Thread {
            project_id,
            codex_thread_id,
            request_page,
        } => render_thread(
            snapshot,
            exact_project(snapshot, project_id)?,
            codex_thread_id,
            *request_page,
            view.navigation,
            view.conversation_url,
        )?,
    };
    if let Some(correlation) = view.new_task_correlation {
        let action_id = match view.intent {
            MissionControlNavigationIntent::Project { .. }
            | MissionControlNavigationIntent::Thread { .. } => {
                MISSION_CONTROL_NEW_PROJECT_TASK_ACTION_ID
            }
            _ => MISSION_CONTROL_NEW_TASK_ACTION_ID,
        };
        blocks.insert(
            1,
            json!({"type": "actions", "elements": [{
                "type": "button", "action_id": action_id,
                "text": {"type": "plain_text", "text": "New task"},
                "value": correlation, "style": "primary",
            }]}),
        );
    }
    let view = json!({"type": "home", "blocks": blocks});
    validate_slack_app_home(&view)?;
    Ok(view)
}

pub(crate) fn primary_navigation(
    navigation: &[MissionControlNavigation<'_>],
    current: &MissionControlNavigationIntent<'_>,
) -> Result<Value, RadioError> {
    let mut needs_you = navigation_button(
        "Needs you",
        navigation_value(navigation, MissionControlNavigationIntent::Overview)?,
    );
    let mut all_work = navigation_button(
        "All work",
        navigation_value(
            navigation,
            MissionControlNavigationIntent::AllWork { after: None },
        )?,
    );
    all_work["action_id"] = json!(format!("{MISSION_CONTROL_NAVIGATION_ACTION_ID}_all_work"));
    let mut projects = navigation_button(
        "Projects",
        navigation_value(navigation, MissionControlNavigationIntent::Projects)?,
    );
    projects["action_id"] = json!(format!("{MISSION_CONTROL_NAVIGATION_ACTION_ID}_projects"));
    match current {
        MissionControlNavigationIntent::Overview
        | MissionControlNavigationIntent::NeedsYou { .. } => needs_you["style"] = json!("primary"),
        MissionControlNavigationIntent::AllWork { .. }
        | MissionControlNavigationIntent::Thread { .. } => all_work["style"] = json!("primary"),
        MissionControlNavigationIntent::Projects
        | MissionControlNavigationIntent::Project { .. } => projects["style"] = json!("primary"),
    }
    Ok(json!({"type": "actions", "elements": [
        needs_you, all_work, projects,
    ]}))
}

pub(crate) fn render_tasks(
    snapshot: &MissionControlSnapshot,
    view: &MissionControlView<'_>,
) -> Result<Vec<Value>, RadioError> {
    let (needs_you, after) = task_view_cursor(&view.intent);
    let page = task_page(snapshot, needs_you, after)?;
    let mut blocks = mission_control_header(snapshot);
    blocks.push(primary_navigation(view.navigation, &view.intent)?);
    blocks.push(json!({"type": "context", "elements": [{"type": "plain_text", "text":
        page_label(if needs_you { "Needs you" } else { "All work" }, page.start, page.items.len(), page.total)
    }]}));
    if page.items.is_empty() {
        blocks.push(json!({"type": "section", "text": {"type": "plain_text", "text": if needs_you {
            "No tasks currently need your attention in the available task state. Use All work to see activity or Projects to check connections."
        } else { "No tasks are available. Open Projects to inspect registered environments." }}}));
    }
    for (project, item) in page.items {
        push_work_row(&mut blocks, project, item, view)?;
    }
    for (label, cursor) in [
        ("Previous tasks", page.previous_after),
        ("Next tasks", page.next_after.map(Some)),
    ] {
        if let Some(after) = cursor {
            let intent = if needs_you {
                MissionControlNavigationIntent::NeedsYou { after }
            } else {
                MissionControlNavigationIntent::AllWork { after }
            };
            blocks.push(
                json!({"type": "actions", "elements": [navigation_button(label,
                navigation_value(view.navigation, intent)?) ]}),
            );
        }
    }
    Ok(blocks)
}

pub(crate) fn render_projects(
    snapshot: &MissionControlSnapshot,
    navigation: &[MissionControlNavigation<'_>],
) -> Result<Vec<Value>, RadioError> {
    let mut blocks = mission_control_header(snapshot);
    blocks.push(primary_navigation(
        navigation,
        &MissionControlNavigationIntent::Projects,
    )?);
    let projects = sorted_projects(snapshot)?;
    if projects.is_empty() {
        blocks.push(json!({"type": "context", "elements": [{"type": "plain_text", "text": "No registered projects"}]}));
    }
    // A single selector preserves access to every project even when individual
    // summary cards cannot all fit in Slack's one-hundred-block envelope.
    if !projects.is_empty() {
        let options = projects
            .iter()
            .map(|project| {
                Ok(json!({
                    "text": {"type": "plain_text", "text": bounded_text(&project.display_name, 75)},
                    "value": navigation_value(navigation, project_intent(project))?,
                }))
            })
            .collect::<Result<Vec<_>, RadioError>>()?;
        blocks.push(
            json!({"type": "actions", "elements": [{"type": "static_select",
                "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
                "placeholder": {"type": "plain_text", "text": "Open project"}, "options": options,
            }]}),
        );
    }
    // Two bounded summaries per section fit the complete supported 100-project inventory.
    for pair in projects.chunks(2) {
        let fields = pair
            .iter()
            .map(|project| project_overview_card(project)["text"].clone())
            .collect::<Vec<_>>();
        blocks.push(json!({"type": "section", "fields": fields}));
    }
    Ok(blocks)
}
pub(crate) fn project_overview_card(project: &MissionControlProject) -> Value {
    let needs_you = project
        .agents
        .iter()
        .filter(|agent| task_priority(agent) == 0)
        .count()
        + project
            .blank_tasks
            .iter()
            .filter(|task| blank_task_priority(task) == 0)
            .count();
    let working = project
        .agents
        .iter()
        .filter(|agent| task_priority(agent) == 1)
        .count();
    json!({
        "type": "section",
        "text": {
            "type": "mrkdwn",
            "text": format!(
                "*{}*\n{} task{} · Needs you: {} · Working: {}\n{} environment{} · Notifications: {}",
                bounded_text(
                    &escape_slack_text(&project.display_name),
                    MAX_PROJECT_CARD_TITLE_CHARACTERS,
                ),
                project.threads.total() + project.blank_tasks.len(),
                plural(project.threads.total() + project.blank_tasks.len()),
                needs_you,
                working,
                project.environment_count,
                plural(project.environment_count),
                notification_policy_label(project.notification_policy),
            )
        }
    })
}

pub(crate) fn render_project<'a>(
    snapshot: &MissionControlSnapshot,
    project: &'a MissionControlProject,
    environment_after: Option<&'a RadioId>,
    task_after: Option<&MissionControlTaskCursor>,
    view: &MissionControlView<'a>,
) -> Result<Vec<Value>, RadioError> {
    let (environments, tasks) = project_pages(project, environment_after, task_after)?;
    let mut blocks = mission_control_header(snapshot);
    blocks.push(primary_navigation(view.navigation, &view.intent)?);
    blocks.push(json!({"type": "header", "text": {"type": "plain_text", "text": bounded_text(&project.display_name, 150)}}));
    blocks.push(project_summary(snapshot, project, &environments));
    for current in [
        ProjectPreference::Notifications(project.notification_policy),
        ProjectPreference::ShowSlackProgress(project.show_slack_progress),
    ] {
        blocks.push(project_preference_control(snapshot, project, current)?);
    }
    push_environment_actions(
        &mut blocks,
        snapshot.runtime_controller_available,
        &environments.items,
        &project.display_name,
    );
    for (label, cursor) in [
        ("Previous environments", environments.previous_after),
        ("Next environments", environments.next_after.map(Some)),
    ] {
        if let Some(environment_after) = cursor {
            blocks.push(
                json!({"type": "actions", "elements": [navigation_button(label, navigation_value(
                view.navigation, MissionControlNavigationIntent::Project {
                    project_id: &project.project_id, environment_after, task_after: task_after.cloned(),
                },
            )?)]}),
            );
        }
    }
    blocks.push(
        json!({"type": "context", "elements": [{"type": "plain_text", "text":
            page_label("Tasks", tasks.start, tasks.items.len(), tasks.total)
        }]}),
    );
    for (project, item) in tasks.items {
        push_work_row(&mut blocks, project, item, view)?;
    }
    for (label, cursor) in [
        ("Previous tasks", tasks.previous_after),
        ("Next tasks", tasks.next_after.map(Some)),
    ] {
        if let Some(task_after) = cursor {
            blocks.push(
                json!({"type": "actions", "elements": [navigation_button(label, navigation_value(
                view.navigation, MissionControlNavigationIntent::Project {
                    project_id: &project.project_id, environment_after, task_after,
                },
            )?)]}),
            );
        }
    }
    Ok(blocks)
}

pub(crate) fn project_preference_control(
    snapshot: &MissionControlSnapshot,
    project: &MissionControlProject,
    current: ProjectPreference,
) -> Result<Value, RadioError> {
    let (label, description) = match current {
        ProjectPreference::Notifications(_) => (
            "Notifications",
            if snapshot.radio_enabled {
                "Needs you shows attention under every notification setting."
            } else {
                "Radio is disabled. Enable it locally to change notifications from Slack."
            },
        ),
        ProjectPreference::ShowSlackProgress(_) => (
            "Show Codex progress in Slack",
            "Post Codex updates between your message and the final answer.",
        ),
    };
    let mut block = json!({
        "type": "section",
        "text": {"type": "plain_text", "text": format!(
            "{label}: {}\n{description}", preference_label(current)
        )},
    });
    let Some(choices) = project
        .notification_choices
        .as_ref()
        .filter(|_| snapshot.radio_enabled)
    else {
        return Ok(block);
    };
    if choices
        .iter()
        .map(|choice| &choice.correlation)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != choices.len()
    {
        return Err(malformed_home());
    }
    let mut options = Vec::new();
    let mut initial = None;
    let allowed: &[ProjectPreference] = match current {
        ProjectPreference::Notifications(_) => {
            &ProjectNotificationPolicy::ALL.map(ProjectPreference::Notifications)
        }
        ProjectPreference::ShowSlackProgress(_) => &ProjectPreference::PROGRESS_CHOICES,
    };
    for &selection in allowed {
        let mut matches = choices
            .iter()
            .filter(|choice| choice.selection == selection);
        let choice = matches.next().ok_or_else(malformed_home)?;
        if matches.next().is_some() {
            return Err(malformed_home());
        }
        let option = json!({
            "text": {"type": "plain_text", "text": preference_label(selection)},
            "value": choice.correlation.as_str(),
        });
        if selection == current {
            initial = Some(option.clone());
        }
        options.push(option);
    }
    // Slack scopes action IDs to the containing block. Both selectors carry
    // the same opaque request shape; the signed value identifies the setting.
    block["accessory"] = json!({
        "type": "static_select",
        "action_id": MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID,
        "placeholder": {"type": "plain_text", "text": label},
        "initial_option": initial.ok_or_else(malformed_home)?,
        "options": options,
    });
    Ok(block)
}

const fn preference_label(selection: ProjectPreference) -> &'static str {
    match selection {
        ProjectPreference::Notifications(policy) => notification_policy_label(policy),
        ProjectPreference::ShowSlackProgress(true) => "On",
        ProjectPreference::ShowSlackProgress(false) => "Off",
    }
}

pub(crate) fn push_work_row(
    blocks: &mut Vec<Value>,
    project: &MissionControlProject,
    item: WorkItem<'_>,
    view: &MissionControlView<'_>,
) -> Result<(), RadioError> {
    match item {
        WorkItem::Thread(agent) => push_task_row(blocks, project, agent, view),
        WorkItem::Blank(task) => push_blank_task_row(blocks, project, task, view),
    }
}

pub(crate) fn push_blank_task_row(
    blocks: &mut Vec<Value>,
    project: &MissionControlProject,
    task: &MissionControlBlankTask,
    view: &MissionControlView<'_>,
) -> Result<(), RadioError> {
    if task.detail.chars().count() > 1_000 {
        return Err(malformed_home());
    }
    let state = match task.state {
        MissionControlBlankTaskState::Starting => "Starting",
        MissionControlBlankTaskState::Ready => "Ready",
        MissionControlBlankTaskState::Failed => "Setup failed",
        MissionControlBlankTaskState::Unavailable => "Unavailable",
    };
    let mut text = format!(
        "*New task*\n{}{}\n*{state}* · {}\n{}",
        bounded_text(&escape_slack_text(&project.display_name), 80),
        task.environment_id
            .as_ref()
            .map(|id| format!(" · {}", bounded_text(&escape_slack_text(id.as_str()), 80)))
            .unwrap_or_default(),
        activity_age(task.updated_at.as_ref(), view.observed_at),
        bounded_text(&escape_slack_text(&task.detail), 240),
    );
    if task.state == MissionControlBlankTaskState::Ready {
        text.push_str("\nSend your first message in the task conversation to begin.");
    }
    let mut matches = view.blank_task_links.iter().filter(|link| {
        link.project_id == &project.project_id && link.destination_id == &task.destination_id
    });
    let link = matches.next();
    if matches.next().is_some() {
        return Err(malformed_home());
    }
    let mut block = json!({"type": "section", "text": {"type": "mrkdwn", "text": text}});
    if let Some(link) = link {
        let mut open = navigation_button(
            "Open task",
            navigation_value(view.navigation, project_intent(project))?,
        );
        open["url"] = json!(link.url);
        block["accessory"] = open;
    } else {
        block["text"]["text"] = json!(format!(
            "{text}\nConversation link unavailable; refresh Home."
        ));
    }
    blocks.push(block);
    Ok(())
}

pub(crate) fn push_task_row(
    blocks: &mut Vec<Value>,
    project: &MissionControlProject,
    agent: &MissionControlAgent,
    view: &MissionControlView<'_>,
) -> Result<(), RadioError> {
    let pending_requests = available_pending_requests(agent)?;
    let title = agent
        .objective
        .as_deref()
        .or(agent.title.as_deref())
        .unwrap_or("Untitled task");
    let update = match agent.attention {
        MissionControlAttention::Approval
        | MissionControlAttention::Question
        | MissionControlAttention::Blocked => agent
            .blocker
            .as_deref()
            .or(agent.current_step.as_deref())
            .or(agent.latest.as_deref()),
        MissionControlAttention::None
            if matches!(
                agent.state,
                MissionControlAgentState::Failed | MissionControlAgentState::Unavailable
            ) =>
        {
            agent.blocker.as_deref().or(agent.latest.as_deref())
        }
        MissionControlAttention::None if agent.state == MissionControlAgentState::Working => {
            agent.current_step.as_deref().or(agent.latest.as_deref())
        }
        MissionControlAttention::None => agent.latest.as_deref().or(agent.current_step.as_deref()),
    };
    let mut text = format!(
        "*{}*\n{} · {}\n*{}* · {}",
        bounded_text(&escape_slack_text(title), 180),
        bounded_text(&escape_slack_text(&project.display_name), 80),
        compact_environment_label(project, agent),
        task_state_label(agent),
        activity_age(agent.updated_at.as_ref(), view.observed_at),
    );
    if let Some(update) = update {
        text.push('\n');
        text.push_str(&bounded_text(&escape_slack_text(update), 240));
    }
    let unavailable = agent.pending_request_count - pending_requests.len();
    if unavailable > 0 {
        text.push('\n');
        text.push_str(&unavailable_request_text(unavailable));
    }
    let intent = MissionControlNavigationIntent::Thread {
        project_id: &project.project_id,
        codex_thread_id: &agent.codex_thread_id,
        request_page: 0,
    };
    let mut links = view.task_links.iter().filter(|link| {
        link.project_id == &project.project_id && link.codex_thread_id == &agent.codex_thread_id
    });
    let link = links.next();
    if links.next().is_some() {
        return Err(malformed_home());
    }
    let value = navigation_value(view.navigation, intent)?;
    let detail_label = if agent.pending_request_count > 1 {
        "Review requests"
    } else {
        "Details"
    };
    let mut open = navigation_button(
        if link.is_some() {
            "Open task"
        } else {
            detail_label
        },
        value,
    );
    if let Some(link) = link {
        open["url"] = json!(link.url);
    } else {
        text.push_str(&format!(
            "\nConversation link unavailable; open {detail_label} to retry."
        ));
    }
    blocks.push(
        json!({"type": "section", "text": {"type": "mrkdwn", "text": text}, "accessory": open}),
    );
    let mut actions = Vec::with_capacity(2);
    if let [request] = pending_requests.as_slice()
        && agent.pending_request_count == 1
    {
        actions.push(pending_request_button(request));
    }
    if link.is_some() {
        actions.push(navigation_button(detail_label, value));
    }
    if !actions.is_empty() {
        blocks.push(json!({"type": "actions", "elements": actions}));
    }
    Ok(())
}

pub(crate) fn pending_request_button(request: &MissionControlPendingRequest) -> Value {
    let (label, action_id) = match request.kind {
        MissionControlPendingRequestKind::Question => ("Answer", MISSION_CONTROL_ANSWER_ACTION_ID),
        MissionControlPendingRequestKind::Approval => ("Review", MISSION_CONTROL_REVIEW_ACTION_ID),
    };
    json!({
        "type": "button",
        "action_id": action_id,
        "text": {"type": "plain_text", "text": label},
        "value": request.interaction_correlation_ref.as_str(),
    })
}

pub(crate) fn unavailable_request_text(count: usize) -> String {
    format!(
        "Request display unavailable for {count} pending request{}. Open the task for current details.",
        plural(count),
    )
}

fn push_pending_requests(
    blocks: &mut Vec<Value>,
    agent: &MissionControlAgent,
    page: usize,
) -> Result<(), RadioError> {
    let requests = available_pending_requests(agent)?;
    for (index, request) in requests
        .iter()
        .enumerate()
        .skip(page * PENDING_REQUEST_PAGE_SIZE)
        .take(PENDING_REQUEST_PAGE_SIZE)
    {
        let kind = match request.kind {
            MissionControlPendingRequestKind::Question => "Question",
            MissionControlPendingRequestKind::Approval => "Approval",
        };
        blocks.push(json!({
            "type": "section",
            "text": {"type": "mrkdwn", "text": format!(
                "*{kind} {}*\n{}",
                index + 1,
                escape_slack_text(&request.preview),
            )},
            "accessory": pending_request_button(request),
        }));
    }
    let unavailable = agent.pending_request_count - requests.len();
    if unavailable > 0 {
        blocks.push(json!({
            "type": "context",
            "elements": [{"type": "plain_text", "text": unavailable_request_text(unavailable)}],
        }));
    }
    Ok(())
}

pub(crate) fn compact_environment_label(
    project: &MissionControlProject,
    agent: &MissionControlAgent,
) -> String {
    let mut matches = project
        .environments
        .iter()
        .filter(|environment| environment.environment_id == agent.environment_id);
    if matches
        .next()
        .is_some_and(|environment| environment.is_default)
        && matches.next().is_none()
    {
        "Default environment".to_owned()
    } else {
        bounded_text(agent.environment_id.as_str(), 80)
    }
}

pub(crate) fn activity_age(
    updated_at: Option<&RadioTimestamp>,
    observed_at: &RadioTimestamp,
) -> String {
    let Some(updated_at) = updated_at else {
        return "Activity time unavailable".to_owned();
    };
    let seconds = observed_at.instant().as_second() - updated_at.instant().as_second();
    if seconds < 0 {
        return "Activity time ahead of this view".to_owned();
    }
    if seconds < 60 {
        "Just now".to_owned()
    } else if seconds < 3600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86400 {
        format!("{}h ago", seconds / 3600)
    } else {
        format!("{}d ago", seconds / 86400)
    }
}
pub(crate) fn render_thread<'a>(
    snapshot: &MissionControlSnapshot,
    project: &'a MissionControlProject,
    codex_thread_id: &'a RadioId,
    request_page: usize,
    navigation: &[MissionControlNavigation<'a>],
    conversation_url: Option<&str>,
) -> Result<Vec<Value>, RadioError> {
    let agent = exact_agent(project, codex_thread_id)?;
    let last =
        available_pending_requests(agent)?.len().saturating_sub(1) / PENDING_REQUEST_PAGE_SIZE;
    let request_page = request_page.min(last);
    let mut blocks = mission_control_header(snapshot);
    blocks.push(primary_navigation(
        navigation,
        &MissionControlNavigationIntent::Thread {
            project_id: &project.project_id,
            codex_thread_id,
            request_page,
        },
    )?);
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
                        task_after: None,
                    },
                )?,
            ),
            navigation_button(
                "Projects",
                navigation_value(navigation, MissionControlNavigationIntent::Projects)?,
            ),
        ]
        .into_iter()
        .map(|element| json!({"type": "actions", "elements": [element]})),
    );
    push_agent_card(&mut blocks, agent, None);
    push_pending_requests(&mut blocks, agent, request_page)?;
    for (label, page) in [
        ("Previous requests", request_page.checked_sub(1)),
        (
            "More requests",
            (request_page < last).then_some(request_page + 1),
        ),
    ] {
        if let Some(page) = page {
            let intent = MissionControlNavigationIntent::Thread {
                project_id: &project.project_id,
                codex_thread_id,
                request_page: page,
            };
            let button = navigation_button(label, navigation_value(navigation, intent)?);
            blocks.push(json!({"type":"actions","elements":[button]}));
        }
    }
    if let Some(url) = conversation_url {
        let mut open = navigation_button(
            "Open task",
            navigation_value(
                navigation,
                MissionControlNavigationIntent::Thread {
                    project_id: &project.project_id,
                    codex_thread_id,
                    request_page,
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
                "text": "Conversation link unavailable. Retry to request a fresh link.",
            }],
        }));
        blocks.push(json!({
            "type": "actions",
            "elements": [navigation_button(
                "Retry conversation link",
                navigation_value(navigation, MissionControlNavigationIntent::Thread {
                    project_id: &project.project_id,
                    codex_thread_id,
                    request_page,
                })?,
            )],
        }));
    }
    Ok(blocks)
}

pub(crate) fn mission_control_header(snapshot: &MissionControlSnapshot) -> Vec<Value> {
    let mut blocks = vec![json!({
        "type": "header",
        "text": {"type": "plain_text", "text": "Your work"}
    })];
    if !snapshot.radio_enabled {
        blocks.push(
            json!({"type": "context", "elements": [{"type": "plain_text",
                "text": "Task updates are disabled. Open Projects for connection details.",
            }]}),
        );
    }
    blocks
}

pub(crate) fn project_summary(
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
        .map_or("No task activity", RadioTimestamp::as_str);
    let blank_summary = if project.blank_tasks.is_empty() {
        String::new()
    } else {
        let count = |state| {
            project
                .blank_tasks
                .iter()
                .filter(|task| task.state == state)
                .count()
        };
        format!(
            "\nNew tasks: {} starting · {} ready · {} setup failed · {} unavailable",
            count(MissionControlBlankTaskState::Starting),
            count(MissionControlBlankTaskState::Ready),
            count(MissionControlBlankTaskState::Failed),
            count(MissionControlBlankTaskState::Unavailable)
        )
    };
    json!({
        "type": "section",
        "text": {
            "type": "mrkdwn",
            "text": format!(
                "Project: `{}`\n{} environment{} · Radio sessions: {}\n{}\nRuntime Controller: {} · {} registered environment{}\nTasks: {} working · {} idle · {} waiting · {} failed · {} goals complete · {} replies ready · {} unavailable{}\nUpdated: {}",
                project.project_id,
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
                project.threads.reply_ready,
                project.threads.unavailable,
                blank_summary,
                last_update,
            )
        }
    })
}

pub(crate) fn project_radio_session_status(project: &MissionControlProject) -> String {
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

pub(crate) fn push_environment_actions(
    blocks: &mut Vec<Value>,
    controller_available: bool,
    environments: &[&MissionControlEnvironment],
    project_name: &str,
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
            .filter(|environment| {
                !matches!(
                    environment.state,
                    MissionControlEnvironmentState::StopPending
                        | MissionControlEnvironmentState::DeletePending
                        | MissionControlEnvironmentState::DeleteUncertain
                )
            })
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
    if controller_available {
        for environment in environments {
            if !matches!(
                environment.state,
                MissionControlEnvironmentState::StopPending
                    | MissionControlEnvironmentState::DeletePending
                    | MissionControlEnvironmentState::DeleteUncertain
            ) && let Some(correlation) = &environment.delete_correlation
            {
                blocks.push(json!({"type": "actions", "elements": [{
                    "type": "button", "action_id": MISSION_CONTROL_LIFECYCLE_ACTION_ID,
                    "text": {"type": "plain_text", "text": format!("Delete {}", prefix_chars(environment.environment_id.as_str(), 65))},
                    "style": "danger", "value": format!("delete|{correlation}"),
                    "confirm": {
                        "title": {"type": "plain_text", "text": format!("Delete from {}?", prefix_chars(project_name, 85))},
                        "text": {"type": "plain_text", "text": format!("Environment: {}\nPermanently delete its workspace files, Codex history, and every contained task. This cannot be undone.", environment.environment_id)},
                        "confirm": {"type": "plain_text", "text": "Permanently delete"},
                        "deny": {"type": "plain_text", "text": "Cancel"}, "style": "danger",
                    }
                }]}));
            }
        }
    }
}

pub(crate) fn push_agent_card(
    blocks: &mut Vec<Value>,
    agent: &MissionControlAgent,
    open: Option<&str>,
) {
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
            "text": {"type": "plain_text", "text": "Stop current turn"},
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
                "text": {"type": "plain_text", "text": "Fork task"},
                "value": format!("{MISSION_CONTROL_MORE_FORK}|{}", agent.fork_correlation)
            },
            {
                "text": {"type": "plain_text", "text": "Settings"},
                "value": format!("{MISSION_CONTROL_MORE_MODELS}|{}", agent.models_correlation)
            },
            {
                "text": {"type": "plain_text", "text": "Archive task"},
                "value": format!("{MISSION_CONTROL_MORE_ARCHIVE}|{}", agent.archive_correlation)
            }
        ]
    }));
    blocks.push(json!({"type": "actions", "elements": actions}));
}

pub(crate) fn navigation_button(label: &str, value: &str) -> Value {
    json!({
        "type": "button",
        "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
        "text": {"type": "plain_text", "text": label},
        "value": value,
    })
}

pub(crate) fn navigation_value<'a>(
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

pub(crate) fn page_label(label: &str, start: usize, visible: usize, total: usize) -> String {
    if total == 0 {
        format!("{label}: none")
    } else {
        format!("{label}: {}-{} of {total}", start + 1, start + visible)
    }
}

pub(crate) fn environment_state_label(state: &MissionControlEnvironmentState) -> &'static str {
    match state {
        MissionControlEnvironmentState::Available => "available",
        MissionControlEnvironmentState::Unavailable => "unavailable",
        MissionControlEnvironmentState::StopPending => "Stop pending",
        MissionControlEnvironmentState::DeletePending => "Delete pending",
        MissionControlEnvironmentState::DeleteUncertain => {
            "Delete uncertain — cleanup is reconciling"
        }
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

pub(crate) fn block_exceeds_bound(block: &Value) -> bool {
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

pub(crate) fn prefix_chars(value: &str, maximum: usize) -> String {
    value.chars().take(maximum).collect()
}

pub(crate) fn bounded_text(value: &str, maximum: usize) -> String {
    let mut characters = value.chars();
    let mut bounded = characters.by_ref().take(maximum).collect::<String>();
    if characters.next().is_some() && maximum > 0 {
        bounded.pop();
        bounded.push('…');
    }
    bounded
}

pub(crate) fn render_agent_task_report(agent: &MissionControlAgent) -> String {
    let mut lines = Vec::with_capacity(9);
    if let Some(title) = agent.title.as_deref() {
        lines.push(format!(
            "*{}*",
            bounded_text(&escape_slack_text(title), MAX_TASK_REPORT_TITLE_CHARACTERS,)
        ));
    }
    lines.push(format!(
        "Environment: `{}` · {} · {}",
        agent.environment_id,
        task_state_label(agent),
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
        runtime.push(format!("updated {}", updated_at.instant()));
    }
    if !runtime.is_empty() {
        lines.push(runtime.join(" · "));
    }
    let report = lines.join("\n");
    debug_assert!(report.chars().count() <= MAX_TASK_REPORT_CHARACTERS);
    report
}

pub(crate) const fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

pub(crate) const fn notification_policy_label(policy: ProjectNotificationPolicy) -> &'static str {
    match policy {
        ProjectNotificationPolicy::Off => "Off",
        ProjectNotificationPolicy::NeedsAttention => "Needs attention",
        ProjectNotificationPolicy::NeedsAttentionAndCompletion => "Attention and completion",
    }
}

pub(crate) fn render_provider_view(
    presentation: crate::provider_requests::ProviderViewPresentation<'_>,
) -> Result<Value, RadioError> {
    use crate::provider_requests::ProviderViewPresentation;
    match presentation {
        ProviderViewPresentation::MissionControl { snapshot, view } => {
            render_mission_control(snapshot, view)
        }
        ProviderViewPresentation::Settings {
            correlation,
            page,
            view,
        } => crate::slack_transport::render_settings_view_native(
            &crate::slack_transport::SlackSettingsMetadata {
                route_correlation: correlation.clone(),
                page,
            },
            view,
        ),
        ProviderViewPresentation::NewTask { correlation, view } => {
            crate::slack_transport::render_slack_new_task_view_native(correlation, view)
        }
        ProviderViewPresentation::CreationProgress { text } => {
            crate::slack_transport::render_slack_creation_progress_native(text)
        }
    }
}
