//! Reviewed Slack disposition of the built-in commands in the pinned Codex
//! client source. This is intentionally data, not a second command runtime.

pub const PINNED_CODEX_COMMAND_SOURCE_REVISION: &str = "78c290807ce710180111df227df3b7a4fe845452";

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
    command!("recap", false, false, false, CLIENT_ONLY),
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
    use std::{
        collections::{BTreeMap, BTreeSet},
        io::Read,
    };

    use super::{
        CODEX_COMMAND_DISPOSITIONS, CommandAliasRule, CommandDisposition, CommandFeatureGate,
        CommandVisibility, PINNED_CODEX_COMMAND_SOURCE_REVISION, SlackCommandOperation,
        find_codex_command,
    };

    const RAW_CODEX_ROOT: &str = "https://raw.githubusercontent.com/openai/codex";
    const MAX_PINNED_SOURCE_BYTES: u64 = 1_000_000;

    #[derive(Debug, Eq, PartialEq)]
    struct SourceCommand {
        variant: String,
        canonical: String,
        aliases: Vec<String>,
    }

    #[test]
    fn pinned_catalog_is_complete_unique_and_reviewed() {
        assert_eq!(PINNED_CODEX_COMMAND_SOURCE_REVISION.len(), 40);
        assert_eq!(CODEX_COMMAND_DISPOSITIONS.len(), 59);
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

    #[test]
    #[ignore = "requires network access to the exact pinned Codex source revision"]
    fn pinned_upstream_command_source_matches_reviewed_table() {
        let slash_commands = fetch_pinned_source("codex-rs/tui/src/slash_command.rs");
        let bottom_pane = fetch_pinned_source("codex-rs/tui/src/bottom_pane/slash_commands.rs");
        let inline = variant_set(function_body(
            &slash_commands,
            "pub fn supports_inline_args(self)",
        ));
        let side = variant_set(function_body(
            &slash_commands,
            "pub fn available_in_side_conversation(self)",
        ));
        let task = match_values(
            function_body(&slash_commands, "pub fn available_during_task(self)"),
            |value| match value {
                "true" => true,
                "false" => false,
                _ => panic!("unreviewed task-availability expression: {value}"),
            },
        );
        let visibility = match_values(
            function_body(&slash_commands, "fn is_visible(self)"),
            |value| match value {
                "cfg!(target_os = \"windows\")" => CommandVisibility::Windows,
                "!cfg!(target_os = \"android\")" => CommandVisibility::NonAndroid,
                "cfg!(any(target_os = \"macos\", target_os = \"windows\"))" => {
                    CommandVisibility::Desktop
                }
                "cfg!(debug_assertions)" => CommandVisibility::DebugBuild,
                _ => panic!("unreviewed platform-visibility expression: {value}"),
            },
        );
        let feature_gates = feature_gate_filters(function_body(
            &bottom_pane,
            "pub(crate) fn builtins_for_input",
        ));
        let alias_body = function_body(&bottom_pane, "pub(crate) fn find_builtin_command")
            .split_once("let repeated_os")
            .map(|(_, body)| body)
            .expect("dynamic alias extraction is missing");
        assert!(alias_body.contains("strip_prefix('g')?.strip_suffix(\"al\")?"));
        assert!(alias_body.contains("bytes().all(|byte| byte == b'o')"));
        let dynamic_aliases = variant_set(alias_body);
        assert_eq!(
            dynamic_aliases.len(),
            1,
            "dynamic alias target is ambiguous"
        );
        let dynamic_alias = dynamic_aliases.iter().next().unwrap();

        let source = enum_commands(&slash_commands);
        let variants = source
            .iter()
            .map(|command| command.variant.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(task.keys().cloned().collect::<BTreeSet<_>>(), variants);
        assert!(inline.is_subset(&variants));
        assert!(side.is_subset(&variants));
        assert!(visibility.keys().all(|variant| variants.contains(variant)));
        assert!(
            feature_gates
                .keys()
                .all(|variant| variants.contains(variant))
        );
        assert_eq!(source.len(), CODEX_COMMAND_DISPOSITIONS.len());
        for (source, reviewed) in source.iter().zip(CODEX_COMMAND_DISPOSITIONS) {
            let aliases = source
                .aliases
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            assert_eq!(
                source.canonical, reviewed.canonical,
                "{} canonical name/order",
                source.variant
            );
            assert_eq!(aliases, reviewed.aliases, "{} aliases", source.variant);
            assert_eq!(
                (source.variant == *dynamic_alias).then_some(CommandAliasRule::RepeatedGoalO),
                reviewed.alias_rule,
                "{} dynamic alias",
                source.variant
            );
            assert_eq!(
                inline.contains(&source.variant),
                reviewed.supports_inline_arguments,
                "{} inline arguments",
                source.variant
            );
            assert_eq!(
                task[&source.variant], reviewed.available_during_task,
                "{} task availability",
                source.variant
            );
            assert_eq!(
                side.contains(&source.variant),
                reviewed.available_in_side_conversation,
                "{} side availability",
                source.variant
            );
            assert_eq!(
                visibility
                    .get(&source.variant)
                    .copied()
                    .unwrap_or(CommandVisibility::All),
                reviewed.visibility,
                "{} platform visibility",
                source.variant
            );
            assert_eq!(
                feature_gates.get(&source.variant).copied(),
                reviewed.feature_gate,
                "{} feature gate",
                source.variant
            );
        }
    }

    fn fetch_pinned_source(path: &str) -> String {
        let url = format!("{RAW_CODEX_ROOT}/{PINNED_CODEX_COMMAND_SOURCE_REVISION}/{path}");
        let mut response = ureq::get(&url)
            .call()
            .unwrap_or_else(|error| panic!("failed to fetch pinned Codex source {path}: {error}"));
        let mut source = String::new();
        response
            .body_mut()
            .as_reader()
            .take(MAX_PINNED_SOURCE_BYTES + 1)
            .read_to_string(&mut source)
            .unwrap_or_else(|error| panic!("failed to read pinned Codex source {path}: {error}"));
        assert!(
            source.len() as u64 <= MAX_PINNED_SOURCE_BYTES,
            "pinned Codex source {path} exceeded its test bound"
        );
        source
    }

    fn enum_commands(source: &str) -> Vec<SourceCommand> {
        let body = function_body(source, "pub enum SlashCommand");
        let mut attributes = Vec::new();
        let mut commands = Vec::new();
        for line in body.lines() {
            let line = line.trim();
            if line.starts_with("#[strum(") {
                attributes.push(line);
                continue;
            }
            let Some(variant) = line.strip_suffix(',') else {
                continue;
            };
            if variant.is_empty()
                || !variant
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                continue;
            }
            let to_string = attributes
                .iter()
                .flat_map(|attribute| attribute_values(attribute, "to_string"))
                .collect::<Vec<_>>();
            let serializations = attributes
                .iter()
                .flat_map(|attribute| attribute_values(attribute, "serialize"))
                .collect::<Vec<_>>();
            assert!(
                to_string.len() <= 1,
                "multiple canonical names for {variant}"
            );
            let canonical = to_string
                .first()
                .cloned()
                .or_else(|| serializations.first().cloned())
                .unwrap_or_else(|| kebab_case(variant));
            let aliases = if to_string.is_empty() {
                serializations.into_iter().skip(1).collect()
            } else {
                serializations
            };
            commands.push(SourceCommand {
                variant: variant.to_owned(),
                canonical,
                aliases,
            });
            attributes.clear();
        }
        assert!(attributes.is_empty(), "unattached SlashCommand attribute");
        assert!(!commands.is_empty(), "SlashCommand enum was not extracted");
        commands
    }

    fn attribute_values(attribute: &str, key: &str) -> Vec<String> {
        let marker = format!("{key} = \"");
        let mut rest = attribute;
        let mut values = Vec::new();
        while let Some(start) = rest.find(&marker) {
            rest = &rest[start + marker.len()..];
            let end = rest
                .find('"')
                .unwrap_or_else(|| panic!("unterminated {key} attribute"));
            values.push(rest[..end].to_owned());
            rest = &rest[end + 1..];
        }
        values
    }

    fn match_values<T: Copy + std::fmt::Debug + Eq>(
        body: &str,
        parse: impl Fn(&str) -> T,
    ) -> BTreeMap<String, T> {
        let body = function_body(body, "match self");
        let mut result = BTreeMap::new();
        let mut pending = Vec::new();
        for line in body.lines() {
            pending.extend(variants(line));
            let Some((_, expression)) = line.split_once("=>") else {
                continue;
            };
            if pending.is_empty() && expression.trim().trim_end_matches(',') == "true" {
                continue;
            }
            assert!(!pending.is_empty(), "match arm has no SlashCommand variant");
            let value = parse(expression.trim().trim_end_matches(','));
            for variant in pending.drain(..) {
                assert_eq!(result.insert(variant, value), None);
            }
        }
        assert!(pending.is_empty(), "unterminated SlashCommand match arm");
        result
    }

    fn feature_gate_filters(body: &str) -> BTreeMap<String, CommandFeatureGate> {
        let mut result = BTreeMap::new();
        for line in body.lines().filter(|line| line.contains(".filter(")) {
            let variants = variants(line);
            if variants.is_empty() {
                continue;
            }
            assert_eq!(variants.len(), 1, "feature filter target is ambiguous");
            let variant = variants.into_iter().next().unwrap();
            let flag = line
                .split_once("flags.")
                .map(|(_, rest)| {
                    rest.chars()
                        .take_while(|character| {
                            character.is_ascii_alphanumeric() || *character == '_'
                        })
                        .collect::<String>()
                })
                .unwrap_or_else(|| panic!("feature filter for {variant} has no flag"));
            let gate = match flag.as_str() {
                "allow_elevate_sandbox" => CommandFeatureGate::ElevateSandbox,
                "collaboration_modes_enabled" => CommandFeatureGate::CollaborationModes,
                "connectors_enabled" => CommandFeatureGate::Connectors,
                "plugins_command_enabled" => CommandFeatureGate::Plugins,
                "token_activity_command_enabled" => CommandFeatureGate::TokenActivity,
                "goal_command_enabled" => CommandFeatureGate::Goal,
                "personality_command_enabled" => CommandFeatureGate::Personality,
                _ => panic!("unreviewed SlashCommand feature flag: {flag}"),
            };
            assert_eq!(result.insert(variant, gate), None);
        }
        result
    }

    fn variant_set(source: &str) -> BTreeSet<String> {
        variants(source).into_iter().collect()
    }

    fn variants(source: &str) -> Vec<String> {
        let marker = "SlashCommand::";
        let mut rest = source;
        let mut result = Vec::new();
        while let Some(start) = rest.find(marker) {
            rest = &rest[start + marker.len()..];
            let length = rest
                .chars()
                .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
                .map(char::len_utf8)
                .sum::<usize>();
            assert!(length > 0, "empty SlashCommand variant reference");
            result.push(rest[..length].to_owned());
            rest = &rest[length..];
        }
        result
    }

    fn function_body<'a>(source: &'a str, signature: &str) -> &'a str {
        let signature_start = source
            .find(signature)
            .unwrap_or_else(|| panic!("missing pinned source construct: {signature}"));
        let body_start = source[signature_start..]
            .find('{')
            .map(|offset| signature_start + offset)
            .unwrap_or_else(|| panic!("missing body for pinned source construct: {signature}"));
        let mut depth = 0_u64;
        for (offset, character) in source[body_start..].char_indices() {
            match character {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &source[body_start + 1..body_start + offset];
                    }
                }
                _ => {}
            }
        }
        panic!("unterminated body for pinned source construct: {signature}")
    }

    fn kebab_case(variant: &str) -> String {
        let mut command = String::new();
        for (index, character) in variant.chars().enumerate() {
            if character.is_ascii_uppercase() {
                if index > 0 {
                    command.push('-');
                }
                command.push(character.to_ascii_lowercase());
            } else {
                command.push(character);
            }
        }
        command
    }
}
