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
    request: ProviderRequest<P::RequestExtension, P::Request>,
) -> Result<ProviderResponse<P::ResponseExtension, P::Response>, HostControlError> {
    request.validate()?;
    provider.validate_request(&request)?;
    let idempotency_key = journal_idempotency_key(&request.envelope)?;
    reject_changed_intent(journal, &request, &idempotency_key)?;
    let operation_id = request.envelope.operation_id.clone();
    let expected_envelope = request.envelope.clone();
    journal.append(
        intent_timestamp,
        JournalEvent::Intent {
            operation_id: operation_id.clone(),
            idempotency_key: idempotency_key.clone(),
            intent_digest: request.envelope.request_fingerprint.clone(),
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

    if let Err(error) = response
        .envelope
        .validate_for(&expected_envelope, &response.extension)
        .and_then(|()| provider.validate_response(&expected_envelope, &response))
    {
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
        response.envelope.status.into(),
        matches!(
            response.envelope.status,
            ProviderStatus::Succeeded | ProviderStatus::Partial
        )
        .then(|| {
            // The existing journal stores the realized facts digest. Preserve
            // that reference when all owned receipts bind the same result, so
            // recovery can compare independently inspected resources. A result
            // with distinct facts (or no resources) binds the complete response.
            match response.envelope.receipts.first() {
                Some(first)
                    if response
                        .envelope
                        .receipts
                        .iter()
                        .all(|receipt| receipt.facts_digest == first.facts_digest) =>
                {
                    first.facts_digest.clone()
                }
                _ => response.envelope.response_fingerprint.clone(),
            }
        }),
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

fn reject_changed_intent<E, A>(
    journal: &Journal,
    request: &ProviderRequest<E, A>,
    journal_key: &crate::host_control::Id,
) -> Result<(), HostControlError> {
    let mismatch = journal.records().iter().any(|record| {
        matches!(
            &record.event,
            JournalEvent::Intent {
                operation_id,
                idempotency_key,
                intent_digest,
            } if (operation_id == &request.envelope.operation_id
                && idempotency_key != journal_key)
                || (idempotency_key == journal_key
                    && intent_digest != &request.envelope.request_fingerprint)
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

/// The existing journal key owns the provider/environment/idempotency tuple.
/// No parallel replay index or provider journal is needed.
fn journal_idempotency_key(
    envelope: &super::ProviderRequestEnvelope,
) -> Result<crate::host_control::Id, HostControlError> {
    let digest = crate::configuration::Digest::of_json(&serde_json::json!({
        "provider": envelope.provider,
        "environmentId": envelope.environment_id,
        "idempotencyKey": envelope.idempotency_key,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())?;
    crate::host_control::Id::new(format!("provider-key-{}", &digest.as_str()[7..]))
}

#[cfg(test)]
mod tests {
    use crate::{
        backend::{
            Provider, ProviderFailure, ProviderRequest, ProviderRequestEnvelope, ProviderResponse,
            ProviderResponseEnvelope, ProviderStatus,
        },
        configuration::Digest,
        host_control::{HostControlErrorCode, Id, Journal, test_support::TestDirectory},
    };

    use super::invoke;

    struct FakeProvider {
        mismatch: bool,
        uncertain: bool,
        calls: usize,
    }

    impl Provider for FakeProvider {
        type Request = &'static str;
        type Response = &'static str;
        type RequestExtension = &'static str;
        type ResponseExtension = &'static str;

        fn validate_request(
            &self,
            request: &ProviderRequest<Self::RequestExtension, Self::Request>,
        ) -> Result<(), crate::host_control::HostControlError> {
            request.validate()
        }

        fn validate_response(
            &self,
            request: &ProviderRequestEnvelope,
            response: &ProviderResponse<Self::ResponseExtension, Self::Response>,
        ) -> Result<(), crate::host_control::HostControlError> {
            response.envelope.validate_for(request, &response.extension)
        }

        fn invoke(
            &mut self,
            request: ProviderRequest<Self::RequestExtension, Self::Request>,
        ) -> Result<ProviderResponse<Self::ResponseExtension, Self::Response>, ProviderFailure>
        {
            self.calls += 1;
            if self.uncertain {
                return Err(ProviderFailure {
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            let mut envelope = ProviderResponseEnvelope::new(
                &request.envelope,
                ProviderStatus::Succeeded,
                Vec::new(),
                crate::network_control::Timestamp::new("2026-10-10T12:00:00Z").unwrap(),
                None,
                &"observed",
            )
            .unwrap();
            if self.mismatch {
                envelope.operation_id = Id::new("wrong-operation").unwrap();
            }
            Ok(ProviderResponse {
                envelope,
                extension: "observed",
                payload: "observed",
            })
        }
    }

    fn request() -> ProviderRequest<&'static str, &'static str> {
        let configuration = crate::configuration::ConfigurationDocument::from_yaml_bytes(
            b"schema_version: \"1\"\nproject:\n  name: project-1\nworkspace:\n  mode: local-only\ncontainer:\n  engine:\n    host: deny\n",
        ).unwrap();
        let plan = crate::configuration::compile_test_plan(&configuration);
        let envelope: ProviderRequestEnvelope = serde_json::from_value(serde_json::json!({
            "schema": "spacesuit.provider-request/v2",
            "contractVersion": "2.0.0",
            "conformanceFingerprint": crate::backend::PROVIDER_ENVELOPE_CONFORMANCE_FINGERPRINT,
            "requestId": "request-1", "operationId": "operation-1",
            "projectId": "project-1", "environmentId": "environment-1",
            "provider": "docker", "providerContractVersion": "5.0.0",
            "kind": "create", "targetFingerprint": Digest::of_text("target"),
            "planFingerprint": plan.fingerprint(), "idempotencyKey": "idempotency-1",
            "extensionDigest": Digest::of_text("unbound"),
            "requestFingerprint": Digest::of_text("unbound"),
            "componentPlans": [{
                "component": "workspace", "interfaceId": "IFC-WORKSPACE-MANAGED-STATE-001",
                "contractVersion": "1.0.0", "planDigest": plan.component_plan(crate::configuration::ComponentKind::Workspace).plan_digest(),
            }],
        })).unwrap();
        ProviderRequest::new(envelope, "create", Some(plan), "typed inputs").unwrap()
    }

    #[test]
    fn intent_precedes_the_correlated_receipt() {
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let response = invoke(
            &mut FakeProvider {
                mismatch: false,
                uncertain: false,
                calls: 0,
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
                    calls: 0,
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

    #[test]
    fn journal_replay_binds_the_provider_environment_and_key_before_effects() {
        let directory = TestDirectory::new();
        let path = directory.path().join("journal.jsonl");
        let mut journal = Journal::open(&path).unwrap();
        let mut provider = FakeProvider {
            mismatch: false,
            uncertain: false,
            calls: 0,
        };
        let timestamp = "2026-10-10T12:00:00Z";
        invoke(&mut provider, &mut journal, timestamp, timestamp, request()).unwrap();
        assert_eq!(provider.calls, 1);
        drop(journal);
        let mut journal = Journal::open(&path).unwrap();
        let mut crossed = request();
        crossed.envelope.operation_id = Id::new("different-operation").unwrap();
        crossed.extension = "different-input";
        crossed.envelope.seal(&crossed.extension).unwrap();
        let error = invoke(&mut provider, &mut journal, timestamp, timestamp, crossed)
            .err()
            .unwrap();
        assert_eq!(error.code, HostControlErrorCode::IdempotencyMismatch);
        assert_eq!(provider.calls, 1);
        assert_eq!(journal.records().len(), 2);

        let mut separate = request();
        separate.envelope.operation_id = Id::new("another-operation").unwrap();
        separate.envelope.environment_id = Id::new("another-environment").unwrap();
        separate.envelope.seal(&separate.extension).unwrap();
        invoke(&mut provider, &mut journal, timestamp, timestamp, separate).unwrap();
        assert_eq!(provider.calls, 2);
    }

    #[test]
    fn invalid_envelope_has_no_journal_entry_or_provider_effect() {
        let directory = TestDirectory::new();
        let mut journal = Journal::open(directory.path().join("journal.jsonl")).unwrap();
        let mut provider = FakeProvider {
            mismatch: false,
            uncertain: false,
            calls: 0,
        };
        let mut invalid = request();
        invalid.envelope.contract_version = "99.0.0".to_owned();
        let error = invoke(
            &mut provider,
            &mut journal,
            "2026-10-10T12:00:00Z",
            "2026-10-10T12:00:00Z",
            invalid,
        )
        .err()
        .unwrap();
        assert_eq!(error.code, HostControlErrorCode::ProviderContractMismatch);
        assert_eq!(provider.calls, 0);
        assert!(journal.records().is_empty());
    }
}
