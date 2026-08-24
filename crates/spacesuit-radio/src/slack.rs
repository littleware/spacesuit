use std::collections::BTreeSet;

use crate::{
    ActionSource, BoundedText, InboundAction, InboundAttachment, RadioError, RadioErrorCode,
    RadioId,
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
    let without_leading_space =
        text.trim_start_matches(|character: char| character.is_ascii_whitespace());
    let mention = format!("<@{}>", bound_bot_user_id.as_str());

    if let Some(after_mention) = without_leading_space.strip_prefix(&mention) {
        if !after_mention
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_whitespace())
        {
            return Err(malformed_control());
        }
        if !attachments.is_empty() {
            return Err(RadioError::new(
                RadioErrorCode::Malformed,
                false,
                "Slack controls cannot carry attachments",
            ));
        }
        let command = after_mention.trim_matches(|character: char| character.is_ascii_whitespace());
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

/// Select an ordinary attachment-bearing message without fabricating a
/// staged descriptor. An exact leading control mention remains closed because
/// controls never accept files.
pub fn parse_slack_attachment_text(
    event_kind: SlackEventKind,
    text: &str,
    bound_bot_user_id: &RadioId,
) -> Result<(ActionSource, Option<BoundedText>), RadioError> {
    let without_leading_space =
        text.trim_start_matches(|character: char| character.is_ascii_whitespace());
    let mention = format!("<@{}>", bound_bot_user_id.as_str());
    if without_leading_space.starts_with(&mention) || event_kind == SlackEventKind::AppMention {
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

fn parse_control(command: &str) -> Result<InboundAction, RadioError> {
    if command == "status" {
        return Ok(InboundAction::Status);
    }
    if command == "interrupt" {
        return Ok(InboundAction::interrupt());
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
    if let Some(job_id) = command.strip_prefix("cancel") {
        if !job_id
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_whitespace())
        {
            return Err(malformed_control());
        }
        let job_id = job_id.trim_matches(|character: char| character.is_ascii_whitespace());
        if job_id
            .chars()
            .any(|character| character.is_ascii_whitespace())
        {
            return Err(malformed_control());
        }
        return RadioId::new(job_id.to_owned())
            .map(InboundAction::cancel)
            .map_err(|_| malformed_control());
    }
    Err(malformed_control())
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
        parse_slack_attachment_text, parse_slack_message, validate_slack_scopes,
    };
    use crate::{ActionSource, InboundAction, RadioErrorCode, RadioId};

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
    fn malformed_mentions_and_control_arguments_fail_closed() {
        for text in [
            "<@B012345>",
            "<@B012345> status now",
            "<@B012345> steer",
            "<@B012345> cancel",
            "<@B012345> cancel job-1 job-2",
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
