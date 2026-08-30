use std::collections::BTreeSet;

use crate::{
    ActionSource, BoundedText, HubLifecycleAction, InboundAction, InboundAttachment, RadioError,
    RadioErrorCode, RadioId,
};

pub const APP_TOKEN_SCOPES: [&str; 1] = ["connections:write"];
pub const BOT_TOKEN_SCOPES: [&str; 5] = [
    "app_mentions:read",
    "chat:write",
    "files:read",
    "files:write",
    "groups:history",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlackEventKind {
    Message,
    AppMention,
}

pub fn validate_slack_scopes<'a>(
    app_scopes: impl IntoIterator<Item = &'a str>,
    bot_scopes: impl IntoIterator<Item = &'a str>,
    user_scopes: impl IntoIterator<Item = &'a str>,
) -> Result<(), RadioError> {
    let app: BTreeSet<_> = app_scopes.into_iter().collect();
    let bot: BTreeSet<_> = bot_scopes.into_iter().collect();
    let user: BTreeSet<_> = user_scopes.into_iter().collect();
    if app != APP_TOKEN_SCOPES.into_iter().collect()
        || bot != BOT_TOKEN_SCOPES.into_iter().collect()
        || !user.is_empty()
    {
        return Err(RadioError::new(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack grants do not equal the frozen Radio scope sets",
        ));
    }
    Ok(())
}

/// Normalize one already-authenticated original Slack message.
///
/// This parser is intentionally ignorant of display names, markup structure,
/// threads, and controller state. The adapter validates those before calling
/// it; the Radio core validates the immutable identity tuple again afterward.
pub fn parse_slack_message(
    event_kind: SlackEventKind,
    text: &str,
    bound_bot_user_id: &RadioId,
    attachments: Vec<InboundAttachment>,
) -> Result<(ActionSource, InboundAction), RadioError> {
    if let Some(command) = leading_control(text, bound_bot_user_id)? {
        if !attachments.is_empty() {
            return Err(RadioError::new(
                RadioErrorCode::Malformed,
                false,
                "Slack controls cannot carry attachments",
            ));
        }
        return parse_control(command).map(|action| (ActionSource::LeadingAppMention, action));
    }

    if event_kind == SlackEventKind::AppMention {
        return Err(malformed_control());
    }

    let text = if text.is_empty() {
        None
    } else {
        Some(BoundedText::new(text.to_owned())?)
    };
    InboundAction::message(text, attachments).map(|action| (ActionSource::OrdinaryMessage, action))
}

/// Recognize only the three Hub-owned environment lifecycle controls. Other
/// leading-mention controls are deliberately left for the existing Codex
/// thread parser. Provider identity and project authority are validated by the
/// adapter and Hub before this parser is called.
pub fn parse_slack_hub_lifecycle(
    text: &str,
    bound_bot_user_id: &RadioId,
    has_attachments: bool,
) -> Result<Option<(HubLifecycleAction, Option<RadioId>)>, RadioError> {
    let Some(command) = leading_control(text, bound_bot_user_id)? else {
        return Ok(None);
    };
    let mut fields = command.split_ascii_whitespace();
    let action = match fields.next() {
        Some("launch") => HubLifecycleAction::Launch,
        Some("stop") => HubLifecycleAction::Stop,
        Some("restart") => HubLifecycleAction::Restart,
        _ => return Ok(None),
    };
    if has_attachments {
        return Err(RadioError::new(
            RadioErrorCode::Malformed,
            false,
            "Slack lifecycle controls cannot carry attachments",
        ));
    }
    let environment_id = fields
        .next()
        .map(|value| RadioId::new(value.to_owned()))
        .transpose()
        .map_err(|_| malformed_control())?;
    if fields.next().is_some() {
        return Err(malformed_control());
    }
    Ok(Some((action, environment_id)))
}

/// Select an ordinary attachment-bearing message without fabricating a
/// staged descriptor. An exact leading control mention remains closed because
/// controls never accept files.
pub fn parse_slack_attachment_text(
    event_kind: SlackEventKind,
    text: &str,
    bound_bot_user_id: &RadioId,
) -> Result<(ActionSource, Option<BoundedText>), RadioError> {
    if leading_control(text, bound_bot_user_id)?.is_some()
        || event_kind == SlackEventKind::AppMention
    {
        return Err(RadioError::new(
            RadioErrorCode::Malformed,
            false,
            "Slack controls cannot carry attachments",
        ));
    }
    let text = if text.is_empty() {
        None
    } else {
        Some(BoundedText::new(text.to_owned())?)
    };
    Ok((ActionSource::OrdinaryMessage, text))
}

