//! Docker's closed physical extension to the common provider envelope.

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{
        ProviderComponentPlanBinding, ProviderError, ProviderErrorCategory, ProviderKind,
        ProviderOperation, ProviderRequest, ProviderRequestEnvelope, ProviderResponse,
        ProviderResponseEnvelope, ProviderStatus, ResourceReceipt,
    },
    configuration::{ComponentKind, Digest, ObservationSupport, ResolvedPlan, TargetAccess},
    host_control::{HostControlError, Id, OwnershipProof},
    network_control::Timestamp,
    operations::DurabilityDisposition,
};

use crate::{
    DockerCleanupScope, DockerDaemonMode, DockerEngineAuthorityRequest, DockerFoundationRequest,
    DockerFoundationResponse, DockerGpuIntent, DockerHostEngineEndpointIdentity, DockerResourceSet,
    DockerRuntimeIdentity, DockerRuntimeSecurityIntent, DockerTarget, EnsureWorkspaceRequest,
};

pub type DockerProviderRequest<A = DockerFoundationRequest> =
    ProviderRequest<DockerProviderRequestExtension, A>;
pub type DockerProviderResponse<A = DockerFoundationResponse> =
    ProviderResponse<DockerProviderResponseExtension, A>;

pub(crate) fn validate_request(
    request: &DockerProviderRequest,
    target: &DockerTarget,
) -> Result<(), HostControlError> {
    request.validate()?;
    let envelope = &request.envelope;
    if envelope.provider != ProviderKind::Docker
        || envelope.target_fingerprint != *target.fingerprint()
        || envelope.kind != request.payload.operation()
        || envelope.destructive_authorization_id.as_ref()
            != request.payload.destructive_authorization()
        || request.extension != request.payload.extension(target)?
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    if let Some(plan) = &request.plan {
        let (project, environment) = request.payload.owner()?;
        let mut bindings = plan
            .component_plans()
            .into_iter()
            .map(ProviderComponentPlanBinding::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        bindings.push(request.payload.input_binding()?);
        if &envelope.project_id != project
            || &envelope.environment_id != environment
            || envelope.component_plans != bindings
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
    }
    Ok(())
}

impl DockerFoundationResponse {
    /// Seal physical results with the common request identity and exact owned
    /// resource receipts. Prepared arguments and command output stay in process.
    pub fn bind(
        self,
        request: &ProviderRequestEnvelope,
        target: &DockerTarget,
        prior: Option<&DockerResourceSet>,
        status: ProviderStatus,
    ) -> Result<DockerProviderResponse, HostControlError> {
        let observed_at = Timestamp::new(jiff::Timestamp::now().to_string())
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        let mut extension = DockerProviderResponseExtension {
            operation: request.kind,
            target: target.clone(),
            runtime_identity: None,
            capability_report: None,
            resources: Vec::new(),
            inspection_facts: None,
            transport_handle: None,
            durability_facts: Vec::new(),
            enforcement_proofs: Vec::new(),
        };
        let resources = match &self {
            Self::Workspace(resources) => Some(resources.as_ref()),
            Self::NetworkedWorkspace(workspace) => Some(&workspace.resources),
            Self::Exec(_) | Self::CodexRuntime(_) | Self::AppServer(_) | Self::Cleanup(_) => prior,
            Self::Discovery(discovery) => {
                extension.runtime_identity = Some(discovery.runtime.clone());
                extension.capability_report = Some(discovery_report(discovery, &observed_at)?);
                None
            }
            Self::Rejected(_) => None,
        };
        let mut receipts = Vec::new();
        if let Some(resources) = resources {
            let facts_digest = self.facts_digest()?;
            for (ownership, kind, scope, disposition) in resource_facts(resources)? {
                if let Self::Cleanup(cleanup) = &self
                    && !cleanup.removed_resources.contains(&ownership)
                {
                    continue;
                }
                let identity = Digest::of_json(&serde_json::json!({
                    "operation":request.operation_id, "ownership":ownership, "facts":facts_digest,
                }))
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
                receipts.push(ResourceReceipt {
                    receipt_id: Id::new(format!("receipt-{}", &identity.as_str()[7..]))?,
                    operation_id: request.operation_id.clone(),
                    resource_kind: Id::new(kind.as_str())?,
                    resource_id: ownership.resource_id.clone(),
                    provider_id: ownership.provider_id.clone(),
                    observed_at: observed_at.clone(),
                    ownership: ownership.clone(),
                    facts_digest: facts_digest.clone(),
                });
                extension.resources.push(DockerResourceHandle {
                    provider_id: ownership.provider_id.clone(),
                    kind,
                    resource_id: ownership.resource_id.clone(),
                    owner_id: ownership.owner_id.clone(),
                    creation_nonce: ownership.creation_nonce.clone(),
                    receipt_digest: ownership.receipt_digest.clone(),
                    durability_scope: scope,
                    durability_disposition: disposition,
                    observed_at: observed_at.clone(),
                });
            }
            if request.kind == ProviderOperation::Inspect
                && status == ProviderStatus::Succeeded
                && matches!(self, Self::Workspace(_))
            {
                // Workspace inspection succeeds only after observe_recorded has
                // compared the actual container, volumes, mounts and authority.
                // The normalized realized values therefore equal the intent.
                extension.durability_facts =
                    observed_durability(&extension.resources, &facts_digest);
                extension.inspection_facts = Some(DockerInspectionFacts {
                    inspection_id: request.operation_id.clone(),
                    target_fingerprint: target.fingerprint().clone(),
                    plan_fingerprint: request
                        .plan_fingerprint
                        .clone()
                        .ok_or_else(HostControlError::provider_contract_mismatch)?,
                    resources: extension.resources.clone(),
                    engine_authority: observed_engine_authority(resources),
                    runtime_security: DockerRuntimeSecurityFact {
                        requested: resources.runtime_security.clone(),
                        realized: Some(resources.runtime_security.clone()),
                        verdict: DockerFactVerdict::Verified,
                        incompatibilities: Vec::new(),
                        evidence_digest: facts_digest.clone(),
                    },
                    gpus: resources
                        .gpus
                        .iter()
                        .map(|gpu| DockerGpuFact {
                            requested: gpu.clone(),
                            realized: Some(gpu.clone()),
                            verdict: DockerFactVerdict::Verified,
                            evidence_digest: facts_digest.clone(),
                        })
                        .collect(),
                    durability: extension.durability_facts.clone(),
                    // Container inspection does not read kernel enforcement.
                    enforcement_verdict: DockerFactVerdict::Unverifiable,
                    observed_at: observed_at.clone(),
                });
            }
        }
        let error = match &self {
            Self::Rejected(rejection) => {
                let code = serde_json::to_value(rejection.code)
                    .map_err(|_| HostControlError::provider_contract_mismatch())?;
                Some(ProviderError {
                    code: Id::new(code.as_str().ok_or_else(HostControlError::provider_contract_mismatch)?)?,
                    category: ProviderErrorCategory::Backend,
                    message: rejection.message.clone(), retryable: false, safe_actions: Vec::new(),
                })
            }
            _ if status == ProviderStatus::Partial => Some(ProviderError {
                code: Id::new("DKR_REALIZATION_PARTIAL")?, category: ProviderErrorCategory::Backend,
                message: "Docker realization is incomplete; inspect the returned owned resources before retrying".to_owned(),
                retryable: false, safe_actions: vec!["inspect".to_owned()],
            }),
            _ => None,
        };
        let envelope = ProviderResponseEnvelope::new(
            request,
            status,
            receipts,
            observed_at,
            error,
            &extension,
        )?;
        envelope.validate_for(request, &extension)?;
        let response = ProviderResponse {
            envelope,
            extension,
            payload: self,
        };
        validate_response(request, &response)?;
        Ok(response)
    }

    pub fn facts_digest(&self) -> Result<Digest, HostControlError> {
        let value = match self {
            Self::Discovery(value) => serde_json::to_value(value),
            Self::Workspace(value) => serde_json::to_value(value),
            Self::NetworkedWorkspace(value) => serde_json::to_value(value),
            Self::Exec(value) => serde_json::to_value(value),
            Self::CodexRuntime(value) => serde_json::to_value(value),
            Self::AppServer(value) => serde_json::to_value(value),
            Self::Cleanup(value) => serde_json::to_value(value),
            Self::Rejected(value) => serde_json::to_value(value),
        }
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
        Digest::of_json(&value).map_err(|_| HostControlError::provider_contract_mismatch())
    }
}

/// Validate the complete physical result at the caller boundary, including
/// the one-to-one relationship between returned handles and owned receipts.
pub fn validate_response(
    request: &ProviderRequestEnvelope,
    response: &DockerProviderResponse,
) -> Result<(), HostControlError> {
    response
        .envelope
        .validate_for(request, &response.extension)?;
    let extension = &response.extension;
    if request.provider != ProviderKind::Docker
        || extension.operation != request.kind
        || extension.target.fingerprint() != &request.target_fingerprint
        || extension.resources.len() != response.envelope.receipts.len()
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    if let Some(inspection) = &extension.inspection_facts {
        let security = &inspection.runtime_security;
        if request.kind != ProviderOperation::Inspect
            || inspection.target_fingerprint != request.target_fingerprint
            || Some(&inspection.plan_fingerprint) != request.plan_fingerprint.as_ref()
            || inspection.inspection_id != request.operation_id
            || inspection.resources != extension.resources
            || inspection.observed_at != response.envelope.observed_at
            || (security.verdict == DockerFactVerdict::Verified
                && (security.realized.as_ref() != Some(&security.requested)
                    || !security.incompatibilities.is_empty()))
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
    }
    match &response.payload {
        DockerFoundationResponse::Discovery(discovery) => {
            if request.kind != ProviderOperation::Discover
                || discovery.target != extension.target
                || extension.runtime_identity.as_ref() != Some(&discovery.runtime)
                || !extension.resources.is_empty()
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            discovery.runtime.validate_for(&extension.target)?;
            if extension.capability_report.as_ref()
                != Some(&discovery_report(
                    discovery,
                    &response.envelope.observed_at,
                )?)
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        DockerFoundationResponse::Workspace(resources) => {
            if request.kind == ProviderOperation::Inspect
                && response.envelope.status == ProviderStatus::Succeeded
                && extension.inspection_facts.is_none()
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            validate_resource_result(request, extension, &response.envelope.receipts, resources)?;
        }
        DockerFoundationResponse::NetworkedWorkspace(workspace) => {
            validate_resource_result(
                request,
                extension,
                &response.envelope.receipts,
                &workspace.resources,
            )?;
        }
        DockerFoundationResponse::Exec(_) => {
            if !response
                .envelope
                .receipts
                .iter()
                .any(|receipt| receipt.resource_kind.as_str() == "container")
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        DockerFoundationResponse::CodexRuntime(result) => {
            validate_primary_receipt(&response.envelope.receipts, &result.primary_container_id)?;
        }
        DockerFoundationResponse::AppServer(result) => {
            validate_primary_receipt(&response.envelope.receipts, &result.primary_container_id)?;
        }
        DockerFoundationResponse::Cleanup(result) => {
            if result.removed_resources.len() != response.envelope.receipts.len()
                || result.removed_resources.iter().any(|proof| {
                    !response
                        .envelope
                        .receipts
                        .iter()
                        .any(|receipt| &receipt.ownership == proof)
                })
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        DockerFoundationResponse::Rejected(_) => {
            if !matches!(
                response.envelope.status,
                ProviderStatus::Failed | ProviderStatus::Unsupported
            ) || !extension.resources.is_empty()
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
    }
    let facts = response.payload.facts_digest()?;
    for (index, resource) in extension.resources.iter().enumerate() {
        if extension.resources[..index].iter().any(|prior| {
            prior.provider_id == resource.provider_id && prior.resource_id == resource.resource_id
        }) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let receipts = response
            .envelope
            .receipts
            .iter()
            .filter(|receipt| {
                receipt.provider_id == resource.provider_id
                    && receipt.resource_id == resource.resource_id
            })
            .collect::<Vec<_>>();
        if receipts.len() != 1 {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let receipt = receipts[0];
        if receipt.resource_kind.as_str() != resource.kind.as_str()
            || receipt.ownership.owner_id != resource.owner_id
            || receipt.ownership.creation_nonce != resource.creation_nonce
            || receipt.ownership.receipt_digest != resource.receipt_digest
            || receipt.observed_at != resource.observed_at
            || receipt.facts_digest != facts
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
    }
    Ok(())
}

pub(crate) fn attach_failed_inspection(
    request: &ProviderRequestEnvelope,
    response: &mut DockerProviderResponse,
    resources: &DockerResourceSet,
    security: DockerRuntimeSecurityFact,
) -> Result<(), HostControlError> {
    if response.envelope.status != ProviderStatus::Failed
        || resources.owner_id != request.project_id
        || resources.environment_id != request.environment_id
        || resources.target_fingerprint != request.target_fingerprint
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let evidence = response.payload.facts_digest()?;
    response.extension.inspection_facts = Some(DockerInspectionFacts {
        inspection_id: request.operation_id.clone(),
        target_fingerprint: request.target_fingerprint.clone(),
        plan_fingerprint: request
            .plan_fingerprint
            .clone()
            .ok_or_else(HostControlError::provider_contract_mismatch)?,
        resources: Vec::new(),
        engine_authority: DockerEngineAuthorityObservation {
            host: DockerHostEngineObservation {
                requested_access: resources.engine_authority.host().access(),
                authority: DockerObservedHostEngineAuthority::Unverifiable,
                endpoint_identity: None,
            },
            private: DockerObservedPrivateEngineAuthority::Unverifiable,
        },
        runtime_security: security,
        gpus: resources
            .gpus
            .iter()
            .map(|gpu| DockerGpuFact {
                requested: gpu.clone(),
                realized: None,
                verdict: DockerFactVerdict::Unverifiable,
                evidence_digest: evidence.clone(),
            })
            .collect(),
        durability: Vec::new(),
        enforcement_verdict: DockerFactVerdict::Unverifiable,
        observed_at: response.envelope.observed_at.clone(),
    });
    response.envelope = ProviderResponseEnvelope::new(
        request,
        response.envelope.status,
        response.envelope.receipts.clone(),
        response.envelope.observed_at.clone(),
        response.envelope.error.clone(),
        &response.extension,
    )?;
    validate_response(request, response)
}

fn discovery_report(
    discovery: &crate::DockerDiscovery,
    observed_at: &Timestamp,
) -> Result<DockerCapabilityReport, HostControlError> {
    let evidence = Digest::of_json(&serde_json::json!(discovery))
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    let time: jiff::Timestamp = observed_at
        .as_str()
        .parse()
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    let valid_until = Timestamp::new((time + jiff::SignedDuration::from_mins(5)).to_string())
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    // Read-only daemon discovery proves its selected runtime and settings API.
    // Namespace/kernel policy and private-engine requirements need their own
    // observations; an engine version alone is not evidence for those claims.
    Ok(DockerCapabilityReport {
        report_id: Id::new(format!("docker-discovery-{}", &evidence.as_str()[7..]))?,
        provider: ProviderKind::Docker,
        provider_contract_version: ProviderKind::Docker.contract_version().to_owned(),
        target_fingerprint: discovery.target.fingerprint().clone(),
        observation_set_digest: evidence.clone(),
        runtime: discovery.runtime.clone(),
        observed_at: observed_at.clone(),
        valid_until,
        capabilities: vec![DockerCapabilityObservation {
            observation_id: Id::new("nvidia-runtime")?,
            capability: Id::new("nvidia-gpu-runtime")?,
            support: if discovery.nvidia_gpu_support {
                ObservationSupport::Supported
            } else {
                ObservationSupport::Unsupported
            },
            mechanism: Id::new("docker-engine-runtimes")?,
            evidence_digest: evidence.clone(),
        }],
        path_facts: Vec::new(),
        network_facts: Vec::new(),
        network_enforcement: DockerNetworkEnforcementCapabilities {
            shared_network_namespace_setup: false,
            namespace_identity_inspection: false,
            atomic_nftables_install: false,
            ipv4: false,
            ipv6: false,
            runtime_event_monitoring: false,
            provider_settings_inspection: true,
            admission_supervisor: false,
            helper_removal_proof: false,
            exec_attach_byte_tunnel: false,
            automatic_ungated_restart_disabled: false,
            checkpoint_restore_regated: false,
            evidence_digest: evidence.clone(),
        },
        private_engine: DockerPrivateEngineDiscovery::Unverifiable {
            reason: DockerPrivateEngineDiscoveryReason::DiscoveryUnavailable,
            mechanism: Id::new("docker-private-engine")?,
            evidence_digest: evidence,
        },
    })
}

fn observed_engine_authority(resources: &DockerResourceSet) -> DockerEngineAuthorityObservation {
    DockerEngineAuthorityObservation {
        host: DockerHostEngineObservation {
            requested_access: resources.engine_authority.host().access(),
            authority: match resources.engine_authority.host().access() {
                crate::DockerHostEngineAccess::Deny => DockerObservedHostEngineAuthority::Denied,
                crate::DockerHostEngineAccess::Raw => {
                    DockerObservedHostEngineAuthority::HostAdministrative
                }
            },
            endpoint_identity: resources
                .engine_authority
                .host()
                .endpoint_identity()
                .cloned(),
        },
        private: if resources.private_engine.is_some() {
            DockerObservedPrivateEngineAuthority::EnvironmentPrivate
        } else {
            DockerObservedPrivateEngineAuthority::Denied
        },
    }
}

fn observed_durability(
    resources: &[DockerResourceHandle],
    evidence: &Digest,
) -> Vec<DockerDurabilityFact> {
    let mut facts: Vec<DockerDurabilityFact> = Vec::new();
    for resource in resources {
        if facts
            .iter()
            .any(|fact| fact.scope == resource.durability_scope)
        {
            continue;
        }
        let disposition = resource.durability_disposition;
        facts.push(DockerDurabilityFact {
            scope: resource.durability_scope,
            requested_disposition: disposition,
            realized_disposition: match disposition {
                DurabilityDisposition::Durable => DockerObservedDurability::Durable,
                DurabilityDisposition::Refreshable => DockerObservedDurability::Refreshable,
                DurabilityDisposition::Replaceable => DockerObservedDurability::Replaceable,
                DurabilityDisposition::Ephemeral => DockerObservedDurability::Ephemeral,
            },
            verdict: DockerFactVerdict::Verified,
            evidence_digest: evidence.clone(),
        });
    }
    facts
}

fn validate_primary_receipt(
    receipts: &[ResourceReceipt],
    primary: &Id,
) -> Result<(), HostControlError> {
    if receipts.iter().any(|receipt| {
        receipt.resource_id == *primary && receipt.resource_kind.as_str() == "container"
    }) {
        Ok(())
    } else {
        Err(HostControlError::provider_contract_mismatch())
    }
}

fn validate_resource_result(
    request: &ProviderRequestEnvelope,
    extension: &DockerProviderResponseExtension,
    receipts: &[ResourceReceipt],
    resources: &DockerResourceSet,
) -> Result<(), HostControlError> {
    let facts = resource_facts(resources)?;
    if resources.owner_id != request.project_id
        || resources.environment_id != request.environment_id
        || resources.target_fingerprint != request.target_fingerprint
        || facts.len() != receipts.len()
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    for (ownership, kind, scope, disposition) in facts {
        if !receipts
            .iter()
            .any(|receipt| receipt.ownership == ownership)
            || !extension.resources.iter().any(|resource| {
                resource.provider_id == ownership.provider_id
                    && resource.resource_id == ownership.resource_id
                    && resource.kind == kind
                    && resource.durability_scope == scope
                    && resource.durability_disposition == disposition
            })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
    }
    if let Some(inspection) = &extension.inspection_facts {
        let evidence = Digest::of_json(&serde_json::json!(resources))
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        let security = &inspection.runtime_security;
        if inspection.target_fingerprint != request.target_fingerprint
            || Some(&inspection.plan_fingerprint) != request.plan_fingerprint.as_ref()
            || inspection.inspection_id != request.operation_id
            || inspection.resources != extension.resources
            || inspection.engine_authority != observed_engine_authority(resources)
            || security.requested != resources.runtime_security
            || security.realized.as_ref() != Some(&resources.runtime_security)
            || security.verdict != DockerFactVerdict::Verified
            || !security.incompatibilities.is_empty()
            || security.evidence_digest != evidence
            || inspection.durability != observed_durability(&extension.resources, &evidence)
            || extension.durability_facts != inspection.durability
            || inspection.gpus.len() != resources.gpus.len()
            || inspection
                .gpus
                .iter()
                .zip(&resources.gpus)
                .any(|(fact, gpu)| {
                    &fact.requested != gpu
                        || fact.realized.as_ref() != Some(gpu)
                        || fact.verdict != DockerFactVerdict::Verified
                        || fact.evidence_digest != evidence
                })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
    }
    Ok(())
}

fn resource_facts(
    resources: &DockerResourceSet,
) -> Result<
    Vec<(
        OwnershipProof,
        DockerResourceKind,
        DockerResourceScope,
        DurabilityDisposition,
    )>,
    HostControlError,
> {
    use spacesuit_core::operations::DurabilityScope;
    crate::lifecycle::resource_observations(resources)?
        .into_iter()
        .map(|observed| {
            let kind = match observed.resource_kind.as_str() {
                "primary-container" | "private-engine-container" => DockerResourceKind::Container,
                "workspace-volume"
                | "codex-session-volume"
                | "private-engine-state-volume"
                | "private-engine-socket-volume" => DockerResourceKind::Volume,
                "environment-network" => DockerResourceKind::Network,
                _ => return Err(HostControlError::provider_contract_mismatch()),
            };
            let scope = match observed.durability.scope {
                DurabilityScope::Compute => DockerResourceScope::Compute,
                DurabilityScope::Workspace => DockerResourceScope::Workspace,
                DurabilityScope::CodexSession => DockerResourceScope::CodexSession,
                DurabilityScope::Engine => DockerResourceScope::Engine,
                _ => return Err(HostControlError::provider_contract_mismatch()),
            };
            Ok((
                observed.recorded_ownership,
                kind,
                scope,
                observed.durability.disposition,
            ))
        })
        .collect()
}

impl DockerFoundationRequest {
    /// Bind physical arguments to the already compiled project plan. The extra
    /// backend binding covers the exact effect arguments (including owner argv)
    /// without putting private inputs or package archives into the wire record.
    pub fn bind(
        self,
        target: &DockerTarget,
        plan: &ResolvedPlan,
        operation_id: Id,
        idempotency_key: Id,
    ) -> Result<DockerProviderRequest, HostControlError> {
        let (project_id, environment_id) = self.owner()?;
        let mut envelope = ProviderRequestEnvelope::new(
            ProviderKind::Docker,
            self.operation(),
            operation_id,
            idempotency_key,
            project_id.clone(),
            environment_id.clone(),
            target.fingerprint().clone(),
            Some(plan),
            self.destructive_authorization().cloned(),
        )?;
        envelope.component_plans.push(self.input_binding()?);
        let extension = self.extension(target)?;
        ProviderRequest::new(envelope, extension, Some(plan.clone()), self)
    }

    pub fn discovery(
        target: &DockerTarget,
        project_id: Id,
        environment_id: Id,
        operation_id: Id,
        idempotency_key: Id,
    ) -> Result<DockerProviderRequest, HostControlError> {
        let payload = Self::Discover;
        let envelope = ProviderRequestEnvelope::new(
            ProviderKind::Docker,
            ProviderOperation::Discover,
            operation_id,
            idempotency_key,
            project_id,
            environment_id,
            target.fingerprint().clone(),
            None,
            None,
        )?;
        ProviderRequest::new(envelope, payload.extension(target)?, None, payload)
    }

    pub(crate) fn operation(&self) -> ProviderOperation {
        match self {
            Self::Discover => ProviderOperation::Discover,
            Self::EnsureWorkspace(request) if request.prior_resources.is_none() => {
                ProviderOperation::Create
            }
            Self::EnsureNetworkedWorkspace(request)
                if request.retained_resources.is_none()
                    && request.workspace.prior_resources.is_none() =>
            {
                ProviderOperation::Create
            }
            Self::EnsureWorkspace(_)
            | Self::EnsureNetworkedWorkspace(_)
            | Self::UpdateCodex(_)
            | Self::StartAppServer(_)
            | Self::StopAppServer(_) => ProviderOperation::Reconcile,
            Self::Inspect(_) | Self::InspectCodex(_) | Self::InspectAppServer(_) => {
                ProviderOperation::Inspect
            }
            Self::Start(_) => ProviderOperation::Start,
            Self::Stop(_) => ProviderOperation::Stop,
            Self::Remove(_) => ProviderOperation::Remove,
            Self::Exec(_) => ProviderOperation::Transport,
        }
    }

    pub fn owner(&self) -> Result<(&Id, &Id), HostControlError> {
        match self {
            Self::EnsureWorkspace(request) => Ok((&request.owner_id, &request.environment_id)),
            Self::EnsureNetworkedWorkspace(request) => Ok((
                &request.workspace.owner_id,
                &request.workspace.environment_id,
            )),
            _ => self
                .resources()
                .map(|resources| (&resources.owner_id, &resources.environment_id))
                .ok_or_else(HostControlError::provider_contract_mismatch),
        }
    }

    pub fn resources(&self) -> Option<&DockerResourceSet> {
        match self {
            Self::Discover => None,
            Self::EnsureWorkspace(request) => request.prior_resources.as_deref(),
            Self::EnsureNetworkedWorkspace(request) => request
                .retained_resources
                .as_ref()
                .or(request.workspace.prior_resources.as_deref()),
            Self::Inspect(resources)
            | Self::Start(resources)
            | Self::Stop(resources)
            | Self::InspectCodex(resources) => Some(resources),
            Self::Remove(request) => Some(&request.resources),
            Self::Exec(request) => Some(&request.resources),
            Self::UpdateCodex(request) => Some(&request.resources),
            Self::StartAppServer(request)
            | Self::InspectAppServer(request)
            | Self::StopAppServer(request) => Some(&request.resources),
        }
    }

    pub(crate) fn destructive_authorization(&self) -> Option<&Id> {
        match self {
            Self::Remove(request) => Some(&request.destructive_authorization_id),
            _ => None,
        }
    }

    pub(crate) fn extension(
        &self,
        target: &DockerTarget,
    ) -> Result<DockerProviderRequestExtension, HostControlError> {
        let mut extension = DockerProviderRequestExtension {
            operation: self.operation(),
            target: target.clone(),
            runtime_identity: None,
            required_capability_ids: Vec::new(),
            engine_authority: DockerEngineAuthorityRequest::strict(),
            durability: Vec::new(),
            target_claims: Vec::new(),
            resource_selectors: Vec::new(),
            verification_requirements: Vec::new(),
            runtime_security: DockerRuntimeSecurityIntent::restrictive(),
            gpus: Vec::new(),
            transport_intent: None,
            authorized_destructive_scopes: Vec::new(),
        };
        if let Some(resources) = self.resources() {
            if resources.target_fingerprint != *target.fingerprint() {
                return Err(HostControlError::provider_contract_mismatch());
            }
            extension.engine_authority = resources.engine_authority.clone();
            extension.runtime_security = resources.runtime_security.clone();
            extension.gpus = resources.gpus.clone();
            extension.resource_selectors = resource_ownerships(resources)
                .into_iter()
                .map(DockerResourceSelector::from)
                .collect();
        }
        let workspace = match self {
            Self::EnsureWorkspace(request) => Some(request),
            Self::EnsureNetworkedWorkspace(request) => Some(&request.workspace),
            _ => None,
        };
        if let Some(request) = workspace {
            extension.engine_authority = request.engine_authority.clone();
            extension.runtime_security = request.runtime_security.clone();
            extension.gpus = request.gpus.clone();
            extension.target_claims.push(DockerTargetClaim {
                claim_id: Id::new(request.workspace.workspace_id())?,
                target_kind: DockerTargetKind::Path,
                normalized_target: "/workspace".to_owned(),
                access: TargetAccess::ReadWrite,
            });
            extension
                .target_claims
                .extend(
                    request
                        .projection_mounts
                        .iter()
                        .map(|mount| DockerTargetClaim {
                            claim_id: mount.projection_id().clone(),
                            target_kind: DockerTargetKind::Path,
                            normalized_target: mount.target_path().to_owned(),
                            access: if mount.writable() {
                                TargetAccess::ReadWrite
                            } else {
                                TargetAccess::ReadOnly
                            },
                        }),
                );
            if let Some(previous) = &request.prior_replaceable_compute_ownership
                && !extension
                    .resource_selectors
                    .iter()
                    .any(|selector| &selector.ownership == previous)
            {
                extension.resource_selectors.push(previous.into());
            }
            extension.durability = vec![
                DockerDurabilityIntent {
                    scope: DockerResourceScope::Compute,
                    disposition: DurabilityDisposition::Replaceable,
                },
                DockerDurabilityIntent {
                    scope: DockerResourceScope::Workspace,
                    disposition: DurabilityDisposition::Durable,
                },
                DockerDurabilityIntent {
                    scope: DockerResourceScope::CodexSession,
                    disposition: DurabilityDisposition::Durable,
                },
            ];
        }
        if let Self::Remove(request) = self {
            request.validate()?;
            extension.authorized_destructive_scopes =
                request.authorized_scopes.iter().copied().collect();
        }
        extension.engine_authority.validate_for(target)?;
        extension.runtime_security.validate()?;
        Ok(extension)
    }

    pub(crate) fn input_binding(&self) -> Result<ProviderComponentPlanBinding, HostControlError> {
        use serde_json::json;
        let input = match self {
            Self::Discover => return Err(HostControlError::provider_contract_mismatch()),
            Self::EnsureWorkspace(request) => {
                json!({"kind":"workspace", "input": workspace_input(request)})
            }
            Self::EnsureNetworkedWorkspace(request) => json!({
                "kind":"networked-workspace", "input":workspace_input(&request.workspace),
                "policy":request.plans.policy, "gateway":request.plans.gateway, "publications":request.plans.publications,
                "services":request.services, "admissionNonce":request.admission.admission_nonce_digest,
                "supervisorIdentity":request.admission.supervisor_identity_digest,
                "tlsEvidence":request.admission.tls_evidence_id, "observedAt":request.admission.observed_at,
                "recovery":request.recovery,
            }),
            Self::Exec(request) => json!({"kind":"exec", "argv":request.argv}),
            Self::UpdateCodex(request) => json!({
                "kind":"update-codex", "previous":request.previous, "release":request.release,
                "architecture":request.architecture, "packageDigest":request.package_digest,
            }),
            Self::StartAppServer(request)
            | Self::InspectAppServer(request)
            | Self::StopAppServer(request) => json!({
                "kind": match self { Self::StartAppServer(_) => "start-app-server", Self::StopAppServer(_) => "stop-app-server", _ => "inspect-app-server" },
                "instanceId":request.instance_id, "processGeneration":request.process_generation, "runtimeDigest":request.runtime_digest,
            }),
            Self::Inspect(_) => json!({"kind":"inspect"}),
            Self::InspectCodex(_) => json!({"kind":"inspect-codex"}),
            Self::Start(_) => json!({"kind":"start"}),
            Self::Stop(_) => json!({"kind":"stop"}),
            Self::Remove(_) => json!({"kind":"remove"}),
        };
        Ok(ProviderComponentPlanBinding {
            component: ComponentKind::Backend,
            interface_id: Id::new("IFC-BACKEND-DOCKER-PROVIDER-001")?,
            contract_version: "1.0.0".to_owned(),
            plan_digest: Digest::of_json(&input)
                .map_err(|_| HostControlError::provider_contract_mismatch())?,
        })
    }
}

pub(crate) fn workspace_intent(
    plan: &ResolvedPlan,
    target: &DockerTarget,
    request: &EnsureWorkspaceRequest,
) -> Result<Digest, HostControlError> {
    let attach_digest = request
        .dev_container_attach
        .as_ref()
        .map(|attach| {
            Digest::of_json(&serde_json::json!(attach))
                .map_err(|_| HostControlError::provider_contract_mismatch())
        })
        .transpose()?;
    Digest::of_json(&serde_json::json!({
        "kind":"ensure-workspace", "configuration":plan.configuration_digest(),
        "target":target.fingerprint(), "environment":request.environment_id,
        "devContainerAttach":attach_digest,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())
}

fn workspace_input(request: &EnsureWorkspaceRequest) -> serde_json::Value {
    serde_json::json!({
        "environmentInstanceId": request.environment_instance_id, "creationNonce": request.creation_nonce,
        "image": request.image, "runtimeUser": request.runtime_user, "workspace": request.workspace,
        "privateEngine": request.private_engine, "networkAccess": request.network_access,
        "privateControlIngress": request.private_control_ingress, "runtimeResources": request.runtime_resources,
        "devContainerAttach": request.dev_container_attach, "storage": {"workspace":request.storage.workspace, "codexHome":request.storage.codex_home},
        "projectionMounts": request.projection_mounts.iter().map(crate::DockerProjectionMountRecord::from).collect::<Vec<_>>(),
        "projectionEnvironment": request.projection_environment.iter().map(crate::DockerProjectionEnvironmentRecord::from).collect::<Vec<_>>(),
    })
}

pub(crate) fn resource_ownerships(resources: &DockerResourceSet) -> Vec<&OwnershipProof> {
    let mut owners = vec![&resources.container_ownership];
    owners.extend(resources.volume_ownership.iter());
    owners.extend(resources.codex_session_volume_ownership.iter());
    owners.extend(resources.network_ownership.iter());
    if let Some(engine) = &resources.private_engine {
        owners.extend([
            &engine.container_ownership,
            &engine.state_volume_ownership,
            &engine.socket_volume_ownership,
        ]);
    }
    owners
}

impl EnsureWorkspaceRequest {
    pub fn bind(
        self,
        target: &DockerTarget,
        plan: &ResolvedPlan,
        operation_id: Id,
        idempotency_key: Id,
    ) -> Result<DockerProviderRequest<Self>, HostControlError> {
        let request = DockerFoundationRequest::EnsureWorkspace(self).bind(
            target,
            plan,
            operation_id,
            idempotency_key,
        )?;
        let DockerFoundationRequest::EnsureWorkspace(payload) = request.payload else {
            unreachable!()
        };
        Ok(ProviderRequest {
            envelope: request.envelope,
            extension: request.extension,
            plan: request.plan,
            payload,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerProviderRequestExtension {
    pub operation: ProviderOperation,
    pub target: DockerTarget,
    #[serde(deserialize_with = "Option::deserialize")]
    pub runtime_identity: Option<DockerRuntimeIdentity>,
    pub required_capability_ids: Vec<Id>,
    pub engine_authority: DockerEngineAuthorityRequest,
    pub durability: Vec<DockerDurabilityIntent>,
    pub target_claims: Vec<DockerTargetClaim>,
    pub resource_selectors: Vec<DockerResourceSelector>,
    pub verification_requirements: Vec<DockerVerificationRequirement>,
    pub runtime_security: DockerRuntimeSecurityIntent,
    pub gpus: Vec<DockerGpuIntent>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub transport_intent: Option<DockerTransportIntent>,
    pub authorized_destructive_scopes: Vec<DockerCleanupScope>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerProviderResponseExtension {
    pub operation: ProviderOperation,
    pub target: DockerTarget,
    #[serde(deserialize_with = "Option::deserialize")]
    pub runtime_identity: Option<DockerRuntimeIdentity>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub capability_report: Option<DockerCapabilityReport>,
    pub resources: Vec<DockerResourceHandle>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub inspection_facts: Option<DockerInspectionFacts>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub transport_handle: Option<DockerTransportHandle>,
    pub durability_facts: Vec<DockerDurabilityFact>,
    pub enforcement_proofs: Vec<DockerEnforcementProof>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerResourceScope {
    Compute,
    Workspace,
    CodexSession,
    Credentials,
    Caches,
    CopiedInput,
    RuntimeOverlay,
    ServiceState,
    Engine,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerDurabilityIntent {
    pub scope: DockerResourceScope,
    pub disposition: DurabilityDisposition,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerTargetKind {
    Path,
    Port,
    Socket,
    Network,
    Volume,
    ResourceName,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerTargetClaim {
    pub claim_id: Id,
    pub target_kind: DockerTargetKind,
    pub normalized_target: String,
    pub access: TargetAccess,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerResourceSelector {
    pub provider_id: Id,
    pub resource_id: Id,
    pub receipt_digest: Digest,
    pub ownership: OwnershipProof,
}

impl From<&OwnershipProof> for DockerResourceSelector {
    fn from(ownership: &OwnershipProof) -> Self {
        Self {
            provider_id: ownership.provider_id.clone(),
            resource_id: ownership.resource_id.clone(),
            receipt_digest: ownership.receipt_digest.clone(),
            ownership: ownership.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerVerificationKind {
    Inspection,
    NegativeProbe,
    HealthProbe,
    OwnershipProof,
    DurabilityProof,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerOrigin {
    MainEnvironment,
    Service,
    Build,
    PrivateEngine,
    RegistryClient,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerVerificationRequirement {
    pub requirement_id: Id,
    pub kind: DockerVerificationKind,
    pub origins: Vec<DockerOrigin>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerTransportIntent {
    pub container_id: Id,
    pub host_address: String,
    pub remote_port: u16,
    pub authentication_handle: Id,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerResourceKind {
    Container,
    Volume,
    Network,
    Image,
    Build,
    PrivateEngine,
    Port,
    Helper,
}

impl DockerResourceKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Container => "container",
            Self::Volume => "volume",
            Self::Network => "network",
            Self::Image => "image",
            Self::Build => "build",
            Self::PrivateEngine => "private-engine",
            Self::Port => "port",
            Self::Helper => "helper",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerResourceHandle {
    pub provider_id: Id,
    pub kind: DockerResourceKind,
    pub resource_id: Id,
    pub owner_id: Id,
    pub creation_nonce: Id,
    pub receipt_digest: Digest,
    pub durability_scope: DockerResourceScope,
    pub durability_disposition: DurabilityDisposition,
    pub observed_at: Timestamp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerFactVerdict {
    Verified,
    Failed,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerObservedDurability {
    Durable,
    Refreshable,
    Replaceable,
    Ephemeral,
    Unverifiable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerDurabilityFact {
    pub scope: DockerResourceScope,
    pub requested_disposition: DurabilityDisposition,
    pub realized_disposition: DockerObservedDurability,
    pub verdict: DockerFactVerdict,
    pub evidence_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerEnforcementProof {
    pub proof_id: Id,
    pub origin: DockerOrigin,
    pub capability: Id,
    pub verdict: DockerFactVerdict,
    pub evidence_digest: Digest,
    pub observed_at: Timestamp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerTransportState {
    Starting,
    Ready,
    Disconnected,
    Closed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerTransportHandle {
    pub transport_id: Id,
    pub container_id: Id,
    pub host_address: String,
    pub host_port: u16,
    pub authentication_handle: Id,
    pub state: DockerTransportState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerCapabilityObservation {
    pub observation_id: Id,
    pub capability: Id,
    pub support: ObservationSupport,
    pub mechanism: Id,
    pub evidence_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerPathFact {
    pub fact_id: Id,
    pub host_path_type: DockerHostPathType,
    pub case_mode: DockerPathCaseMode,
    pub sharing_state: DockerSharingState,
    pub symlink_mode: DockerSymlinkMode,
    pub evidence_digest: Digest,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerHostPathType {
    MacosPosix,
    WindowsDrive,
    WindowsUnc,
    WindowsNamedPipe,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerPathCaseMode {
    Sensitive,
    Insensitive,
    Mixed,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerSharingState {
    Available,
    Unavailable,
    PermissionRequired,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerSymlinkMode {
    Native,
    Restricted,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerNetworkDirection {
    Ingress,
    Egress,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerNetworkFact {
    pub fact_id: Id,
    pub origin: DockerOrigin,
    pub direction: DockerNetworkDirection,
    pub verdict: DockerFactVerdict,
    pub mechanism: Id,
    pub evidence_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerNetworkEnforcementCapabilities {
    pub shared_network_namespace_setup: bool,
    pub namespace_identity_inspection: bool,
    pub atomic_nftables_install: bool,
    pub ipv4: bool,
    pub ipv6: bool,
    pub runtime_event_monitoring: bool,
    pub provider_settings_inspection: bool,
    pub admission_supervisor: bool,
    pub helper_removal_proof: bool,
    pub exec_attach_byte_tunnel: bool,
    pub automatic_ungated_restart_disabled: bool,
    pub checkpoint_restore_regated: bool,
    pub evidence_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "support",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DockerPrivateEngineDiscovery {
    Supported {
        daemon_mode: DockerDaemonMode,
        storage_driver: Id,
        #[serde(deserialize_with = "Option::deserialize")]
        snapshotter: Option<Id>,
        privilege_requirements: DockerRuntimeSecurityIntent,
        mechanism: Id,
        evidence_digest: Digest,
    },
    Unsupported {
        reason: DockerPrivateEngineDiscoveryReason,
        mechanism: Id,
        evidence_digest: Digest,
    },
    Unverifiable {
        reason: DockerPrivateEngineDiscoveryReason,
        mechanism: Id,
        evidence_digest: Digest,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerPrivateEngineDiscoveryReason {
    DaemonModeIncompatible,
    StorageDriverIncompatible,
    SnapshotterIncompatible,
    PrivilegeRequirementUnavailable,
    DiscoveryUnavailable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerCapabilityReport {
    pub report_id: Id,
    pub provider: spacesuit_core::backend::ProviderKind,
    pub provider_contract_version: String,
    pub target_fingerprint: Digest,
    pub observation_set_digest: Digest,
    pub runtime: DockerRuntimeIdentity,
    pub observed_at: Timestamp,
    pub valid_until: Timestamp,
    pub capabilities: Vec<DockerCapabilityObservation>,
    pub path_facts: Vec<DockerPathFact>,
    pub network_facts: Vec<DockerNetworkFact>,
    pub network_enforcement: DockerNetworkEnforcementCapabilities,
    pub private_engine: DockerPrivateEngineDiscovery,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerHostEngineObservation {
    pub requested_access: crate::DockerHostEngineAccess,
    pub authority: DockerObservedHostEngineAuthority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_identity: Option<DockerHostEngineEndpointIdentity>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerEngineAuthorityObservation {
    pub host: DockerHostEngineObservation,
    pub private: DockerObservedPrivateEngineAuthority,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerObservedHostEngineAuthority {
    Denied,
    PolicyMediated,
    HostAdministrative,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerObservedPrivateEngineAuthority {
    Denied,
    EnvironmentPrivate,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerRuntimeSecurityIncompatibility {
    Privileged,
    NoNewPrivileges,
    LinuxCapabilities,
    Seccomp,
    UserNamespace,
    HostNamespace,
    SysPtrace,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeSecurityFact {
    pub requested: DockerRuntimeSecurityIntent,
    #[serde(deserialize_with = "Option::deserialize")]
    pub realized: Option<DockerRuntimeSecurityIntent>,
    pub verdict: DockerFactVerdict,
    pub incompatibilities: Vec<DockerRuntimeSecurityIncompatibility>,
    pub evidence_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerGpuFact {
    pub requested: DockerGpuIntent,
    #[serde(deserialize_with = "Option::deserialize")]
    pub realized: Option<DockerGpuIntent>,
    pub verdict: DockerFactVerdict,
    pub evidence_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerInspectionFacts {
    pub inspection_id: Id,
    pub target_fingerprint: Digest,
    pub plan_fingerprint: Digest,
    pub resources: Vec<DockerResourceHandle>,
    pub engine_authority: DockerEngineAuthorityObservation,
    pub runtime_security: DockerRuntimeSecurityFact,
    pub gpus: Vec<DockerGpuFact>,
    pub durability: Vec<DockerDurabilityFact>,
    pub enforcement_verdict: DockerFactVerdict,
    pub observed_at: Timestamp,
}
