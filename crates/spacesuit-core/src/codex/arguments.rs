use std::{collections::BTreeSet, ffi::OsString};

use serde::Serialize;

use super::{CodexError, CodexErrorCode};

const PROTECTED_OPTIONS: &[&str] = &[
    "--remote",
    "--remote-auth-token-env",
    "--cd",
    "-C",
    "--approve-for-me",
    "--ask-for-approval",
    "-a",
    "--sandbox",
    "-s",
    "--dangerously-bypass-approvals-and-sandbox",
    "--add-dir",
];

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArgumentPassthrough {
    arguments: Vec<String>,
    protected_fields: Vec<String>,
    verdict: ArgumentVerdict,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum ArgumentVerdict {
    PassThrough,
}

impl ArgumentPassthrough {
    #[must_use]
    pub fn arguments(&self) -> &[String] {
        &self.arguments
    }
}

pub fn protect_remote_arguments(arguments: &[OsString]) -> Result<ArgumentPassthrough, CodexError> {
    let mut values = Vec::with_capacity(arguments.len());
    let mut literal_tail = false;
    for argument in arguments {
        let Some(argument) = argument.to_str() else {
            return Err(CodexError::new(
                CodexErrorCode::UnsupportedArgument,
                false,
                "Codex arguments must be valid Unicode for the official Remote client",
            ));
        };
        if !literal_tail && protected(argument) {
            return Err(CodexError::new(
                CodexErrorCode::UnsupportedArgument,
                false,
                "a user Codex argument conflicts with Spacesuit-owned Remote fields",
            ));
        }
        values.push(argument.to_owned());
        literal_tail |= argument == "--";
    }
    Ok(ArgumentPassthrough {
        arguments: values,
        protected_fields: PROTECTED_OPTIONS
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        verdict: ArgumentVerdict::PassThrough,
    })
}

fn protected(argument: &str) -> bool {
    PROTECTED_OPTIONS.iter().any(|option| {
        argument == *option
            || (matches!(*option, "-C" | "-a" | "-s") && argument.starts_with(*option))
            || argument
                .strip_prefix(option)
                .is_some_and(|suffix| suffix.starts_with('='))
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::protect_remote_arguments;

    #[test]
    fn ordinary_arguments_preserve_order_duplicates_and_empty_values() {
        let input = ["--model", "gpt-5", "", "--model", "value && literal"].map(OsString::from);
        let output = protect_remote_arguments(&input).unwrap();
        assert_eq!(
            output.arguments(),
            ["--model", "gpt-5", "", "--model", "value && literal"]
        );
    }

    #[test]
    fn protected_remote_fields_are_rejected_in_both_forms() {
        for argument in [
            "--remote",
            "--remote=ws://127.0.0.1:1",
            "--remote-auth-token-env=OTHER",
            "--cd",
            "-C",
            "-C=/host",
            "-C/host",
            "--ask-for-approval=on-request",
            "-anever",
            "--sandbox",
            "-sdanger-full-access",
            "--dangerously-bypass-approvals-and-sandbox",
            "--add-dir",
            "--add-dir=C:\\host",
        ] {
            assert!(protect_remote_arguments(&[OsString::from(argument)]).is_err());
        }
    }

    #[test]
    fn option_like_prompt_text_after_separator_is_literal() {
        let input = ["--", "--remote", "-C/host"].map(OsString::from);
        assert_eq!(
            protect_remote_arguments(&input).unwrap().arguments(),
            ["--", "--remote", "-C/host"]
        );
    }
}
