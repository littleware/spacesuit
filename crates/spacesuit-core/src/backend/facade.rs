use crate::configuration::Digest;
use crate::host_control::{
    ErrorCategory, HostControlError, HostControlErrorCode, Journal, JournalEvent, JournalRecord,
    ProviderDisposition, TerminalDisposition,
};

use super::{Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus};

/// Journal access used by shared lifecycle execution. Native calls write directly;
/// the Controller executor asks its state owner to commit each append instead.
/// An append must return only after durable acceptance, before the next effect.
pub trait OperationJournal {
    fn records(&self) -> &[JournalRecord];
    fn append(&mut self, timestamp: &str, event: JournalEvent) -> Result<(), HostControlError>;
}

impl OperationJournal for Journal {
    fn records(&self) -> &[JournalRecord] {
        self.records()
    }

    fn append(&mut self, timestamp: &str, event: JournalEvent) -> Result<(), HostControlError> {
        self.append(timestamp, event).map(|_| ())
    }
}

impl<J: OperationJournal + ?Sized> OperationJournal for &mut J {
    fn records(&self) -> &[JournalRecord] {
        (**self).records()
    }

    fn append(&mut self, timestamp: &str, event: JournalEvent) -> Result<(), HostControlError> {
        (**self).append(timestamp, event)
    }
}

/// Execute one typed provider operation and durably record its terminal
/// disposition. Identity, payload, journal and time come from the caller;
/// this shared lifecycle step never selects a host path or allocates resources.
pub fn invoke_recorded_operation<P: Provider>(
    provider: &mut P,
    journal: &mut impl OperationJournal,
    request: ProviderRequest<P::Request>,
    clock: &mut impl FnMut() -> String,
) -> Result<ProviderResponse<P::Response>, HostControlError> {
    let operation_id = request.operation_id.clone();
    let timestamp = clock();
    let mut entered_provider = false;
    let result = invoke_inner(
        provider,
        journal,
        &timestamp,
        &timestamp,
        request,
        &mut entered_provider,
    );
    let disposition = match &result {
        Ok(response) => match response.status {
            ProviderStatus::Succeeded => TerminalDisposition::Succeeded,
            ProviderStatus::Partial => TerminalDisposition::Partial,
            ProviderStatus::Failed | ProviderStatus::Unsupported => TerminalDisposition::Failed,
        },
        Err(error) if error.code == HostControlErrorCode::PartialState => {
            TerminalDisposition::Partial
        }
        Err(_) => TerminalDisposition::Failed,
    };
    if let Err(error) = journal.append(
        &clock(),
        JournalEvent::Terminal {
            operation_id,
            disposition,
        },
    ) {
        // A failed acknowledgement after provider entry is never proof that
        // nothing happened. Preserve the admission error when no call started.
        return Err(if entered_provider {
            HostControlError::partial_state()
        } else {
            result.err().unwrap_or(error)
        });
    }
    result
}

/// Record a consumed-input effect through the same durable provider boundary.
/// Private inputs stay in the closure; only its redacted receipt is journaled.
pub fn invoke_recorded_effect<T>(
    journal: &mut impl OperationJournal,
    request: ProviderRequest<()>,
    clock: &mut impl FnMut() -> String,
    effect: impl FnOnce() -> Result<(T, Digest), ProviderFailure>,
) -> Result<T, HostControlError> {
    struct Effect<F>(Option<F>);
    impl<T, F: FnOnce() -> Result<(T, Digest), ProviderFailure>> Provider for Effect<F> {
        type Request = ();
        type Response = T;

        fn invoke(
            &mut self,
            request: ProviderRequest<()>,
        ) -> Result<ProviderResponse<T>, ProviderFailure> {
            let (payload, digest) = self.0.take().expect("one recorded provider invocation")()?;
            Ok(ProviderResponse {
                operation_id: request.operation_id,
                idempotency_key: request.idempotency_key,
                status: ProviderStatus::Succeeded,
                receipt_digest: Some(digest),
                payload,
            })
        }
    }
    invoke_recorded_operation(&mut Effect(Some(effect)), journal, request, clock)
        .map(|response| response.payload)
}

/// Journal a typed provider call and reject any response that does not echo
/// the immutable operation and idempotency identities.
pub fn invoke<P: Provider>(
    provider: &mut P,
    journal: &mut impl OperationJournal,
    intent_timestamp: &str,
    observed_timestamp: &str,
    request: ProviderRequest<P::Request>,
) -> Result<ProviderResponse<P::Response>, HostControlError> {
    invoke_inner(
        provider,
        journal,
        intent_timestamp,
        observed_timestamp,
        request,
        &mut false,
    )
}

