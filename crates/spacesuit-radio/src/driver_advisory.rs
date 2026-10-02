//! Optional generic driver observations/input. Room policy lives in the worker.
//! Implements TC-CON-RADIO-004 / TC-SEC-RADIO-005.

use super::*;
use crate::{AdvisoryInput, AdvisoryInputOutcome, DriverAuxiliaryVersion, NativeCommandCompletion};

const MAX_COMPLETED_COMMANDS: usize = 32;
const MAX_COMMAND_BYTES: usize = 24 * 1024;
const MAX_OUTPUT_BYTES: usize = 32 * 1024;
const MAX_ADVISORY_BYTES: usize = 8 * 1024;

impl NativeCodexDriver {
    /// Refresh native skill discovery without changing thread settings or
    /// creating a turn. Installation and selected instruction ownership stay
    /// with the existing runtime lifecycle owner.
    pub fn refresh_skills(&mut self) -> Result<(), RadioError> {
        let result = self.request_with_timeout(
            "skills/list",
            json!({"cwds":["/workspace"], "forceReload":true}),
            Duration::from_secs(2),
        )?;
        if !result
            .get("data")
            .and_then(Value::as_array)
            .is_some_and(|rows| {
                rows.len() == 1
                    && rows[0].get("cwd").and_then(Value::as_str) == Some("/workspace")
                    && rows[0]
                        .get("errors")
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty)
                    && rows[0].get("skills").and_then(Value::as_array).is_some()
            })
        {
            return Err(driver_error(
                RadioErrorCode::DriverSession,
                false,
                "skill refresh response is invalid",
            ));
        }
        Ok(())
    }

    pub fn observe_executable(&mut self, executable: Option<String>) -> Result<(), RadioError> {
        if executable.as_ref().is_some_and(|path| {
            !path.starts_with('/')
                || path.len() > 512
                || path.contains("..")
                || path
                    .bytes()
                    .any(|b| !b.is_ascii_alphanumeric() && !b"/-_.".contains(&b))
        }) {
            return Err(driver_error(
                RadioErrorCode::DriverAuthority,
                false,
                "observed executable is invalid",
            ));
        }
        if self.completed_command_executable != executable {
            self.completed_commands.clear();
        }
        self.completed_command_executable = executable;
        Ok(())
    }

    pub fn take_completed_command(&mut self) -> Option<NativeCommandCompletion> {
        self.completed_commands.pop_front()
    }

    pub(super) fn observe_completed_command(&mut self, params: &Value) -> Result<(), RadioError> {
        let Some(executable) = self.completed_command_executable.as_deref() else {
            return Ok(());
        };
        let Some(item) = params.get("item") else {
            return Ok(());
        };
        if item.get("type").and_then(Value::as_str) != Some("commandExecution")
            || item.get("status").and_then(Value::as_str) != Some("completed")
            || item.get("exitCode").and_then(Value::as_i64) != Some(0)
            || item.get("source").and_then(Value::as_str) != Some("unifiedExecStartup")
        {
            return Ok(());
        }
        let (Some(command), Some(output)) = (
            item.get("command").and_then(Value::as_str),
            item.get("aggregatedOutput").and_then(Value::as_str),
        ) else {
            return Ok(());
        };
        if command.len() > MAX_COMMAND_BYTES
            || output.len() > MAX_OUTPUT_BYTES
            || !command.starts_with(&format!("/bin/bash -lc '{executable} request "))
            || !command.ends_with('\'')
        {
            return Ok(());
        }
        // Unsupported or stale executions cannot disrupt ordinary Radio.
        if self.require_active_identity(params).is_err() {
            return Ok(());
        }
        let Some(item_ref) = item
            .get("id")
            .and_then(Value::as_str)
            .and_then(|v| RadioId::new(v.to_owned()).ok())
        else {
            return Ok(());
        };
        let observation = NativeCommandCompletion {
            contract_version: DriverAuxiliaryVersion::V1,
            route: self.route.clone(),
            thread_ref: self.active_thread_ref()?,
            target: self.active_target()?,
            item_ref,
            command: command.to_owned(),
            output: output.to_owned(),
        };
        if self
            .completed_commands
            .iter()
            .any(|current| current == &observation)
        {
            return Ok(());
        }
        if self.completed_commands.len() < MAX_COMPLETED_COMMANDS {
            self.completed_commands.push_back(observation);
        }
        // A full queue admits nothing; the helper's bounded receipt remains absent.
        Ok(())
    }

    /// A possible write is always Unknown on failure. No retry can be inferred
    /// from the generic app-server error's retryable flag.
    pub fn advisory_input(&mut self, input: &AdvisoryInput) -> AdvisoryInputOutcome {
        let binding = DriverBinding::Existing(input.binding.clone());
        let Some(thread_ref) = binding.thread_ref().cloned() else {
            return AdvisoryInputOutcome::DefinitelyUnsubmitted;
        };
        if self.validate_binding(&binding).is_err()
            || input.text.as_str().len() > MAX_ADVISORY_BYTES
            || self
                .attached_thread
                .as_ref()
                .is_none_or(|(id, generation)| {
                    id != &thread_ref || *generation != binding.thread_generation()
                })
        {
            return AdvisoryInputOutcome::DefinitelyUnsubmitted;
        }
        let result = self.request_with_timeout(
            "turn/start",
            json!({
                "threadId": thread_ref.as_str(),
                "clientUserMessageId": input.attempt_id.as_str(),
                "input": [{"type": "text", "text": input.text.as_str(), "text_elements": []}]
            }),
            Duration::from_secs(2),
        );
        let Ok(response) = result else {
            return AdvisoryInputOutcome::Unknown;
        };
        let Ok(turn_ref) = opaque_at(
            &response,
            "/turn/id",
            "advisory input omitted turn identity",
        ) else {
            return AdvisoryInputOutcome::Unknown;
        };
        if let Some(active) = &self.active {
            return if active.thread_ref == thread_ref && active.target.turn_ref == turn_ref {
                AdvisoryInputOutcome::Accepted {
                    turn: active.target.clone(),
                }
            } else {
                AdvisoryInputOutcome::Unknown
            };
        }
        let Some(generation) = self
            .thread_generations
            .get(&thread_ref)
            .copied()
            .unwrap_or(binding.thread_generation())
            .max(binding.thread_generation())
            .checked_add(1)
        else {
            return AdvisoryInputOutcome::Unknown;
        };
        let Ok(target) = TurnTarget::new(turn_ref, generation) else {
            return AdvisoryInputOutcome::Unknown;
        };
        let Ok(command_id) = observed_event_stream_id(&self.route, &thread_ref, &target) else {
            return AdvisoryInputOutcome::Unknown;
        };
        self.thread_generations
            .insert(thread_ref.clone(), generation);
        self.attached_thread = Some((thread_ref.clone(), generation));
        // Treat an idle-started turn as observed work. It owns no Radio job and
        // cannot replace an existing job or clear an approval/selection record.
        self.active = Some(ActiveDriverTurn {
            command_id,
            radio_owned: false,
            thread_ref,
            thread_generation: generation,
            target: target.clone(),
            next_event_sequence: 0,
        });
        if let Ok(event) = self.event_for_active(DriverEvent::ActiveTurnObserved {
            turn: target.clone(),
        }) {
            self.buffered_events.push_back(event);
        }
        AdvisoryInputOutcome::Accepted { turn: target }
    }

    pub fn stage_private_receipt(
        &mut self,
        owned_id: &str,
        source_path: &Path,
        expected_digest: &Digest,
        expected_byte_length: u64,
    ) -> Result<String, RadioError> {
        if expected_byte_length > 16 * 1024 {
            return Err(driver_error(
                RadioErrorCode::DriverAuthority,
                false,
                "receipt exceeds bound",
            ));
        }
        self.wire
            .stage_attachment(source_path, owned_id, expected_digest, expected_byte_length)
    }

    pub fn remove_private_receipt(&mut self, owned_id: &str) -> Result<(), RadioError> {
        self.wire.remove_attachment(owned_id)
    }
}
