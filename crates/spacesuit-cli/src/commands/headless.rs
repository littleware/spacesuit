use std::{ffi::OsString, io::Read as _, path::PathBuf};

use clap::{ArgGroup, Args};
use spacesuit_core::{
    codex::{
        HeadlessInput, HeadlessInvocation, HeadlessOutputLimits, HeadlessOutputMode,
        MAX_HEADLESS_PROMPT_BYTES, PreparedHeadlessInvocation,
    },
    host_control::HostControlError,
};

const DEFAULT_TIMEOUT_SECONDS: u64 = 30 * 60;
const DEFAULT_BUFFER_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_RETAINED_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_RETENTION_SECONDS: u64 = 60 * 60;
const DEFAULT_STALL_SECONDS: u64 = 30;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, clap::ValueEnum)]
enum OutputFormat {
    #[default]
    Json,
    Jsonl,
}

impl From<OutputFormat> for HeadlessOutputMode {
    fn from(value: OutputFormat) -> Self {
        match value {
            OutputFormat::Json => Self::Json,
            OutputFormat::Jsonl => Self::Jsonl,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
#[command(group(
    ArgGroup::new("prompt-source")
        .required(true)
        .multiple(false)
        .args(["prompt", "prompt_file", "stdin"])
))]
pub struct CodexCommand {
    /// Supply the official headless prompt as one positional Codex argument.
    #[arg(long)]
    prompt: Option<String>,

    /// Read the prompt from this host file and send it through `codex exec -`.
    #[arg(long, value_name = "FILE")]
    prompt_file: Option<PathBuf>,

    /// Read the prompt from Spacesuit stdin and send it through `codex exec -`.
    #[arg(long)]
    stdin: bool,

    /// Select one JSON array or an ordered JSONL stream.
    #[arg(long, value_enum, default_value_t = OutputFormat::Jsonl)]
    format: OutputFormat,

    #[arg(long, default_value_t = DEFAULT_TIMEOUT_SECONDS)]
    timeout_seconds: u64,

    #[arg(long, default_value_t = DEFAULT_BUFFER_BYTES)]
    maximum_buffered_bytes: u64,

    #[arg(long, default_value_t = DEFAULT_RETAINED_BYTES)]
    maximum_retained_bytes: u64,

    #[arg(long, default_value_t = DEFAULT_RETENTION_SECONDS)]
    retention_seconds: u64,

    #[arg(long, default_value_t = DEFAULT_STALL_SECONDS)]
    consumer_stall_timeout_seconds: u64,

    /// Unrelated official `codex exec` options, preserved as literal argv.
    #[arg(last = true, allow_hyphen_values = true)]
    codex_options: Vec<OsString>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodexRequest {
    pub invocation: PreparedHeadlessInvocation,
    pub format: HeadlessOutputMode,
    pub timeout_seconds: u64,
    pub limits: HeadlessOutputLimits,
}

impl CodexCommand {
    pub fn normalize(
        self,
        stdin: Option<Vec<u8>>,
    ) -> Result<CodexRequest, crate::commands::CommandError> {
        let input = match (self.prompt, self.prompt_file, self.stdin) {
            (Some(prompt), None, false) => HeadlessInput::argument(prompt)?,
            (None, Some(path), false) => HeadlessInput::prompt_file(path)?,
            (None, None, true) => HeadlessInput::stdin(stdin.ok_or_else(|| {
                HostControlError::invalid("headless stdin was selected but no bytes were supplied")
            })?)?,
            _ => {
                return Err(
                    HostControlError::invalid("exactly one prompt source is required").into(),
                );
            }
        };
        let limits = HeadlessOutputLimits::new(
            self.maximum_buffered_bytes,
            self.maximum_retained_bytes,
            self.retention_seconds,
            self.consumer_stall_timeout_seconds,
        )?;
        limits.supervision(self.timeout_seconds)?;
        Ok(CodexRequest {
            invocation: HeadlessInvocation::new(input, self.codex_options).prepare()?,
            format: self.format.into(),
            timeout_seconds: self.timeout_seconds,
            limits,
        })
    }