fn leading_control<'a>(
    text: &'a str,
    bound_bot_user_id: &RadioId,
) -> Result<Option<&'a str>, RadioError> {
    let text = text.trim_start_matches(|character: char| character.is_ascii_whitespace());
    let mention = format!("<@{}>", bound_bot_user_id.as_str());
    let Some(command) = text.strip_prefix(&mention) else {
        return Ok(None);
    };
    if !command
        .chars()
        .next()
        .is_some_and(|character| character.is_ascii_whitespace())
    {
        return Err(malformed_control());
    }
    Ok(Some(command.trim_matches(|character: char| {
        character.is_ascii_whitespace()
    })))
}

fn parse_control(command: &str) -> Result<InboundAction, RadioError> {
    if let Some(text) = required_text_argument(command, "new") {
        return text.map(|text| InboundAction::NewThread { text });
    }
    if command == "fork" {
        return Ok(InboundAction::ForkThread);
    }
    if command == "status" {
        return Ok(InboundAction::Status);
    }
    if command == "interrupt" {
        return Ok(InboundAction::interrupt());
    }
    if command == "archive" {
        return Ok(InboundAction::ArchiveThread);
    }
    if command == "delete" {
        return Ok(InboundAction::DeleteThread);
    }
    if command == "models" {
        return Ok(InboundAction::ListModels);
    }
    if let Some(text) = command.strip_prefix("steer") {
        if !text
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_whitespace())
        {
            return Err(malformed_control());
        }
        let text = text.trim_matches(|character: char| character.is_ascii_whitespace());
        return BoundedText::new(text.to_owned())
            .map(InboundAction::steer)
            .map_err(|_| malformed_control());
    }
    if let Some(job_id) = single_id_argument(command, "cancel") {
        return job_id
            .map(InboundAction::cancel)
            .map_err(|_| malformed_control());
    }
    if let Some(model_id) = single_id_argument(command, "model") {
        return model_id
            .map(|model_id| InboundAction::SetModel { model_id })
            .map_err(|_| malformed_control());
    }
    if let Some(effort) = single_id_argument(command, "effort") {
        return effort
            .map(|effort| InboundAction::SetEffort { effort })
            .map_err(|_| malformed_control());
    }
    Err(malformed_control())
}

fn required_text_argument(command: &str, verb: &str) -> Option<Result<BoundedText, RadioError>> {
    let argument = command.strip_prefix(verb)?;
    Some((|| {
        if !argument
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_whitespace())
        {
            return Err(malformed_control());
        }
        let argument = argument.trim_matches(|character: char| character.is_ascii_whitespace());
        BoundedText::new(argument.to_owned()).map_err(|_| malformed_control())
    })())
}

fn single_id_argument(command: &str, verb: &str) -> Option<Result<RadioId, RadioError>> {
    let argument = command.strip_prefix(verb)?;
    Some((|| {
        if !argument
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_whitespace())
        {
            return Err(malformed_control());
        }
        let argument = argument.trim_matches(|character: char| character.is_ascii_whitespace());
        if argument
            .chars()
            .any(|character| character.is_ascii_whitespace())
        {
            return Err(malformed_control());
        }
        RadioId::new(argument.to_owned()).map_err(|_| malformed_control())
    })())
}

fn malformed_control() -> RadioError {
    RadioError::new(
        RadioErrorCode::Malformed,
        false,
        "Slack control does not match the closed Radio grammar",
    )
}

/// Render model/provider text as inert Slack text.
#[must_use]
pub fn escape_slack_text(input: &str) -> String {
    let escaped = input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    escaped
        .replace("@channel", "@\u{200b}channel")
        .replace("@here", "@\u{200b}here")
        .replace("@everyone", "@\u{200b}everyone")
}

#[cfg(test)]
mod tests {
    use super::{
        APP_TOKEN_SCOPES, BOT_TOKEN_SCOPES, SlackEventKind, escape_slack_text,
        parse_slack_attachment_text, parse_slack_hub_lifecycle, parse_slack_message,
        validate_slack_scopes,
    };
    use crate::{ActionSource, HubLifecycleAction, InboundAction, RadioErrorCode, RadioId};

    fn bot() -> RadioId {
        RadioId::new("B012345").unwrap()
    }

    #[test]
    fn exact_scope_equality_rejects_both_missing_and_extra_grants() {
        assert!(
            validate_slack_scopes(APP_TOKEN_SCOPES, BOT_TOKEN_SCOPES, std::iter::empty()).is_ok()
        );
        assert_eq!(
            validate_slack_scopes(
                ["connections:write", "admin"],
                BOT_TOKEN_SCOPES,
                std::iter::empty()
            )
            .unwrap_err()
            .code,
            RadioErrorCode::ProviderUnauthorized
        );
        assert!(
            validate_slack_scopes(
                APP_TOKEN_SCOPES,
                BOT_TOKEN_SCOPES[..4].iter().copied(),
                std::iter::empty()
            )
            .is_err()
        );
        assert!(validate_slack_scopes(APP_TOKEN_SCOPES, BOT_TOKEN_SCOPES, ["users:read"]).is_err());
    }

