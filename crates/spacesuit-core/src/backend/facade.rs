use crate::host_control::{
    ErrorCategory, HostControlError, HostControlErrorCode, Journal, JournalEvent,
    ProviderDisposition,
};

use super::{Provider, ProviderRequest, ProviderResponse, ProviderStatus};

/// Journal a typed provider call and reject any response that does not echo
/// the immutable operation and idempotency identities.
pub fn invoke<P: Provider>(
    provider: &mut P,
    journal: &mut Journal,
    intent_timestamp: &str,
    observed_timestamp: &str,
    request: ProviderRequest<P::Request>,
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
    journal: &mut Journal,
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
    journal: &Journal,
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
        host_control::{HostControlErrorCode, Id, Journal, test_support::TestDirectory},
    };

    use super::invoke;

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
