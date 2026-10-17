use std::str::FromStr;

use serde::Serialize;

use crate::process::{NativeProcessTermination, SupervisedProcessOutcome, SupervisedTermination};

use super::{EnforcementState, HostControlError, Id};

pub const MACHINE_SCHEMA: &str = "spacesuit.machine/v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationStatus {
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ProcessDisposition {
    Exit {
        exit_code: u32,
    },
    Signal {
        signal: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        platform_status: Option<u32>,
    },
    Cancelled,
    TimedOut,
    LaunchFailed,
}

impl From<NativeProcessTermination> for ProcessDisposition {
    fn from(value: NativeProcessTermination) -> Self {
        match value {
            NativeProcessTermination::Exit { exit_code } => Self::Exit { exit_code },
            NativeProcessTermination::Signal {
                signal,
                platform_status,
            } => Self::Signal {
                signal,
                platform_status,
            },
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ProcessOperationResult {
    kind: ProcessResultKind,
    process: ProcessDisposition,
    records: [(); 0],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
enum ProcessResultKind {
    #[serde(rename = "process")]
    Process,
}

impl ProcessOperationResult {
    #[must_use]
    pub const fn new(process: ProcessDisposition) -> Self {
        Self {
            kind: ProcessResultKind::Process,
            process,
            records: [],
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationOutcome {
    operation_id: Id,
    operation_kind: OperationKind,
    status: OperationStatus,
    started_at: String,
    completed_at: String,
    receipts: [(); 0],
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<HostControlError>,
    result: ProcessOperationResult,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
enum OperationKind {
    #[serde(rename = "exec")]
    Exec,
}

impl OperationOutcome {
    pub fn from_process(
        operation_id: Id,
        started_at: impl Into<String>,
        completed_at: impl Into<String>,
        outcome: SupervisedProcessOutcome,
    ) -> Result<Self, HostControlError> {
        let started_at = started_at.into();
        let completed_at = completed_at.into();
        let started = jiff::Timestamp::from_str(&started_at)
            .map_err(|_| HostControlError::invalid("operation start time is not RFC 3339"))?;
        let completed = jiff::Timestamp::from_str(&completed_at)
            .map_err(|_| HostControlError::invalid("operation completion time is not RFC 3339"))?;
        if completed < started {
            return Err(HostControlError::invalid(
                "operation completion precedes its start",
            ));
        }

        let (status, error, process) = match outcome.termination {
            SupervisedTermination::Natural => {
                let succeeded = matches!(
                    outcome.process,
                    NativeProcessTermination::Exit { exit_code: 0 }
                );
                (
                    if succeeded {
                        OperationStatus::Succeeded
                    } else {
                        OperationStatus::Failed
                    },
                    (!succeeded).then(HostControlError::process_exit),
                    outcome.process.into(),
                )
            }
            SupervisedTermination::Cancelled => (
                OperationStatus::Cancelled,
                Some(HostControlError::process_cancelled()),
                ProcessDisposition::Cancelled,
            ),
            SupervisedTermination::TimedOut => (
                OperationStatus::Failed,
                Some(HostControlError::process_timed_out()),
                ProcessDisposition::TimedOut,
            ),
            SupervisedTermination::Backpressure(_) => (
                OperationStatus::Failed,
                Some(HostControlError::process_backpressure()),
                outcome.process.into(),
            ),
        };

        Ok(Self {
            operation_id,
            operation_kind: OperationKind::Exec,
            status,
            started_at,
            completed_at,
            receipts: [],
            error,
            result: ProcessOperationResult::new(process),
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineEnvelope {
    schema: &'static str,
    operation_id: Id,
    payload: MachinePayload,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum MachinePayload {
    OperationOutcome { outcome: OperationOutcome },
    EnforcementState { enforcement: Box<EnforcementState> },
}

impl MachineEnvelope {
    #[must_use]
    pub fn enforcement_state(operation_id: Id, enforcement: EnforcementState) -> Self {
        Self {
            schema: MACHINE_SCHEMA,
            operation_id,
            payload: MachinePayload::EnforcementState {
                enforcement: Box::new(enforcement),
            },
        }
    }

    #[must_use]
    pub fn operation_outcome(outcome: OperationOutcome) -> Self {
        Self {
            schema: MACHINE_SCHEMA,
            operation_id: outcome.operation_id.clone(),
            payload: MachinePayload::OperationOutcome { outcome },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{MachineEnvelope, OperationOutcome};
    use crate::{
        host_control::Id,
        process::{NativeProcessTermination, SupervisedProcessOutcome, SupervisedTermination},
    };

    fn outcome(
        termination: SupervisedTermination,
        process: NativeProcessTermination,
    ) -> SupervisedProcessOutcome {
        SupervisedProcessOutcome {
            termination,
            process,
            stdout: Vec::new(),
            stderr: Vec::new(),
            buffer_high_water_bytes: 0,
            retained_bytes: 0,
        }
    }

    #[test]
    fn successful_exec_is_one_closed_machine_envelope() {
        let outcome = OperationOutcome::from_process(
            Id::new("operation-1").unwrap(),
            "2026-08-22T12:00:00Z",
            "2026-08-22T12:00:01Z",
            outcome(
                SupervisedTermination::Natural,
                NativeProcessTermination::Exit { exit_code: 0 },
            ),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(MachineEnvelope::operation_outcome(outcome)).unwrap(),
            json!({
                "schema": "spacesuit.machine/v1",
                "operationId": "operation-1",
                "payload": {
                    "kind": "operation-outcome",
                    "outcome": {
                        "operationId": "operation-1",
                        "operationKind": "exec",
                        "status": "succeeded",
                        "startedAt": "2026-08-22T12:00:00Z",
                        "completedAt": "2026-08-22T12:00:01Z",
                        "receipts": [],
                        "result": {
                            "kind": "process",
                            "process": {"kind": "exit", "exitCode": 0},
                            "records": []
                        }
                    }
                }
            })
        );
    }

    #[test]
    fn timeout_is_not_reported_as_a_child_exit() {
        let outcome = OperationOutcome::from_process(
            Id::new("operation-2").unwrap(),
            "2026-08-22T12:00:00Z",
            "2026-08-22T12:00:02Z",
            outcome(
                SupervisedTermination::TimedOut,
                NativeProcessTermination::Signal {
                    signal: "signal-9".to_owned(),
                    platform_status: None,
                },
            ),
        )
        .unwrap();
        let value = serde_json::to_value(MachineEnvelope::operation_outcome(outcome)).unwrap();
        assert_eq!(value["payload"]["outcome"]["status"], "failed");
        assert_eq!(
            value["payload"]["outcome"]["error"]["code"],
            "OPS_BACKEND_FAILURE"
        );
        assert_eq!(
            value["payload"]["outcome"]["result"]["process"]["kind"],
            "timed-out"
        );
    }

    #[test]
    fn timestamps_must_be_ordered() {
        assert!(
            OperationOutcome::from_process(
                Id::new("operation-3").unwrap(),
                "2026-08-22T12:00:02Z",
                "2026-08-22T12:00:01Z",
                outcome(
                    SupervisedTermination::Natural,
                    NativeProcessTermination::Exit { exit_code: 0 },
                ),
            )
            .is_err()
        );
    }
}