    pub fn run(self) -> Result<(), crate::commands::CommandError> {
        let stdin = if self.stdin {
            let limit = u64::try_from(MAX_HEADLESS_PROMPT_BYTES)
                .expect("headless prompt limit fits u64")
                + 1;
            let mut bytes = Vec::new();
            std::io::stdin()
                .take(limit)
                .read_to_end(&mut bytes)
                .map_err(|_| HostControlError::invalid("headless stdin could not be read"))?;
            Some(bytes)
        } else {
            None
        };
        let _request = self.normalize(stdin)?;
        Err(HostControlError::provider_unavailable().into())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct ExecCommand {
    /// Select one terminal JSON value or one terminal JSONL record.
    #[arg(long, value_enum, default_value_t = OutputFormat::Json)]
    format: OutputFormat,

    #[arg(long, default_value_t = DEFAULT_TIMEOUT_SECONDS)]
    timeout_seconds: u64,

    #[arg(long, default_value_t = DEFAULT_BUFFER_BYTES)]
    maximum_buffered_bytes: u64,

    #[arg(long, default_value_t = DEFAULT_RETAINED_BYTES)]
    maximum_retained_bytes: u64,

    /// Executable and literal arguments. No shell is implied.
    #[arg(last = true, allow_hyphen_values = true, required = true)]
    argv: Vec<OsString>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecRequest {
    pub argv: Vec<String>,
    pub format: HeadlessOutputMode,
    pub timeout_seconds: u64,
    pub maximum_buffered_bytes: u64,
    pub maximum_retained_bytes: u64,
}

impl ExecCommand {
    pub fn normalize(self) -> Result<ExecRequest, HostControlError> {
        if self.timeout_seconds == 0
            || self.maximum_buffered_bytes == 0
            || self.maximum_retained_bytes == 0
        {
            return Err(HostControlError::invalid(
                "exec supervision limits must be positive",
            ));
        }
        let argv = self
            .argv
            .into_iter()
            .map(|value| {
                value.into_string().map_err(|_| {
                    HostControlError::invalid("environment argv must be valid Unicode")
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if argv.is_empty()
            || argv.len() > 256
            || argv
                .iter()
                .any(|argument| argument.len() > 32 * 1024 || argument.contains('\0'))
        {
            return Err(HostControlError::invalid(
                "environment argv is outside its bounded contract",
            ));
        }
        Ok(ExecRequest {
            argv,
            format: self.format.into(),
            timeout_seconds: self.timeout_seconds,
            maximum_buffered_bytes: self.maximum_buffered_bytes,
            maximum_retained_bytes: self.maximum_retained_bytes,
        })
    }

    pub fn run(self) -> Result<(), HostControlError> {
        let _request = self.normalize()?;
        Err(HostControlError::provider_unavailable())
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::{CodexCommand, ExecCommand};
    use crate::commands::{Cli, Command};

    fn codex(arguments: &[&str]) -> CodexCommand {
        match Cli::try_parse_from(arguments).unwrap().command.unwrap() {
            Command::Codex(command) => command,
            _ => panic!("expected codex command"),
        }
    }

    fn exec(arguments: &[&str]) -> ExecCommand {
        match Cli::try_parse_from(arguments).unwrap().command.unwrap() {
            Command::Exec(command) => command,
            _ => panic!("expected exec command"),
        }
    }

    #[test]
    fn exactly_one_headless_input_source_is_required() {
        assert!(Cli::try_parse_from(["spacesuit", "codex"]).is_err());
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "codex",
                "--prompt",
                "one",
                "--prompt-file",
                "two"
            ])
            .is_err()
        );
    }

    #[test]
    fn official_options_after_separator_remain_literal_and_ordered() {
        let request = codex(&[
            "spacesuit",
            "codex",
            "--prompt",
            "DONE",
            "--",
            "--model",
            "gpt-5",
            "value && literal",
        ])
        .normalize(None)
        .unwrap();
        assert!(
            request
                .invocation
                .arguments()
                .windows(2)
                .any(|pair| pair == ["--model", "gpt-5"])
        );
        assert!(
            request
                .invocation
                .arguments()
                .contains(&"value && literal".to_owned())
        );
    }

    #[test]
    fn stdin_is_explicit_and_never_read_during_parsing() {
        let request = codex(&["spacesuit", "codex", "--stdin"])
            .normalize(Some(b"from stdin".to_vec()))
            .unwrap();
        assert_eq!(request.invocation.stdin(), Some(&b"from stdin"[..]));
    }

    #[test]
    fn exec_is_one_literal_nonempty_argv() {
        let request = exec(&[
            "spacesuit",
            "exec",
            "--",
            "printf",
            "%s",
            "value && literal",
        ])
        .normalize()
        .unwrap();
        assert_eq!(request.argv, ["printf", "%s", "value && literal"]);
        assert!(Cli::try_parse_from(["spacesuit", "exec"]).is_err());
    }

    #[test]
    fn zero_limits_fail_before_provider_access() {
        assert!(
            exec(&["spacesuit", "exec", "--timeout-seconds", "0", "--", "true"])
                .normalize()
                .is_err()
        );
    }
}