    #[test]
    fn only_an_exact_leading_bound_app_mention_selects_a_control() {
        let (source, action) = parse_slack_message(
            SlackEventKind::Message,
            "  <@B012345> steer use the safer path  ",
            &bot(),
            vec![],
        )
        .unwrap();
        assert_eq!(source, ActionSource::LeadingAppMention);
        assert!(matches!(action, InboundAction::Steer { .. }));

        let (source, action) = parse_slack_message(
            SlackEventKind::Message,
            "quoted text then <@B012345> interrupt",
            &bot(),
            vec![],
        )
        .unwrap();
        assert_eq!(source, ActionSource::OrdinaryMessage);
        assert!(matches!(action, InboundAction::Message { .. }));
    }

    #[test]
    fn hub_lifecycle_grammar_is_exact_and_attachment_free() {
        assert_eq!(
            parse_slack_hub_lifecycle(" <@B012345> restart ", &bot(), false,).unwrap(),
            Some((HubLifecycleAction::Restart, None))
        );
        assert_eq!(
            parse_slack_hub_lifecycle("<@B012345> restart environment-review", &bot(), false,)
                .unwrap(),
            Some((
                HubLifecycleAction::Restart,
                Some(RadioId::new("environment-review").unwrap()),
            ))
        );
        assert!(parse_slack_hub_lifecycle("<@B012345> restart one two", &bot(), false,).is_err());
        assert!(parse_slack_hub_lifecycle("<@B012345> stop", &bot(), true,).is_err());
    }

    #[test]
    fn malformed_mentions_and_control_arguments_fail_closed() {
        for text in [
            "<@B012345>",
            "<@B012345> status now",
            "<@B012345> new",
            "<@B012345> steer",
            "<@B012345> cancel",
            "<@B012345> cancel job-1 job-2",
            "<@B012345> fork now",
            "<@B012345> archive now",
            "<@B012345> delete now",
            "<@B012345> models now",
            "<@B012345> model",
            "<@B012345> model gpt-5 extra",
            "<@B012345> effort",
            "<@B012345> effort high extra",
            "<@B012345> unknown",
        ] {
            assert!(
                parse_slack_message(SlackEventKind::AppMention, text, &bot(), vec![]).is_err(),
                "unexpectedly accepted {text}"
            );
        }
        assert!(
            parse_slack_message(
                SlackEventKind::AppMention,
                "<@OTHER> status",
                &bot(),
                vec![]
            )
            .is_err()
        );
    }

    #[test]
    fn explicit_new_preserves_its_prompt_as_a_closed_control() {
        let (source, action) = parse_slack_message(
            SlackEventKind::AppMention,
            "<@B012345> new investigate the failing build",
            &bot(),
            vec![],
        )
        .unwrap();
        assert_eq!(source, ActionSource::LeadingAppMention);
        assert!(matches!(
            action,
            InboundAction::NewThread { text }
                if text.as_str() == "investigate the failing build"
        ));
    }

    #[test]
    fn current_thread_and_selection_controls_use_the_closed_grammar() {
        for (command, expected) in [
            ("fork", InboundAction::ForkThread),
            ("archive", InboundAction::ArchiveThread),
            ("delete", InboundAction::DeleteThread),
            ("models", InboundAction::ListModels),
            (
                "model gpt-5.6-codex",
                InboundAction::SetModel {
                    model_id: RadioId::new("gpt-5.6-codex").unwrap(),
                },
            ),
            (
                "effort xhigh",
                InboundAction::SetEffort {
                    effort: RadioId::new("xhigh").unwrap(),
                },
            ),
        ] {
            let (source, action) = parse_slack_message(
                SlackEventKind::AppMention,
                &format!("<@B012345> {command}"),
                &bot(),
                vec![],
            )
            .unwrap();
            assert_eq!(source, ActionSource::LeadingAppMention);
            assert_eq!(action, expected);
        }
    }

    #[test]
    fn attachment_text_is_only_an_ordinary_message() {
        assert!(
            parse_slack_attachment_text(SlackEventKind::Message, "", &bot())
                .unwrap()
                .1
                .is_none()
        );
        assert!(
            parse_slack_attachment_text(SlackEventKind::AppMention, "<@B012345> status", &bot())
                .is_err()
        );
    }

    #[test]
    fn presentation_text_is_inert() {
        assert_eq!(
            escape_slack_text("<@U1> <!channel> @here & raw"),
            "&lt;@U1&gt; &lt;!channel&gt; @\u{200b}here &amp; raw"
        );
    }
}