fn invoke_inner<P: Provider>(
    provider: &mut P,
    journal: &mut impl OperationJournal,
    intent_timestamp: &str,
    observed_timestamp: &str,
    request: ProviderRequest<P::Request>,
    entered_provider: &mut bool,
) -> Result<ProviderResponse<P::Response>, HostControlError> {
    reject_changed_intent(journal, &request)?;
    let operation_id = request.operation_id.clone();
    let idempotency_key = request.idempotency_key.clone();
    journal.append(
        intent_timestamp,
        JournalEvent::Intent {
            operation_id: operation_id.clone(),
            idempotency_key: idempotency_key.clone(),
            intent_digest: request.intent_digest.clone(),
        },
    )?;

    *entered_provider = true;
    let response = match provider.invoke(request) {
        Ok(response) => response,
        Err(failure) => {
            let disposition = if failure.may_have_mutated {
                ProviderDisposition::Partial
            } else {
                ProviderDisposition::Failed
            };
            if failure.may_have_mutated {
                append_post_provider(journal, observed_timestamp, operation_id, disposition, None)?;
            } else {
                journal.append(
                    observed_timestamp,
                    JournalEvent::ProviderObserved {
                        operation_id,
                        disposition,
                        receipt_digest: None,
                    },
                )?;
            }
            return Err(HostControlError::new(
                if failure.may_have_mutated {
                    HostControlErrorCode::PartialState
                } else {
                    HostControlErrorCode::BackendFailure
                },
                ErrorCategory::Backend,
                if failure.may_have_mutated {
                    "provider outcome is uncertain and requires inspection"
                } else {
                    "provider operation failed before a mutation was observed"
                },
                failure.retryable && !failure.may_have_mutated,
            ));
        }
    };

    if response.operation_id != operation_id || response.idempotency_key != idempotency_key {
        append_post_provider(
            journal,
            observed_timestamp,
            operation_id,
            ProviderDisposition::ContractMismatch,
            None,
        )?;
        return Err(HostControlError::new(
            HostControlErrorCode::ProviderContractMismatch,
            ErrorCategory::Backend,
            "provider response identities do not match the request",
            false,
        ));
    }
    if let Err(error) = validate_receipt_shape(&response) {
        append_post_provider(
            journal,
            observed_timestamp,
            operation_id,
            ProviderDisposition::ContractMismatch,
            None,
        )?;
        return Err(error);
    }
    append_post_provider(
        journal,
        observed_timestamp,
        operation_id,
        response.status.into(),
        response.receipt_digest.clone(),
    )?;
    Ok(response)
}

fn append_post_provider(
    journal: &mut impl OperationJournal,
    timestamp: &str,
    operation_id: crate::host_control::Id,
    disposition: ProviderDisposition,
    receipt_digest: Option<crate::configuration::Digest>,
) -> Result<(), HostControlError> {
    journal
        .append(
            timestamp,
            JournalEvent::ProviderObserved {
                operation_id,
                disposition,
                receipt_digest,
            },
        )
        .map(|_| ())
        .map_err(|_| {
            HostControlError::new(
                HostControlErrorCode::PartialState,
                ErrorCategory::Internal,
                "provider returned but its observation could not be journaled",
                false,
            )
        })
}

fn reject_changed_intent<T>(
    journal: &impl OperationJournal,
    request: &ProviderRequest<T>,
) -> Result<(), HostControlError> {
    let mismatch = journal.records().iter().any(|record| {
        matches!(
            &record.event,
            JournalEvent::Intent {
                operation_id,
                idempotency_key,
                intent_digest,
            } if operation_id == &request.operation_id
                && (idempotency_key != &request.idempotency_key
                    || intent_digest != &request.intent_digest)
        )
    });
    if mismatch {
        Err(HostControlError::new(
            HostControlErrorCode::IdempotencyMismatch,
            ErrorCategory::Policy,
            "operation identity was replayed with a different intent",
            false,
        ))
    } else {
        Ok(())
    }
}

