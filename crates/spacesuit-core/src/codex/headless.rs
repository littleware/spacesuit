use std::{ffi::OsString, fs, io::Read as _, path::PathBuf, str::FromStr, time::Duration};

use serde::Serialize;
use serde_json::Value;

use crate::{
    host_control::Id,
    process::{
        NativeProcessTermination, OutputCapacityReason, SupervisedProcessOutcome,
        SupervisedTermination, SupervisionLimits,
    },
};

use super::{CodexError, CodexErrorCode};

pub const CODEX_EVENT_SCHEMA: &str = "spacesuit.codex-event/v1";
pub const MAX_HEADLESS_PROMPT_BYTES: usize = 16 * 1024 * 1024;
const PROTECTED_HEADLESS_OPTIONS: &[&str] = &[
    "--json",
    "--experimental-json",
    "--color",
    "--cd",
    "-C",
    "--ask-for-approval",
    "-a",
    "--sandbox",
    "-s",
    "--dangerously-bypass-approvals-and-sandbox",
    "--full-auto",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HeadlessInput {
    Argument(String),
    PromptFile(PathBuf),
    Stdin(Vec<u8>),
}

impl HeadlessInput {
    pub fn argument(value: impl Into<String>) -> Result<Self, CodexError> {
        let value = value.into();
        validate_prompt(value.as_bytes())?;
        Ok(Self::Argument(value))
    }

    pub fn prompt_file(path: impl Into<PathBuf>) -> Result<Self, CodexError> {
        let path = path.into();
        if path.as_os_str().is_empty() {
            Err(input_error())
        } else {
            Ok(Self::PromptFile(path))
        }
    }

    pub fn stdin(bytes: Vec<u8>) -> Result<Self, CodexError> {
        validate_prompt(&bytes)?;
        Ok(Self::Stdin(bytes))
    }

    const fn kind(&self) -> HeadlessInputKind {
        match self {
            Self::Argument(_) => HeadlessInputKind::Argument,
            Self::PromptFile(_) => HeadlessInputKind::File,
            Self::Stdin(_) => HeadlessInputKind::Stdin,
        }
    }

    fn materialize(self) -> Result<(HeadlessInputKind, String), CodexError> {
        let kind = self.kind();
        let text = match self {
            Self::Argument(text) => text,
            Self::PromptFile(path) => {
                let mut file = fs::File::open(path).map_err(|_| input_error())?;
                let metadata = file.metadata().map_err(|_| input_error())?;
                if !metadata.is_file()
                    || metadata.len()
                        > u64::try_from(MAX_HEADLESS_PROMPT_BYTES).expect("constant fits u64")
                {
                    return Err(input_error());
                }
                let mut bytes = Vec::with_capacity(
                    usize::try_from(metadata.len())
                        .unwrap_or(MAX_HEADLESS_PROMPT_BYTES)
                        .min(MAX_HEADLESS_PROMPT_BYTES),
                );
                file.by_ref()
                    .take(u64::try_from(MAX_HEADLESS_PROMPT_BYTES).expect("constant fits u64") + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| input_error())?;
                String::from_utf8(bytes).map_err(|_| input_error())?
            }
            Self::Stdin(bytes) => String::from_utf8(bytes).map_err(|_| input_error())?,
        };
        validate_prompt(text.as_bytes())?;
        Ok((kind, text))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HeadlessInputKind {
    Argument,
    File,
    Stdin,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HeadlessOutputMode {
    Json,
    Jsonl,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadlessOutputLimits {
    maximum_buffered_bytes: u64,
    maximum_retained_bytes: u64,
    retention_seconds: u64,
    consumer_stall_timeout_seconds: u64,
}

impl HeadlessOutputLimits {
    pub fn new(
        maximum_buffered_bytes: u64,
        maximum_retained_bytes: u64,
        retention_seconds: u64,
        consumer_stall_timeout_seconds: u64,
    ) -> Result<Self, CodexError> {
        if [
            maximum_buffered_bytes,
            maximum_retained_bytes,
            retention_seconds,
            consumer_stall_timeout_seconds,
        ]
        .contains(&0)
        {
            return Err(input_error());
        }
        Ok(Self {
            maximum_buffered_bytes,
            maximum_retained_bytes,
            retention_seconds,
            consumer_stall_timeout_seconds,
        })
    }

    pub fn supervision(&self, timeout_seconds: u64) -> Result<SupervisionLimits, CodexError> {
        if timeout_seconds == 0 {
            return Err(input_error());
        }
        SupervisionLimits::new(
            self.maximum_buffered_bytes,
            self.maximum_retained_bytes,
            Duration::from_secs(timeout_seconds),
        )
        .and_then(|limits| {
            limits.with_drain_timeout(Duration::from_secs(self.consumer_stall_timeout_seconds))
        })
        .map_err(|_| input_error())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HeadlessInvocation {
    input: HeadlessInput,
    options: Vec<OsString>,
}

impl HeadlessInvocation {
    #[must_use]
    pub const fn new(input: HeadlessInput, options: Vec<OsString>) -> Self {
        Self { input, options }
    }

    pub fn prepare(self) -> Result<PreparedHeadlessInvocation, CodexError> {
        let mut options = Vec::with_capacity(self.options.len());
        for option in self.options {
            let option = option.into_string().map_err(|_| argument_error())?;
            if option.contains('\0') || option == "--" || protected_headless_option(&option) {
                return Err(argument_error());
            }
            options.push(option);
        }
        let (input_kind, prompt) = self.input.materialize()?;
        let mut arguments = Vec::with_capacity(options.len() + 6);
        arguments.extend([
            "exec".to_owned(),
            "--json".to_owned(),
            "--color".to_owned(),
            "never".to_owned(),
            "--dangerously-bypass-approvals-and-sandbox".to_owned(),
        ]);
        arguments.extend(options);
        // Do not repeat caller content in the downstream Docker/Codex argv.
        // The public input kind records how Spacesuit received it; the pinned
        // official CLI receives every prompt through its explicit stdin path.
        arguments.push("-".to_owned());
        let stdin = Some(prompt.into_bytes());
        Ok(PreparedHeadlessInvocation {
            arguments,
            stdin,
            input_kind,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedHeadlessInvocation {
    arguments: Vec<String>,
    stdin: Option<Vec<u8>>,
    input_kind: HeadlessInputKind,
}

impl PreparedHeadlessInvocation {
    #[must_use]
    pub fn arguments(&self) -> &[String] {
        &self.arguments
    }

    #[must_use]
    pub fn stdin(&self) -> Option<&[u8]> {
        self.stdin.as_deref()
    }

    #[must_use]
    pub const fn input_kind(&self) -> HeadlessInputKind {
        self.input_kind
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HeadlessBackpressureReason {
    ConsumerStalled,
    BufferCapacityExhausted,
    RetentionCapacityExhausted,
}

impl From<OutputCapacityReason> for HeadlessBackpressureReason {
    fn from(value: OutputCapacityReason) -> Self {
        match value {
            OutputCapacityReason::ConsumerStalled => Self::ConsumerStalled,
            OutputCapacityReason::BufferCapacityExhausted => Self::BufferCapacityExhausted,
            OutputCapacityReason::RetentionCapacityExhausted => Self::RetentionCapacityExhausted,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadlessOutputAccounting {
    buffer_high_water_bytes: u64,
    retained_bytes: u64,
}

impl HeadlessOutputAccounting {
    #[must_use]
    pub const fn new(buffer_high_water_bytes: u64, retained_bytes: u64) -> Self {
        Self {
            buffer_high_water_bytes,
            retained_bytes,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ObservedProcessTermination {
    Started(NativeProcessTermination),
    NotStarted(NotStarted),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum NotStarted {
    NotStarted,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum HeadlessTermination {
    Natural {
        process: NativeProcessTermination,
    },
    Cancelled {
        requested_at: String,
        process: ObservedProcessTermination,
    },
    Backpressure {
        reason: HeadlessBackpressureReason,
        accounting: HeadlessOutputAccounting,
        process: ObservedProcessTermination,
    },
    TimedOut {
        timeout_seconds: u64,
        process: ObservedProcessTermination,
    },
    LaunchFailed {
        error_code: String,
    },
}

impl HeadlessTermination {
    pub fn from_outcome(
        outcome: &SupervisedProcessOutcome,
        requested_at: Option<String>,
        timeout_seconds: u64,
    ) -> Result<Self, CodexError> {
        let process = ObservedProcessTermination::Started(outcome.process.clone());
        match outcome.termination {
            SupervisedTermination::Natural => Ok(Self::Natural {
                process: outcome.process.clone(),
            }),
            SupervisedTermination::Cancelled => {
                let requested_at = requested_at.ok_or_else(output_error)?;
                validate_timestamp(&requested_at)?;
                Ok(Self::Cancelled {
                    requested_at,
                    process,
                })
            }
            SupervisedTermination::TimedOut => {
                if timeout_seconds == 0 {
                    return Err(output_error());
                }
                Ok(Self::TimedOut {
                    timeout_seconds,
                    process,
                })
            }
            SupervisedTermination::Backpressure(reason) => Ok(Self::Backpressure {
                reason: reason.into(),
                accounting: HeadlessOutputAccounting::new(
                    outcome.buffer_high_water_bytes,
                    outcome.retained_bytes,
                ),
                process,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HeadlessRunState {
    Queued,
    Running,
    Terminated,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadlessRun {
    run_id: Id,
    session_id: Id,
    input_kind: HeadlessInputKind,
    output_mode: HeadlessOutputMode,
    timeout_seconds: u64,
    output_limits: HeadlessOutputLimits,
    state: HeadlessRunState,
    #[serde(skip_serializing_if = "Option::is_none")]
    termination: Option<HeadlessTermination>,
}

impl HeadlessRun {
    pub fn new(
        run_id: Id,
        session_id: Id,
        input_kind: HeadlessInputKind,
        output_mode: HeadlessOutputMode,
        timeout_seconds: u64,
        output_limits: HeadlessOutputLimits,
    ) -> Result<Self, CodexError> {
        output_limits.supervision(timeout_seconds)?;
        Ok(Self {
            run_id,
            session_id,
            input_kind,
            output_mode,
            timeout_seconds,
            output_limits,
            state: HeadlessRunState::Queued,
            termination: None,
        })
    }

    pub fn running(mut self) -> Result<Self, CodexError> {
        if self.state != HeadlessRunState::Queued || self.termination.is_some() {
            return Err(output_error());
        }
        self.state = HeadlessRunState::Running;
        Ok(self)
    }

    pub fn terminated(mut self, termination: HeadlessTermination) -> Result<Self, CodexError> {
        if self.state == HeadlessRunState::Terminated || self.termination.is_some() {
            return Err(output_error());
        }
        self.state = HeadlessRunState::Terminated;
        self.termination = Some(termination);
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum CodexEventKind {
    Status,
    UpstreamEvent,
    FinalOutput,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexEventEnvelope {
    schema: &'static str,
    run_id: Id,
    sequence: u64,
    timestamp: String,
    kind: CodexEventKind,
    payload: Value,
}

/// Collect the official `codex exec --json` stream without treating its
/// payload as a Spacesuit application protocol. Only the two documented tags
/// needed to identify the final agent message are inspected.
pub struct HeadlessEventCollector {
    run_id: Id,
    next_sequence: u64,
    final_message: Option<Value>,
    events: Vec<CodexEventEnvelope>,
    finished: bool,
}

impl HeadlessEventCollector {
    #[must_use]
    pub const fn new(run_id: Id) -> Self {
        Self {
            run_id,
            next_sequence: 0,
            final_message: None,
            events: Vec::new(),
            finished: false,
        }
    }

    pub fn push_upstream_line(
        &mut self,
        timestamp: impl Into<String>,
        line: &[u8],
    ) -> Result<(), CodexError> {
        if self.finished {
            return Err(output_error());
        }
        let timestamp = timestamp.into();
        validate_timestamp(&timestamp)?;
        let payload: Value = serde_json::from_slice(line).map_err(|_| output_error())?;
        if payload.get("type").and_then(Value::as_str) == Some("item.completed")
            && payload
                .get("item")
                .and_then(|item| item.get("type"))
                .and_then(Value::as_str)
                == Some("agent_message")
            && let Some(text) = payload
                .get("item")
                .and_then(|item| item.get("text"))
                .and_then(Value::as_str)
        {
            self.final_message = Some(Value::String(text.to_owned()));
        }
        let turn_completed = payload.get("type").and_then(Value::as_str) == Some("turn.completed");
        self.push(timestamp.clone(), CodexEventKind::UpstreamEvent, payload)?;
        if turn_completed && let Some(final_message) = self.final_message.take() {
            self.push(timestamp, CodexEventKind::FinalOutput, final_message)?;
        }
        Ok(())
    }

    pub fn finish(
        &mut self,
        timestamp: impl Into<String>,
        termination: &HeadlessTermination,
    ) -> Result<(), CodexError> {
        if self.finished {
            return Err(output_error());
        }
        let timestamp = timestamp.into();
        validate_timestamp(&timestamp)?;
        let payload = serde_json::to_value(termination).map_err(|_| output_error())?;
        self.push(timestamp, CodexEventKind::Status, payload)?;
        self.finished = true;
        Ok(())
    }

    #[must_use]
    pub fn events(&self) -> &[CodexEventEnvelope] {
        &self.events
    }

    /// Completed agent messages for native human output, without transport envelopes.
    pub fn render_text(&self) -> Result<Vec<u8>, CodexError> {
        if !self.finished {
            return Err(output_error());
        }
        let mut output = Vec::new();
        for event in &self.events {
            if event.kind == CodexEventKind::FinalOutput {
                let text = event.payload.as_str().ok_or_else(output_error)?;
                output.extend_from_slice(text.as_bytes());
                if !text.ends_with('\n') {
                    output.push(b'\n');
                }
            }
        }
        Ok(output)
    }

    pub fn render(&self, mode: HeadlessOutputMode) -> Result<Vec<u8>, CodexError> {
        if !self.finished {
            return Err(output_error());
        }
        let mut output = Vec::new();
        match mode {
            HeadlessOutputMode::Json => {
                serde_json::to_writer(&mut output, &self.events).map_err(|_| output_error())?;
                output.push(b'\n');
            }
            HeadlessOutputMode::Jsonl => {
                for event in &self.events {
                    serde_json::to_writer(&mut output, event).map_err(|_| output_error())?;
                    output.push(b'\n');
                }
            }
        }
        Ok(output)
    }

    fn push(
        &mut self,
        timestamp: String,
        kind: CodexEventKind,
        payload: Value,
    ) -> Result<(), CodexError> {
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.checked_add(1).ok_or_else(output_error)?;
        self.events.push(CodexEventEnvelope {
            schema: CODEX_EVENT_SCHEMA,
            run_id: self.run_id.clone(),
            sequence,
            timestamp,
            kind,
            payload,
        });
        Ok(())
    }
}

fn validate_prompt(bytes: &[u8]) -> Result<(), CodexError> {
    if bytes.is_empty()
        || bytes.len() > MAX_HEADLESS_PROMPT_BYTES
        || bytes.contains(&0)
        || std::str::from_utf8(bytes)
            .map(|value| value.trim().is_empty())
            .unwrap_or(true)
    {
        Err(input_error())
    } else {
        Ok(())
    }
}

fn protected_headless_option(argument: &str) -> bool {
    PROTECTED_HEADLESS_OPTIONS.iter().any(|option| {
        argument == *option
            || matches!(*option, "-C" | "-a" | "-s") && argument.starts_with(option)
            || argument
                .strip_prefix(option)
                .is_some_and(|suffix| suffix.starts_with('='))
    })
}

fn validate_timestamp(value: &str) -> Result<(), CodexError> {
    jiff::Timestamp::from_str(value)
        .map(|_| ())
        .map_err(|_| output_error())
}

const fn input_error() -> CodexError {
    CodexError::new(
        CodexErrorCode::UnsupportedArgument,
        false,
        "headless input is empty, conflicting, unreadable, or outside its bounded contract",
    )
}

const fn argument_error() -> CodexError {
    CodexError::new(
        CodexErrorCode::UnsupportedArgument,
        false,
        "a user Codex option conflicts with Spacesuit-owned headless fields",
    )
}

const fn output_error() -> CodexError {
    CodexError::new(
        CodexErrorCode::Incompatible,
        false,
        "official headless output does not match the bounded event contract",
    )
}

#[cfg(test)]
mod tests {
    use std::{ffi::OsString, fs};

    use serde_json::json;

    use super::{
        HeadlessEventCollector, HeadlessInput, HeadlessInputKind, HeadlessInvocation,
        HeadlessOutputLimits, HeadlessOutputMode, HeadlessRun, HeadlessTermination,
    };
    use crate::{host_control::Id, process::NativeProcessTermination};

    #[test]
    fn argument_input_uses_the_exact_official_stdin_path_without_repeating_content() {
        let prepared = HeadlessInvocation::new(
            HeadlessInput::argument("answer exactly DONE").unwrap(),
            ["--model", "gpt-5", "value && literal"]
                .map(OsString::from)
                .to_vec(),
        )
        .prepare()
        .unwrap();
        assert_eq!(
            prepared.arguments(),
            [
                "exec",
                "--json",
                "--color",
                "never",
                "--dangerously-bypass-approvals-and-sandbox",
                "--model",
                "gpt-5",
                "value && literal",
                "-"
            ]
        );
        assert_eq!(prepared.input_kind(), HeadlessInputKind::Argument);
        assert_eq!(prepared.stdin(), Some(&b"answer exactly DONE"[..]));
    }

    #[test]
    fn prompt_file_uses_upstreams_explicit_stdin_sentinel() {
        let directory = crate::host_control::test_support::TestDirectory::new();
        let path = directory.path().join("prompt.txt");
        fs::write(&path, "from a prompt file").unwrap();
        let prepared =
            HeadlessInvocation::new(HeadlessInput::prompt_file(path).unwrap(), Vec::new())
                .prepare()
                .unwrap();
        assert_eq!(prepared.arguments().last().map(String::as_str), Some("-"));
        assert_eq!(prepared.stdin(), Some(&b"from a prompt file"[..]));
        assert_eq!(prepared.input_kind(), HeadlessInputKind::File);
    }

    #[test]
    fn protected_options_cannot_replace_owned_headless_fields() {
        for option in [
            "--json",
            "--color=always",
            "-C/host",
            "--sandbox=read-only",
            "--dangerously-bypass-approvals-and-sandbox",
            "--",
        ] {
            let result = HeadlessInvocation::new(
                HeadlessInput::argument("prompt").unwrap(),
                vec![OsString::from(option)],
            )
            .prepare();
            assert!(result.is_err(), "{option}");
        }
    }

    #[test]
    fn all_declared_output_limits_must_be_positive() {
        assert!(HeadlessOutputLimits::new(1, 1, 1, 1).is_ok());
        assert!(HeadlessOutputLimits::new(0, 1, 1, 1).is_err());
        assert!(HeadlessOutputLimits::new(1, 0, 1, 1).is_err());
        assert!(HeadlessOutputLimits::new(1, 1, 0, 1).is_err());
        assert!(HeadlessOutputLimits::new(1, 1, 1, 0).is_err());
    }

    #[test]
    fn run_and_termination_match_the_frozen_contract() {
        let run = HeadlessRun::new(
            Id::new("run-1").unwrap(),
            Id::new("session-1").unwrap(),
            HeadlessInputKind::Stdin,
            HeadlessOutputMode::Jsonl,
            30,
            HeadlessOutputLimits::new(1024, 2048, 60, 5).unwrap(),
        )
        .unwrap()
        .running()
        .unwrap()
        .terminated(HeadlessTermination::Natural {
            process: NativeProcessTermination::Exit { exit_code: 0 },
        })
        .unwrap();
        assert_eq!(
            serde_json::to_value(run).unwrap(),
            json!({
                "runId": "run-1",
                "sessionId": "session-1",
                "inputKind": "stdin",
                "outputMode": "jsonl",
                "timeoutSeconds": 30,
                "outputLimits": {
                    "maximumBufferedBytes": 1024,
                    "maximumRetainedBytes": 2048,
                    "retentionSeconds": 60,
                    "consumerStallTimeoutSeconds": 5
                },
                "state": "terminated",
                "termination": {
                    "kind": "natural",
                    "process": {"kind": "exit", "exitCode": 0}
                }
            })
        );
    }

    #[test]
    fn a_terminated_run_cannot_reenter_an_active_state() {
        let run = HeadlessRun::new(
            Id::new("run-1").unwrap(),
            Id::new("session-1").unwrap(),
            HeadlessInputKind::Argument,
            HeadlessOutputMode::Json,
            30,
            HeadlessOutputLimits::new(1024, 1024, 60, 5).unwrap(),
        )
        .unwrap()
        .terminated(HeadlessTermination::Natural {
            process: NativeProcessTermination::Exit { exit_code: 0 },
        })
        .unwrap();
        assert!(run.running().is_err());
    }

    #[test]
    fn upstream_events_remain_opaque_and_final_output_is_identifiable() {
        let mut collector = HeadlessEventCollector::new(Id::new("run-1").unwrap());
        assert!(collector.render_text().is_err());
        collector
            .push_upstream_line(
                "2026-08-22T12:00:00Z",
                br#"{"type":"item.completed","item":{"id":"item-1","type":"agent_message","text":"DONE","unknown":{"path":"C:\\host"}}}"#,
            )
            .unwrap();
        collector
            .push_upstream_line(
                "2026-08-22T12:00:01Z",
                br#"{"type":"turn.completed","usage":{"input_tokens":1}}"#,
            )
            .unwrap();
        collector
            .finish(
                "2026-08-22T12:00:02Z",
                &HeadlessTermination::Natural {
                    process: NativeProcessTermination::Exit { exit_code: 0 },
                },
            )
            .unwrap();
        let value = serde_json::to_value(collector.events()).unwrap();
        assert_eq!(value.as_array().unwrap().len(), 4);
        for (sequence, event) in value.as_array().unwrap().iter().enumerate() {
            assert_eq!(event["schema"], json!("spacesuit.codex-event/v1"));
            assert_eq!(event["sequence"], json!(sequence));
        }
        assert_eq!(value[0]["payload"]["item"]["unknown"]["path"], "C:\\host");
        assert_eq!(value[2]["kind"], "final-output");
        assert_eq!(value[2]["payload"], "DONE");
        assert_eq!(value[3]["kind"], "status");
        assert_eq!(collector.render_text().unwrap(), b"DONE\n");

        assert!(
            collector
                .finish(
                    "2026-08-22T12:00:03Z",
                    &HeadlessTermination::Natural {
                        process: NativeProcessTermination::Exit { exit_code: 0 },
                    },
                )
                .is_err()
        );
        assert!(
            collector
                .push_upstream_line("2026-08-22T12:00:03Z", br#"{"type":"turn.completed"}"#)
                .is_err()
        );

        let json = collector.render(HeadlessOutputMode::Json).unwrap();
        assert!(serde_json::from_slice::<serde_json::Value>(&json).is_ok());
        let jsonl = collector.render(HeadlessOutputMode::Jsonl).unwrap();
        assert!(
            jsonl
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .all(|line| serde_json::from_slice::<serde_json::Value>(line).is_ok())
        );
    }

    #[test]
    fn malformed_upstream_output_is_rejected_without_echoing_it() {
        let mut collector = HeadlessEventCollector::new(Id::new("run-1").unwrap());
        let error = collector
            .push_upstream_line("2026-08-22T12:00:00Z", b"not-json")
            .unwrap_err();
        assert_eq!(error.code.as_str(), "CDX_INCOMPATIBLE");
        assert!(!error.to_string().contains("not-json"));
    }
}
