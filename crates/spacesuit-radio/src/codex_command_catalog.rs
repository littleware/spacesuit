//! Reviewed Slack disposition of the built-in commands in the pinned Codex
//! client source. This is intentionally data, not a second command runtime.

pub const PINNED_CODEX_COMMAND_SOURCE_REVISION: &str = "758ef40f50c1a458425c7cfbf1eb12cbc07af0b0";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SlackCommandOperation {
    ModelCatalog,
    NewThread,
    ArchiveThread,
    DeleteThread,
    ResumeThread,
    ForkThread,
    Status,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CommandDisposition {
    Slack(SlackCommandOperation),
    UpstreamClientOnly,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CommandVisibility {
    All,
    NonAndroid,
    Desktop,
    Windows,
    DebugBuild,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CommandFeatureGate {
    CollaborationModes,
    Connectors,
    ElevateSandbox,
    Goal,
    Personality,
    Plugins,
    TokenActivity,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CommandAliasRule {
    RepeatedGoalO,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CodexCommandDisposition {
    pub canonical: &'static str,
    pub aliases: &'static [&'static str],
    pub alias_rule: Option<CommandAliasRule>,
    pub supports_inline_arguments: bool,
    pub available_during_task: bool,
    pub available_in_side_conversation: bool,
    pub visibility: CommandVisibility,
    pub feature_gate: Option<CommandFeatureGate>,
    pub disposition: CommandDisposition,
}

macro_rules! command {
    ($name:literal, $inline:literal, $during:literal, $side:literal, $disposition:expr) => {
        CodexCommandDisposition {
            canonical: $name,
            aliases: &[],
            alias_rule: None,
            supports_inline_arguments: $inline,
            available_during_task: $during,
            available_in_side_conversation: $side,
            visibility: CommandVisibility::All,
            feature_gate: None,
            disposition: $disposition,
        }
    };
}

const CLIENT_ONLY: CommandDisposition = CommandDisposition::UpstreamClientOnly;

// Order, names, aliases, inline-argument support, and availability mirror
// codex-rs/tui/src/slash_command.rs and bottom_pane/slash_commands.rs at the
// pinned revision above. Every entry has one reviewed Slack disposition.
pub(crate) static CODEX_COMMAND_DISPOSITIONS: &[CodexCommandDisposition] = &[
    command!(
        "model",
        false,
        true,
        false,
        CommandDisposition::Slack(SlackCommandOperation::ModelCatalog)
    ),
    command!("ide", true, true, true, CLIENT_ONLY),
    command!("permissions", false, true, false, CLIENT_ONLY),
    command!("keymap", true, false, false, CLIENT_ONLY),
    command!("vim", false, false, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "setup-default-sandbox",
        feature_gate: Some(CommandFeatureGate::ElevateSandbox),
        ..command!("setup-default-sandbox", false, false, false, CLIENT_ONLY)
    },
    CodexCommandDisposition {
        canonical: "sandbox-add-read-dir",
        visibility: CommandVisibility::Windows,
        ..command!("sandbox-add-read-dir", true, false, false, CLIENT_ONLY)
    },
    command!("experimental", false, false, false, CLIENT_ONLY),
    command!("approve", false, true, false, CLIENT_ONLY),
    command!("memories", false, false, false, CLIENT_ONLY),
    command!("skills", false, true, false, CLIENT_ONLY),
    command!("import", false, false, false, CLIENT_ONLY),
    command!("hooks", false, true, false, CLIENT_ONLY),
    command!("review", true, false, false, CLIENT_ONLY),
    command!("rename", true, true, false, CLIENT_ONLY),
    command!(
        "new",
        true,
        false,
        false,
        CommandDisposition::Slack(SlackCommandOperation::NewThread)
    ),
    command!(
        "archive",
        false,
        false,
        false,
        CommandDisposition::Slack(SlackCommandOperation::ArchiveThread)
    ),
    command!(
        "delete",
        false,
        false,
        false,
        CommandDisposition::Slack(SlackCommandOperation::DeleteThread)
    ),
    command!(
        "resume",
        true,
        true,
        false,
        CommandDisposition::Slack(SlackCommandOperation::ResumeThread)
    ),
    command!(
        "fork",
        true,
        false,
        false,
        CommandDisposition::Slack(SlackCommandOperation::ForkThread)
    ),
    CodexCommandDisposition {
        canonical: "app",
        visibility: CommandVisibility::Desktop,
        ..command!("app", false, true, false, CLIENT_ONLY)
    },
    command!("init", false, false, false, CLIENT_ONLY),
    command!("compact", false, false, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "plan",
        feature_gate: Some(CommandFeatureGate::CollaborationModes),
        ..command!("plan", true, false, false, CLIENT_ONLY)
    },
    CodexCommandDisposition {
        canonical: "goal",
        alias_rule: Some(CommandAliasRule::RepeatedGoalO),
        feature_gate: Some(CommandFeatureGate::Goal),
        ..command!("goal", true, true, false, CLIENT_ONLY)
    },
    command!("agents", false, true, true, CLIENT_ONLY),
    command!("side", true, true, false, CLIENT_ONLY),
    command!("btw", true, true, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "copy",
        visibility: CommandVisibility::NonAndroid,
        ..command!("copy", false, true, true, CLIENT_ONLY)
    },
    command!("export", true, false, true, CLIENT_ONLY),
    command!("raw", true, true, true, CLIENT_ONLY),
    command!("diff", false, true, true, CLIENT_ONLY),
    command!("mention", false, true, true, CLIENT_ONLY),
    command!(
        "status",
        false,
        true,
        true,
        CommandDisposition::Slack(SlackCommandOperation::Status)
    ),
    command!("cd", true, false, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "pwd",
        aliases: &["cwd"],
        ..command!("pwd", true, true, true, CLIENT_ONLY)
    },
    CodexCommandDisposition {
        canonical: "usage",
        feature_gate: Some(CommandFeatureGate::TokenActivity),
        ..command!("usage", true, true, true, CLIENT_ONLY)
    },
    command!("debug-config", false, true, false, CLIENT_ONLY),
    command!("title", false, true, false, CLIENT_ONLY),
    command!("statusline", false, true, false, CLIENT_ONLY),
    command!("theme", false, false, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "pets",
        aliases: &["pet"],
        ..command!("pets", true, false, false, CLIENT_ONLY)
    },
    command!("mcp", true, true, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "apps",
        feature_gate: Some(CommandFeatureGate::Connectors),
        ..command!("apps", false, true, false, CLIENT_ONLY)
    },
    CodexCommandDisposition {
        canonical: "plugins",
        feature_gate: Some(CommandFeatureGate::Plugins),
        ..command!("plugins", false, true, false, CLIENT_ONLY)
    },
    command!("logout", false, false, false, CLIENT_ONLY),
    command!("quit", false, true, false, CLIENT_ONLY),
    command!("exit", false, true, false, CLIENT_ONLY),
    command!("feedback", false, true, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "rollout",
        visibility: CommandVisibility::DebugBuild,
        ..command!("rollout", false, true, false, CLIENT_ONLY)
    },
    command!("ps", false, true, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "stop",
        aliases: &["clean"],
        ..command!("stop", false, true, false, CLIENT_ONLY)
    },
    command!("clear", true, false, false, CLIENT_ONLY),
    CodexCommandDisposition {
        canonical: "personality",
        feature_gate: Some(CommandFeatureGate::Personality),
        ..command!("personality", false, true, false, CLIENT_ONLY)
    },
    CodexCommandDisposition {
        canonical: "test-approval",
        visibility: CommandVisibility::DebugBuild,
        ..command!("test-approval", false, true, false, CLIENT_ONLY)
    },
    command!("subagents", false, true, false, CLIENT_ONLY),
    command!("debug-m-drop", false, false, false, CLIENT_ONLY),
    command!("debug-m-update", false, false, false, CLIENT_ONLY),
];

pub(crate) fn find_codex_command(name: &str) -> Option<&'static CodexCommandDisposition> {
    CODEX_COMMAND_DISPOSITIONS
        .iter()
        .find(|entry| entry.canonical == name || entry.aliases.contains(&name))
        .or_else(|| stretched_goal_alias(name))
}

fn stretched_goal_alias(name: &str) -> Option<&'static CodexCommandDisposition> {
    let middle = name.strip_prefix('g')?.strip_suffix("al")?;
    (!middle.is_empty() && middle.bytes().all(|byte| byte == b'o'))
        .then(|| {
            CODEX_COMMAND_DISPOSITIONS
                .iter()
                .find(|entry| entry.alias_rule == Some(CommandAliasRule::RepeatedGoalO))
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        CODEX_COMMAND_DISPOSITIONS, CommandDisposition, PINNED_CODEX_COMMAND_SOURCE_REVISION,
        SlackCommandOperation, find_codex_command,
    };

    #[test]
    fn pinned_catalog_is_complete_unique_and_reviewed() {
        assert_eq!(PINNED_CODEX_COMMAND_SOURCE_REVISION.len(), 40);
        assert_eq!(CODEX_COMMAND_DISPOSITIONS.len(), 58);
        let names = CODEX_COMMAND_DISPOSITIONS
            .iter()
            .map(|entry| entry.canonical)
            .collect::<BTreeSet<_>>();
        assert_eq!(names.len(), CODEX_COMMAND_DISPOSITIONS.len());
        assert!(CODEX_COMMAND_DISPOSITIONS.iter().all(|entry| {
            matches!(
                entry.disposition,
                CommandDisposition::Slack(_) | CommandDisposition::UpstreamClientOnly
            )
        }));
    }

    #[test]
    fn aliases_and_slack_operations_resolve_to_the_reviewed_entry() {
        assert_eq!(find_codex_command("cwd").unwrap().canonical, "pwd");
        assert_eq!(find_codex_command("pet").unwrap().canonical, "pets");
        assert_eq!(find_codex_command("clean").unwrap().canonical, "stop");
        assert_eq!(find_codex_command("goooooal").unwrap().canonical, "goal");
        assert_eq!(
            find_codex_command("status").unwrap().disposition,
            CommandDisposition::Slack(SlackCommandOperation::Status)
        );
        assert!(find_codex_command("not-a-command").is_none());
    }
}