fn validate_receipt_shape<T>(response: &ProviderResponse<T>) -> Result<(), HostControlError> {
    let valid = match response.status {
        ProviderStatus::Succeeded => response.receipt_digest.is_some(),
        ProviderStatus::Partial => true,
        ProviderStatus::Failed | ProviderStatus::Unsupported => response.receipt_digest.is_none(),
    };
    if valid {
        Ok(())
    } else {
        Err(HostControlError::new(
            HostControlErrorCode::ProviderContractMismatch,
            ErrorCategory::Backend,
            "provider response has an invalid status and receipt combination",
            false,
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        backend::{Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus},
        configuration::Digest,
        host_control::{
            HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, JournalRecord,
            TerminalDisposition, test_support::TestDirectory,
        },
    };

    use super::{OperationJournal, invoke, invoke_recorded_effect, invoke_recorded_operation};

    // TC-CON-HOST-CONTROL-003 C08: consumed-input effects require durable intent;
    // losing an acknowledgement after file publication cannot prove no effect.
    #[test]
    fn file_effect_requires_durable_intent_and_preserves_uncertain_publication() {
        struct FaultJournal {
            journal: Journal,
            fail_at: Option<usize>,
            appends: usize,
        }
        impl OperationJournal for FaultJournal {
            fn records(&self) -> &[JournalRecord] {
                self.journal.records()
            }
            fn append(&mut self, at: &str, event: JournalEvent) -> Result<(), HostControlError> {
                let failed = self.fail_at == Some(self.appends);
                self.appends += 1;
                if failed {
                    return Err(HostControlError::backend_failure(false));
                }
                self.journal.append(at, event).map(|_| ())
            }
        }
        for fail_at in [None, Some(0), Some(1), Some(2)] {
            let directory = TestDirectory::new();
            let path = directory.path().join("journal.jsonl");
            let output = directory.path().join("published");
            let mut journal = FaultJournal {
                journal: Journal::open(&path).unwrap(),
                fail_at,
                appends: 0,
            };
            let request = request();
            let result = invoke_recorded_effect(
                &mut journal,
                ProviderRequest {
                    operation_id: request.operation_id.clone(),
                    idempotency_key: request.idempotency_key.clone(),
                    intent_digest: request.intent_digest.clone(),
                    payload: (),
                },
                &mut || "2026-09-27T10:00:00Z".to_owned(),
                || {
                    let durable = Journal::open(&path).unwrap();
                    assert!(matches!(
                        &durable.records().last().unwrap().event,
                        JournalEvent::Intent { operation_id, .. }
                            if operation_id == &request.operation_id
                    ));
                    std::fs::write(&output, b"applied").unwrap();
                    Ok(("applied", Digest::of_text("applied")))
                },
            );
            assert_eq!(output.exists(), fail_at != Some(0));
            match fail_at {
                None => assert_eq!(result.unwrap(), "applied"),
                Some(0) => assert_eq!(
                    result.unwrap_err().code,
                    HostControlErrorCode::BackendFailure
                ),
                _ => assert_eq!(result.unwrap_err().code, HostControlErrorCode::PartialState),
            }
            let durable = Journal::open(&path).unwrap();
            assert_eq!(
                durable.records().iter().any(|record| matches!(
                    record.event,
                    JournalEvent::Terminal {
                        disposition: TerminalDisposition::Succeeded,
                        ..
                    }
                )),
                fail_at.is_none()
            );
        }
    }

    struct RecordedProvider {
        journal_path: std::path::PathBuf,
        outcome: Result<ProviderStatus, ProviderFailure>,
        calls: usize,
    }

    impl Provider for RecordedProvider {
        type Request = &'static str;
        type Response = &'static str;

        fn invoke(
            &mut self,
            request: ProviderRequest<Self::Request>,
        ) -> Result<ProviderResponse<Self::Response>, ProviderFailure> {
            // Read through another handle: intent must already be durable
            // before the effect is allowed to start.
            let recorded = Journal::open(&self.journal_path).unwrap();
            assert!(matches!(
                &recorded.records().last().unwrap().event,
                JournalEvent::Intent { operation_id, idempotency_key, intent_digest }
                    if operation_id == &request.operation_id
                        && idempotency_key == &request.idempotency_key
                        && intent_digest == &request.intent_digest
            ));
            self.calls += 1;
            let status = self.outcome?;
            Ok(ProviderResponse {
                operation_id: request.operation_id,
                idempotency_key: request.idempotency_key,
                status,
                receipt_digest: matches!(status, ProviderStatus::Succeeded)
                    .then(|| Digest::of_text("receipt")),
                payload: "observed",
            })
        }
    }

    // TC-CON-HOST-CONTROL-003 C08: shared provider boundary only. Full creation
    // identity, queue/quota and retry coverage remains in runtime_launch_contract.
    #[test]
    fn recorded_operation_preserves_durable_provider_outcomes() {
        for (status, expected) in [
            (ProviderStatus::Succeeded, TerminalDisposition::Succeeded),
            (ProviderStatus::Failed, TerminalDisposition::Failed),
            (ProviderStatus::Unsupported, TerminalDisposition::Failed),
            (ProviderStatus::Partial, TerminalDisposition::Partial),
        ] {
            let directory = TestDirectory::new();
            let path = directory.path().join("journal.jsonl");
            let mut journal = Journal::open(&path).unwrap();
            let mut provider = RecordedProvider {
                journal_path: path.clone(),
                outcome: Ok(status),
                calls: 0,
            };
            let mut timestamps = ["2026-09-26T10:00:00Z", "2026-09-26T10:00:01Z"].into_iter();
            let response =
                invoke_recorded_operation(&mut provider, &mut journal, request(), &mut || {
                    timestamps.next().unwrap().to_owned()
                })
                .unwrap();
            assert_eq!(provider.calls, 1);
            assert_eq!(response.status, status);
            assert_eq!(response.payload, "observed");
            drop(journal);
            let reopened = Journal::open(&path).unwrap();
            assert_eq!(reopened.records().len(), 3);
            assert!(matches!(
                &reopened.records()[2].event,
                JournalEvent::Terminal { operation_id, disposition }
                    if operation_id == &request().operation_id && *disposition == expected
            ));
            assert_eq!(reopened.records()[2].timestamp, "2026-09-26T10:00:01Z");
        }
    }

    // TC-CON-HOST-CONTROL-003 C08: loss after a possible effect remains partial
    // in the reopened journal; the shared boundary does not retry it.
    #[test]
    fn recorded_operation_retains_uncertainty_without_repeating_effects() {
        for may_have_mutated in [false, true] {
            let directory = TestDirectory::new();
            let path = directory.path().join("journal.jsonl");
            let mut journal = Journal::open(&path).unwrap();
            let mut provider = RecordedProvider {
                journal_path: path.clone(),
                outcome: Err(ProviderFailure {
                    retryable: true,
                    may_have_mutated,
                }),
                calls: 0,
            };
            let error =
                invoke_recorded_operation(&mut provider, &mut journal, request(), &mut || {
                    "2026-09-26T10:00:00Z".to_owned()
                })
                .err()
                .expect("provider failure cannot become success");
            assert_eq!(provider.calls, 1);
            let (code, disposition) = if may_have_mutated {
                (
                    HostControlErrorCode::PartialState,
                    TerminalDisposition::Partial,
                )
            } else {
                (
                    HostControlErrorCode::BackendFailure,
                    TerminalDisposition::Failed,
                )
            };
            assert_eq!(error.code, code);
            drop(journal);
            let reopened = Journal::open(&path).unwrap();
            assert_eq!(reopened.records().len(), 3);
            assert_eq!(
                reopened.records()[2].event,
                JournalEvent::Terminal {
                    operation_id: request().operation_id,
                    disposition,
                }
            );
        }
    }

    struct FakeProvider {
        mismatch: bool,
        uncertain: bool,
    }

    impl Provider for FakeProvider {
        type Request = &'static str;
        type Response = &'static str;

        fn invoke(
            &mut self,
            request: ProviderRequest<Self::Request>,
        ) -> Result<ProviderResponse<Self::Response>, ProviderFailure> {
            if self.uncertain {
                return Err(ProviderFailure {
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            Ok(ProviderResponse {
                operation_id: if self.mismatch {
                    Id::new("wrong-operation").unwrap()
                } else {
                    request.operation_id
                },
                idempotency_key: request.idempotency_key,
                status: ProviderStatus::Succeeded,
                receipt_digest: Some(Digest::of_text("receipt")),
                payload: "observed",
            })
        }
    }

    fn request() -> ProviderRequest<&'static str> {
        ProviderRequest {
            operation_id: Id::new("operation-1").unwrap(),
            idempotency_key: Id::new("idempotency-1").unwrap(),
            intent_digest: Digest::of_text("intent"),
            payload: "create",
        }
    }

    #[test]
    fn intent_precedes_the_correlated_receipt() {
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let response = invoke(
            &mut FakeProvider {
                mismatch: false,
                uncertain: false,
            },
            &mut journal,
            "2026-08-22T10:00:00Z",
            "2026-08-22T10:00:01Z",
            request(),
        )
        .unwrap();
        assert_eq!(response.payload, "observed");
        assert_eq!(journal.records().len(), 2);
    }

    #[test]
    fn uncertain_or_mismatched_provider_outcomes_fail_closed() {
        for (mismatch, uncertain, expected) in [
            (true, false, HostControlErrorCode::ProviderContractMismatch),
            (false, true, HostControlErrorCode::PartialState),
        ] {
            let directory = TestDirectory::new();
            let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
            let error = match invoke(
                &mut FakeProvider {
                    mismatch,
                    uncertain,
                },
                &mut journal,
                "2026-08-22T10:00:00Z",
                "2026-08-22T10:00:01Z",
                request(),
            ) {
                Ok(_) => panic!("unsafe provider outcome unexpectedly succeeded"),
                Err(error) => error,
            };
            assert_eq!(error.code, expected);
        }
    }
}
