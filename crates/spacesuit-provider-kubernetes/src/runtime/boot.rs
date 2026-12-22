//! Closed-boot observation and install/read-back/compare. Admission contains
//! no reachability probe, mutable-disk command or credential publication.
use super::*;
use crate::network::{
    EngineVersion, NetworkDesiredTarget, NetworkEngineOperation, NetworkEngineRequest,
    NetworkEngineState, PrimaryNetworkFacts, RequestKind,
};
use k8s_openapi::api::core::v1::{PersistentVolumeClaim, Pod};
use kube::{Api, api::ListParams};
use spacesuit_admission_supervisor::{
    AdmissionState, EXECUTABLE, ImageRuntimeFiles, Inspection, MAX_RESPONSE_BYTES, OpenRequest,
    PrepareOpenRequest, PreparedOpen,
};
use spacesuit_core::{
    backend::{RuntimeEffect, RuntimePhaseTiming},
    codex::{
        CodexRuntimeIdentity,
        image::{CodexPackageManifest, CodexRuntimeContract, ImageContract},
    },
    host_control::{
        AdmissionGateState, AdmissionObservation, AdmissionQuiescence, AdmissionSnapshot,
        CurrentAdmissionContext, InstallerDisposition, NetworkNamespaceAdmissionBinding,
        ObservationLoss, WorkloadNetworkAuthority,
    },
    network_control::{
        BaselineContainment, BaselineEgress, BaselineIsolationPlan, BaselineObservationFailure,
        GovernedOrigin, IpAddress, KernelNetworkProgram, KubernetesNetworkObservation,
        KubernetesNetworkRealization, KubernetesNetworkRole, KubernetesNetworkTarget,
        KubernetesPolicyServices, KubernetesProgramDisposition, KubernetesProgramState, NetworkId,
        NetworkPlan, NetworkProvider, OriginClass, OriginQuiesceProof,
        ProvenOriginQuiesceObservation, ProvenQuiesceState, QuiesceAction, QuiesceProof,
        QuiesceProofKind, QuiesceReason, QuiesceRequest, QuiesceState,
        UnverifiedOriginQuiesceObservation, UnverifiedQuiesceState,
    },
    operations::TargetArchitecture,
};
use zeroize::Zeroizing;

fn admission() -> KubernetesError {
    failure(
        KubernetesReason::AdmissionFailed,
        "current boot protection or primary observation is incomplete",
    )
}

fn digest(value: &str) -> Result<Digest, KubernetesError> {
    Digest::try_from(value.to_owned()).map_err(|_| admission())
}

fn evidence_id(kind: &str, value: serde_json::Value) -> Result<Id, KubernetesError> {
    let digest = Digest::of_json(&value).map_err(|_| admission())?;
    Id::new(format!("{kind}-{}", &digest.as_str()[7..39])).map_err(|_| admission())
}

fn primary_identity(physical: &PhysicalObservation) -> Result<Digest, KubernetesError> {
    Digest::of_json(&serde_json::json!({
        "podUid": physical.pod_uid, "containerId": physical.container_id,
        "restartCount": physical.restart_count,
        "admissionNonceDigest": physical.primary.admission_nonce_digest,
    }))
    .map_err(|_| admission())
}

fn service_identity(
    network: &KubernetesNetworkObservation,
    role: &str,
) -> Result<Digest, KubernetesError> {
    let policy = &network.binding.bindings.policy;
    match (network.policy_services, policy) {
        (KubernetesPolicyServices::NotRequired, None) => {}
        (KubernetesPolicyServices::Healthy, Some(binding))
            if network.listener_binding_digest.as_ref()
                == Some(&binding.canonical_digest().map_err(|_| admission())?) => {}
        _ => return Err(admission()),
    }
    // Absence is an observed baseline fact, never an unavailable required service.
    Digest::of_json(
        &serde_json::json!({"role":role,"policyServices":network.policy_services,"binding":policy}),
    )
    .map_err(|_| admission())
}

fn admitted_snapshot(
    plan: &Digest,
    installer_receipt_id: Id,
    topology_digest: Digest,
    physical: &PhysicalObservation,
    verified_at: String,
) -> Result<AdmissionSnapshot, KubernetesError> {
    physical.validate()?;
    if !physical.supports_boot_admission() {
        return Err(admission());
    }
    let network = &physical.network;
    let mut binding = NetworkNamespaceAdmissionBinding {
        binding_id: installer_receipt_id.clone(),
        network_namespace_identity_digest: network
            .binding
            .target
            .network_namespace_identity_digest
            .clone(),
        admission_nonce_digest: physical.primary.admission_nonce_digest.clone(),
        supervisor_identity_digest: physical.primary.supervisor_identity_digest.clone(),
        topology_digest,
        kernel_program_digest: network.program_digest.clone().ok_or_else(admission)?,
        gateway_identity_digest: service_identity(network, "gateway")?,
        resolver_identity_digest: service_identity(network, "resolver")?,
        installer_receipt_id,
        installer_disposition: InstallerDisposition::NamespaceProgramInstalled,
        workload_authority: WorkloadNetworkAuthority {
            net_admin: false,
            net_raw: false,
            bpf: false,
            sys_admin: false,
            host_namespace: false,
            unmediated_devices: false,
            raw_host_engine_endpoint: false,
        },
        gate_state: AdmissionGateState::Open,
        bound_at: verified_at.clone(),
    };
    binding.binding_id = evidence_id("network-binding", serde_json::json!(binding))?;
    let context = CurrentAdmissionContext {
        plan_fingerprint: plan.clone(),
        primary_container_identity_digest: primary_identity(physical)?,
        network_receipt_id: evidence_id(
            "network-receipt",
            serde_json::json!({"binding":binding,"network":network}),
        )?,
        installer_receipt_id: binding.installer_receipt_id.clone(),
        verification_id: evidence_id("network-verification", serde_json::json!(physical))?,
        network_namespace_identity_digest: binding.network_namespace_identity_digest.clone(),
        admission_nonce_digest: binding.admission_nonce_digest.clone(),
        supervisor_identity_digest: binding.supervisor_identity_digest.clone(),
        topology_digest: binding.topology_digest.clone(),
        kernel_program_digest: binding.kernel_program_digest.clone(),
        gateway_identity_digest: binding.gateway_identity_digest.clone(),
        resolver_identity_digest: binding.resolver_identity_digest.clone(),
    };
    Ok(AdmissionSnapshot {
        context,
        binding,
        observation: AdmissionObservation::Healthy,
        verified_at: verified_at.clone(),
        observed_at: verified_at,
        quiescence: None,
    })
}

fn restore_snapshot(
    snapshot: &AdmissionSnapshot,
    previous: &PhysicalObservation,
    current: &PhysicalObservation,
    verified_at: String,
) -> Result<AdmissionSnapshot, KubernetesError> {
    snapshot.validate().map_err(|_| admission())?;
    current.validate()?;
    if !current.supports_boot_admission()
        || !matches!(
            snapshot.observation,
            AdmissionObservation::Healthy | AdmissionObservation::Degraded(_)
        )
        || current.network.binding.engine.namespace_uid
            != previous.network.binding.engine.namespace_uid
        || current.network.binding.target != previous.network.binding.target
        || current.network.binding.bindings != previous.network.binding.bindings
        || current.security != previous.security
        || primary_identity(current)? != snapshot.context.primary_container_identity_digest
        || current.primary.supervisor_identity_digest != snapshot.binding.supervisor_identity_digest
        || current.network.program_state != KubernetesProgramState::Matched
        || current.network.program_digest.as_ref() != Some(&snapshot.binding.kernel_program_digest)
        || service_identity(&current.network, "gateway")?
            != snapshot.binding.gateway_identity_digest
        || service_identity(&current.network, "resolver")?
            != snapshot.binding.resolver_identity_digest
    {
        return Err(admission());
    }
    let mut restored = snapshot.clone();
    restored.observation = AdmissionObservation::Healthy;
    restored.verified_at = verified_at.clone();
    restored.observed_at = verified_at;
    Ok(restored)
}

/// Only the admission owner may call this after installing and reading back the
/// current Hub route. Observation recovery must keep using restore_snapshot.
fn rebind_hub_snapshot(
    snapshot: &AdmissionSnapshot,
    previous: &PhysicalObservation,
    current: &PhysicalObservation,
    rebound: AdmissionSnapshot,
) -> Result<AdmissionSnapshot, KubernetesError> {
    snapshot.validate().map_err(|_| admission())?;
    let old = &previous.network.binding.bindings;
    let new = &current.network.binding.bindings;
    if !matches!(
        snapshot.observation,
        AdmissionObservation::Healthy | AdmissionObservation::Degraded(_)
    ) || old.private_control_ingress.is_empty()
        || old.private_control_ingress == new.private_control_ingress
        || !old.same_authority(new)
        || old.policy != new.policy
        || previous.network.binding.target != current.network.binding.target
        || previous.security != current.security
        || previous.environment_generation != current.environment_generation
        || previous.app_server_process_generation != current.app_server_process_generation
        || previous.primary.app_server_processes != current.primary.app_server_processes
        || previous.runtime_artifact_digest != current.runtime_artifact_digest
        || snapshot.context.plan_fingerprint != rebound.context.plan_fingerprint
        || snapshot.context.primary_container_identity_digest
            != rebound.context.primary_container_identity_digest
        || snapshot.binding.network_namespace_identity_digest
            != rebound.binding.network_namespace_identity_digest
        || snapshot.binding.admission_nonce_digest != rebound.binding.admission_nonce_digest
        || snapshot.binding.supervisor_identity_digest != rebound.binding.supervisor_identity_digest
        || snapshot.binding.gateway_identity_digest != rebound.binding.gateway_identity_digest
        || snapshot.binding.resolver_identity_digest != rebound.binding.resolver_identity_digest
    {
        return Err(admission());
    }
    Ok(rebound)
}

fn admission_observed(
    resources: &KubernetesResourceSet,
    observation: AdmissionObservation,
) -> Result<KubernetesResourceSet, KubernetesError> {
    let Some(mut snapshot) = resources.admission_snapshot().cloned() else {
        return Ok(resources.clone());
    };
    if matches!(
        snapshot.observation,
        AdmissionObservation::Healthy | AdmissionObservation::Degraded(_)
    ) && snapshot.observation != observation
    {
        snapshot.observation = observation;
        snapshot.observed_at = timestamp()?.as_str().to_owned();
    }
    resources.clone().with_admission(Some(snapshot))
}

fn observed_programs(
    observations: impl IntoIterator<Item = Result<KubernetesNetworkObservation, KubernetesError>>,
) -> Result<Option<KubernetesNetworkObservation>, KubernetesError> {
    let mut failure = None::<KubernetesError>;
    for observation in observations {
        let error = match observation {
            Ok(observed) if observed.program_state == KubernetesProgramState::Mismatched => {
                return Ok(Some(observed));
            }
            Ok(observed) if observed.program_state == KubernetesProgramState::Matched => continue,
            Ok(_) => KubernetesError::new(
                KubernetesReason::ApiUnavailable,
                "namespace program observation is unavailable",
            ),
            Err(error) => error,
        };
        if failure.as_ref().is_none_or(|previous| {
            matches!(
                previous.reason,
                KubernetesReason::ApiUnavailable | KubernetesReason::PermissionDenied
            )
        }) {
            failure = Some(error);
        }
    }
    failure.map_or(Ok(None), Err)
}

/// The caller supplies halt evidence only after exact Pod absence and zero
/// compute replicas were independently observed. A process exit is insufficient.
pub(super) fn record_quiescence(
    resources: &KubernetesResourceSet,
    halt_evidence: Option<Digest>,
) -> Result<KubernetesResourceSet, KubernetesError> {
    if !resources.protection_requires_stop() {
        return Ok(resources.clone());
    }
    let resources = admission_observed(resources, AdmissionObservation::Revoked)?;
    let Some(mut snapshot) = resources.admission_snapshot().cloned() else {
        return Ok(resources);
    };
    let now = timestamp()?;
    let request = match &snapshot.quiescence {
        Some(previous) => previous.request.clone(),
        None => QuiesceRequest {
            request_id: NetworkId::new(format!(
                "quiesce-{}",
                &snapshot.binding.admission_nonce_digest.as_str()[7..39]
            ))
            .map_err(|_| admission())?,
            policy_id: resources
                .physical()
                .and_then(|physical| physical.network.binding.bindings.policy.as_ref())
                .map(|policy| policy.policy_id.clone())
                .unwrap_or(
                    NetworkId::new(resources.environment_id().as_str()).map_err(|_| admission())?,
                ),
            reason: QuiesceReason::RealizationMismatch,
            origins: resources.admission_origins(),
            requested_at: now.clone(),
        },
    };
    let cutoff = KernelNetworkProgram::drop_all().map_err(|_| admission())?;
    let cutoff_program_digest = snapshot
        .quiescence
        .as_ref()
        .and_then(|previous| previous.cutoff_program_digest.clone())
        .or_else(|| {
            resources
                .physical()
                .filter(|physical| {
                    let network = &physical.network;
                    network.binding.target.role == KubernetesNetworkRole::Environment
                        && network.binding.target.network_namespace_identity_digest
                            == snapshot.binding.network_namespace_identity_digest
                        && primary_identity(physical).is_ok_and(|identity| {
                            identity == snapshot.context.primary_container_identity_digest
                        })
                        && network.program_state == KubernetesProgramState::Mismatched
                        && network.program_disposition == KubernetesProgramDisposition::DropAll
                        && network.program_digest.as_ref() == Some(cutoff.digest())
                })
                .map(|_| cutoff.digest().clone())
        });
    // Reconfirming the same stopped origin must not replace its durable proof.
    // New evidence still upgrades a previously unverified halt.
    let proof = if let Some(previous) = &snapshot.quiescence
        && (halt_evidence.is_none() || previous.proof.state == QuiesceState::Stopped)
    {
        previous.proof.clone()
    } else {
        let proofs = request
            .origins
            .iter()
            .map(|origin| {
                Ok(match &halt_evidence {
                    Some(evidence) => OriginQuiesceProof::Proven(ProvenOriginQuiesceObservation {
                        origin_id: origin.origin_id.clone(),
                        origin_class: origin.class,
                        requested_action: QuiesceAction::Stop,
                        observed_state: ProvenQuiesceState::Stopped,
                        proof_kind: QuiesceProofKind::ProviderInspection,
                        evidence_id: NetworkId::new(format!("halt-{}", &evidence.as_str()[7..39]))
                            .map_err(|_| admission())?,
                        observed_at: now.clone(),
                    }),
                    None => OriginQuiesceProof::Unverified(UnverifiedOriginQuiesceObservation {
                        origin_id: origin.origin_id.clone(),
                        origin_class: origin.class,
                        requested_action: QuiesceAction::Stop,
                        observed_state: UnverifiedQuiesceState::Unverified,
                        observed_at: now.clone(),
                    }),
                })
            })
            .collect::<Result<Vec<_>, KubernetesError>>()?;
        QuiesceProof::from_observations(&request, proofs, now).map_err(|_| admission())?
    };
    snapshot.observed_at = proof.completed_at.as_str().into();
    snapshot.quiescence = Some(AdmissionQuiescence {
        request,
        proof,
        cutoff_program_digest,
    });
    resources.with_admission(Some(snapshot))
}

fn capabilities(bits: u64) -> Result<Vec<String>, KubernetesError> {
    const ALLOWED: [(u32, &str); 8] = [
        (0, "CHOWN"),
        (1, "DAC_OVERRIDE"),
        (3, "FOWNER"),
        (4, "FSETID"),
        (6, "SETGID"),
        (7, "SETUID"),
        (18, "SYS_CHROOT"),
        (31, "SETFCAP"),
    ];
    if bits & !spacesuit_admission_supervisor::PROTECTED_CAPABILITY_MASK != 0 {
        return Err(admission());
    }
    Ok(ALLOWED
        .into_iter()
        .filter(|(bit, _)| bits & (1u64 << bit) != 0)
        .map(|(_, name)| name.into())
        .collect())
}

pub(super) struct NetworkApplication {
    pub desired: NetworkDesiredTarget,
    engine: PodSelection,
    hello: crate::network::NetworkEngineHello,
    operation_id: Id,
}

pub(super) fn require_matched_network(
    previous: &KubernetesNetworkObservation,
    observed: KubernetesNetworkObservation,
) -> Result<KubernetesNetworkObservation, KubernetesError> {
    if observed.program_state != KubernetesProgramState::Matched
        || observed.program_disposition != KubernetesProgramDisposition::Installed
        || observed.program_digest != previous.program_digest
    {
        return Err(admission());
    }
    Ok(observed)
}

/// Matched read-backs from this one protection observation, never admission
/// authority and never retained on the provider or in resource records.
pub(super) struct MatchedPrograms {
    pub primary: KubernetesNetworkObservation,
    pub policy: Option<KubernetesNetworkObservation>,
}

fn validate_primary(facts: Inspection) -> Result<Inspection, KubernetesError> {
    facts
        .validate_protected_primary()
        .map_err(|_| admission())?;
    Ok(facts)
}

fn parse_boot_facts(
    exit_code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> Result<(Inspection, ImageRuntimeFiles, PrimaryNetworkFacts), KubernetesError> {
    let records = stdout.splitn(4, |byte| *byte == 0).collect::<Vec<_>>();
    if exit_code != Some(0)
        || !stderr.is_empty()
        || records.len() != 3
        || records
            .iter()
            .any(|record| record.is_empty() || record.len() > MAX_RESPONSE_BYTES)
    {
        return Err(admission());
    }
    Ok((
        validate_primary(serde_json::from_slice(records[0]).map_err(|_| admission())?)?,
        serde_json::from_slice(records[1]).map_err(|_| admission())?,
        serde_json::from_slice(records[2]).map_err(|_| admission())?,
    ))
}

pub(super) fn parse_image_runtime(
    resources: &KubernetesResourceSet,
    architecture: TargetArchitecture,
    files: ImageRuntimeFiles,
) -> Result<CodexRuntimeIdentity, KubernetesError> {
    let image =
        ImageContract::parse(files.image.as_bytes(), architecture).map_err(|_| admission())?;
    let runtime = CodexRuntimeContract::parse(files.runtime.as_bytes(), architecture)
        .map_err(|_| admission())?;
    let manifest: CodexPackageManifest =
        serde_json::from_str(&files.manifest).map_err(|_| admission())?;
    if !manifest.matches_runtime(&runtime) || image.release != runtime.release {
        return Err(admission());
    }
    Ok(CodexRuntimeIdentity {
        primary_container_id: resources.primary_ownership().resource_id.clone(),
        installed_path: spacesuit_admission_supervisor::CODEX_EXECUTABLE.into(),
        release: runtime.release,
        architecture: runtime.architecture,
        runtime_digest: runtime.package_digest,
    })
}

impl NetworkApplication {
    fn preparation_for(
        &self,
        operation_id: &Id,
        engine: &PodSelection,
    ) -> Option<&crate::network::NetworkEngineHello> {
        (&self.operation_id == operation_id && &self.engine == engine).then_some(&self.hello)
    }

    fn retained(&self) -> crate::resources::RetainedNetworkTarget {
        crate::resources::RetainedNetworkTarget {
            target: self.desired.target.clone(),
            engine_pod: self.engine.name.clone(),
            engine_uid: self.engine.uid.clone(),
        }
    }
}

impl KubernetesRuntimeProvider {
    pub(super) fn inspect_network_in(
        &self,
        previous: &KubernetesNetworkObservation,
        observation: &crate::transport::ReadObservation<'_>,
    ) -> Result<KubernetesNetworkObservation, KubernetesError> {
        require_matched_network(previous, self.observe_network_in(previous, observation)?)
    }

    fn observe_network(
        &self,
        previous: &KubernetesNetworkObservation,
    ) -> Result<KubernetesNetworkObservation, KubernetesError> {
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        let result = self.observe_network_in(previous, &observation)?;
        observation.finish()?;
        Ok(result)
    }

    fn observe_network_in(
        &self,
        previous: &KubernetesNetworkObservation,
        observation: &crate::transport::ReadObservation<'_>,
    ) -> Result<KubernetesNetworkObservation, KubernetesError> {
        let result = observation.network(&previous.binding.target)?;
        let observed = result.result.observation.ok_or_else(admission)?;
        if observed.binding.target != previous.binding.target
            || observed.binding.bindings != previous.binding.bindings
        {
            return Err(admission());
        }
        Ok(observed)
    }

    pub(super) fn observe_protection(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        self.observe_recovery_protection(resources, None)
            .map(|observation| observation.resources)
    }

    pub(super) fn observe_recovery_protection(
        &self,
        resources: &KubernetesResourceSet,
        request: Option<&AppServerRequest<KubernetesResourceSet>>,
    ) -> Result<RuntimeRecoveryObservation<KubernetesResourceSet>, KubernetesError> {
        let snapshot = resources.admission_snapshot();
        if resources.protection_requires_stop() {
            return Ok(uninspected_recovery(resources.clone()));
        }
        if let Err(error) = self.check(resources) {
            return if error.reason == KubernetesReason::ApiUnavailable {
                admission_observed(
                    resources,
                    AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable),
                )
                .map(uninspected_recovery)
            } else {
                Err(error)
            };
        }
        if resources.physical().is_some() {
            let recorded = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
            let pods: Api<Pod> = Api::namespaced(
                self.client.api.clone(),
                self.deployment.workload_namespace.name.as_str(),
            );
            // Teardown can remove an old namespace's interfaces. Only positive
            // Pod absence/replacement distinguishes that from current-boot drift.
            let retired = match self.client.call(
                "observe admitted Pod identity",
                false,
                pods.get_opt(recorded.name.as_str()),
            ) {
                Ok(None) => true,
                Ok(Some(current)) => current
                    .metadata
                    .uid
                    .as_deref()
                    .is_some_and(|uid| uid != recorded.uid.as_str()),
                Err(_) => false,
            };
            if retired {
                return Err(failure(
                    KubernetesReason::TargetMismatch,
                    "admitted Pod is absent or replaced",
                ));
            }
        }
        let mut matched = Vec::new();
        let unknown = match observed_programs(
            resources
                .physical()
                .map(|physical| &physical.network)
                .into_iter()
                .chain(resources.policy_network())
                .map(|previous| {
                    let observed = self.observe_network(previous)?;
                    if observed.program_state == KubernetesProgramState::Matched {
                        matched.push(observed.clone());
                    }
                    Ok(observed)
                }),
        ) {
            Ok(Some(observed)) => {
                return admission_observed(resources, AdmissionObservation::Revoked)?
                    .with_network_observation(observed)
                    .map(uninspected_recovery);
            }
            Ok(None) => None,
            Err(error)
                if matches!(
                    error.reason,
                    KubernetesReason::ApiUnavailable | KubernetesReason::PermissionDenied
                ) =>
            {
                Some(Ok(ObservationLoss::EngineUnavailable))
            }
            Err(error) => Some(Err(error)),
        };
        let programs = if unknown.is_none() && resources.physical().is_some() {
            let mut matched = matched.into_iter();
            Some(MatchedPrograms {
                primary: matched.next().ok_or_else(admission)?,
                policy: matched.next(),
            })
        } else {
            None
        };
        match self.observe_cleanup_resources_with_programs(resources, programs.as_ref(), request) {
            Ok(observed) if observed.resources.compute_stopped() => Ok(observed),
            Ok(mut observed) => {
                let Some(snapshot) = snapshot else {
                    return Ok(observed);
                };
                let restored = restore_snapshot(
                    snapshot,
                    resources.physical().ok_or_else(admission)?,
                    observed.resources.physical().ok_or_else(admission)?,
                    timestamp()?.as_str().to_owned(),
                )?;
                observed.resources = observed.resources.with_admission(Some(restored))?;
                Ok(observed)
            }
            Err(error) if error.reason == KubernetesReason::ApiUnavailable => {
                let cause = if let Some(cause) = unknown {
                    let cause = cause?;
                    match self.current_primary(
                        resources,
                        spacesuit_core::backend::RuntimeTransportAccess::Retained,
                    ) {
                        Ok(_) => cause,
                        Err(failure) if failure.reason == KubernetesReason::ApiUnavailable => {
                            ObservationLoss::ApiUnavailable
                        }
                        Err(failure) => return Err(failure),
                    }
                } else {
                    ObservationLoss::ApiUnavailable
                };
                admission_observed(resources, AdmissionObservation::Degraded(cause))
                    .map(uninspected_recovery)
            }
            Err(error) => {
                if let Some(cause) = unknown {
                    let cause = cause?;
                    // Prove the retained boot still exists before interpreting
                    // an old target's missing observation as loss of its observer.
                    self.current_primary(
                        resources,
                        spacesuit_core::backend::RuntimeTransportAccess::Retained,
                    )?;
                    return admission_observed(resources, AdmissionObservation::Degraded(cause))
                        .map(uninspected_recovery);
                }
                // An unavailable required listener is observation loss, not
                // permission to restart an unchanged admitted environment.
                if resources.mode() == PrivilegeMode::Strong {
                    self.current_primary(
                        resources,
                        spacesuit_core::backend::RuntimeTransportAccess::Retained,
                    )?;
                    let mut network = resources.physical().ok_or_else(admission)?.network.clone();
                    match self.observe_policy(resources, &mut network) {
                        Ok(()) if network.policy_services != KubernetesPolicyServices::Healthy => {
                            return admission_observed(
                                resources,
                                AdmissionObservation::Degraded(
                                    ObservationLoss::PolicyServicesUnavailable,
                                ),
                            )
                            .map(uninspected_recovery);
                        }
                        Err(loss) if loss.reason == KubernetesReason::ApiUnavailable => {
                            return admission_observed(
                                resources,
                                AdmissionObservation::Degraded(
                                    ObservationLoss::PolicyServicesUnavailable,
                                ),
                            )
                            .map(uninspected_recovery);
                        }
                        _ => {}
                    }
                }
                Err(error)
            }
        }
    }

    pub(super) fn prepare_network(
        &self,
        effect: &RuntimeEffect<'_>,
        mut desired: NetworkDesiredTarget,
        prepared: Option<&NetworkApplication>,
    ) -> Result<NetworkApplication, KubernetesError> {
        let engine = self
            .client
            .network_engine_on_node(&self.deployment, &desired.target.node_name)?;
        let hello = match prepared
            .and_then(|application| application.preparation_for(&effect.operation_id, &engine))
        {
            Some(hello) => hello.clone(),
            None => self
                .client
                .network_engine_hello(&self.deployment, &engine)?,
        };
        desired.expected_program_digest = desired
            .program(&hello.engine, &self.deployment.network)?
            .digest()
            .clone();
        if desired.target.role == KubernetesNetworkRole::Policy {
            desired
                .bindings
                .policy
                .as_mut()
                .ok_or_else(admission)?
                .baseline_program_digest = desired.expected_program_digest.clone();
        }
        desired.compile(&hello.engine, &self.deployment.network)?;
        Ok(NetworkApplication {
            desired,
            engine,
            hello,
            operation_id: effect.operation_id.clone(),
        })
    }

    pub(super) fn apply_network(
        &self,
        application: NetworkApplication,
    ) -> Result<(KubernetesNetworkObservation, Id, Digest), KubernetesError> {
        let topology = match &application.desired.plan {
            NetworkPlan::Restricted(plans) => {
                plans.policy.topology_digest().map_err(|_| admission())?
            }
            NetworkPlan::BaselineIsolation(_) => Digest::of_json(&serde_json::json!({
                "plan": application.desired.plan, "bindings": application.desired.bindings,
            }))
            .map_err(|_| admission())?,
        };
        let result = self.client.network_engine_request(
            &self.deployment,
            &application.engine,
            &application.hello.executable_digest,
            |hello| {
                if hello != &application.hello {
                    return Err(admission());
                }
                Ok(NetworkEngineRequest {
                    schema_version: EngineVersion::V1,
                    kind: RequestKind::Request,
                    request_id: application.operation_id,
                    runtime_id: self.deployment.runtime_id.clone(),
                    workload_namespace_uid: self.deployment.workload_namespace.uid.clone(),
                    engine: hello.engine.clone(),
                    operation: NetworkEngineOperation::Apply,
                    desired: Some(application.desired),
                    quiesced: None,
                    target: None,
                })
            },
        )?;
        if result.result.state != NetworkEngineState::Installed {
            return Err(admission());
        }
        let receipt = evidence_id("namespace-install", serde_json::json!(result))?;
        Ok((
            result.result.observation.ok_or_else(admission)?,
            receipt,
            topology,
        ))
    }

    pub(super) fn retire_network(
        &self,
        resources: &KubernetesResourceSet,
        pod: &ResourceHandle,
    ) -> Result<(), KubernetesError> {
        let network = if pod.scope == ResourceScope::PolicyPod {
            resources.policy_network()
        } else {
            resources.physical().map(|physical| &physical.network)
        };
        let retained = resources
            .network_targets()
            .iter()
            .find(|retained| retained.target.pod_uid == pod.uid.as_str());
        let Some(target) = retained
            .map(|retained| &retained.target)
            .or_else(|| network.map(|network| &network.binding.target))
        else {
            return Ok(());
        };
        let pods: Api<Pod> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let current = self.client.call(
            "confirm previous network target termination",
            false,
            pods.get_opt(pod.name.as_str()),
        )?;
        let proof = match current {
            None => serde_json::json!({"absentPodUid":pod.uid}),
            Some(current) if current.metadata.uid.as_deref() != Some(pod.uid.as_str()) => {
                serde_json::json!({"absentPodUid":pod.uid,"replacementUid":current.metadata.uid})
            }
            Some(current) => {
                let container = match target.role {
                    KubernetesNetworkRole::Environment => "environment",
                    KubernetesNetworkRole::Policy => "policy",
                };
                let status = current
                    .status
                    .as_ref()
                    .and_then(|status| status.container_statuses.as_ref())
                    .and_then(|statuses| statuses.iter().find(|status| status.name == container))
                    .ok_or_else(admission)?;
                let previous_id = target.container_id.as_ref().ok_or_else(admission)?;
                let terminated = status
                    .state
                    .as_ref()
                    .and_then(|state| state.terminated.as_ref())
                    .into_iter()
                    .chain(
                        status
                            .last_state
                            .as_ref()
                            .and_then(|state| state.terminated.as_ref()),
                    )
                    .find(|termination| {
                        termination.container_id.as_ref() == Some(previous_id)
                            && termination.finished_at.is_some()
                    })
                    .ok_or_else(|| {
                        failure(
                            KubernetesReason::FencingRequired,
                            "previous container termination is not confirmed",
                        )
                    })?;
                serde_json::json!({"podUid":pod.uid,"terminatedContainerId":previous_id,"finishedAt":terminated.finished_at})
            }
        };
        let engine = match self
            .client
            .network_engine_on_node(&self.deployment, &target.node_name)
        {
            Ok(engine) => engine,
            Err(error) => {
                if let Some(retained) = retained {
                    let engines: Api<Pod> = Api::namespaced(
                        self.client.api.clone(),
                        self.deployment.network_engine.namespace.name.as_str(),
                    );
                    let previous = self.client.call(
                        "confirm previous engine termination",
                        false,
                        engines.get_opt(retained.engine_pod.as_str()),
                    )?;
                    if previous.as_ref().is_none_or(|pod| {
                        pod.metadata.uid.as_deref() != Some(retained.engine_uid.as_str())
                    }) {
                        // Both exact old Pods are gone. Kernel namespace pins
                        // held by the former engine cannot survive that process.
                        return Ok(());
                    }
                }
                return Err(error);
            }
        };
        let executable = self
            .client
            .network_engine_executable(&self.deployment, &engine)?;
        let evidence = Digest::of_json(
            &serde_json::json!({"namespace":pod.namespace_uid,"termination":proof}),
        )
        .map_err(|_| admission())?;
        let result = self.client.network_engine_request(
            &self.deployment,
            &engine,
            &executable,
            |hello| {
                Ok(NetworkEngineRequest {
                    schema_version: EngineVersion::V1,
                    kind: RequestKind::Request,
                    request_id: Id::new(format!("stop-{}", &evidence.as_str()[7..39]))
                        .map_err(|_| admission())?,
                    runtime_id: self.deployment.runtime_id.clone(),
                    workload_namespace_uid: self.deployment.workload_namespace.uid.clone(),
                    engine: hello.engine.clone(),
                    operation: NetworkEngineOperation::Remove,
                    desired: None,
                    target: None,
                    quiesced: Some(crate::network::QuiescedNetworkTarget {
                        target: target.clone(),
                        termination_evidence_digest: evidence,
                        termination: crate::network::NetworkTermination::Confirmed,
                    }),
                })
            },
        )?;
        if matches!(
            result.result.state,
            NetworkEngineState::Removed | NetworkEngineState::Absent
        ) {
            Ok(())
        } else {
            Err(admission())
        }
    }

    fn fixed<T: serde::de::DeserializeOwned>(
        &self,
        selected: &PodSelection,
        action: &str,
    ) -> Result<T, KubernetesError> {
        let result = self.captured(
            selected,
            &[EXECUTABLE.into(), action.into()],
            Zeroizing::new(Vec::new()),
            16 * 1024,
            Duration::from_secs(5),
        )?;
        if result.exit_code != Some(0) || !result.stderr.is_empty() {
            return Err(admission());
        }
        serde_json::from_slice(&result.stdout).map_err(|_| admission())
    }

    pub(super) fn supervisor(
        &self,
        selected: &PodSelection,
    ) -> Result<Inspection, KubernetesError> {
        validate_primary(self.fixed(selected, "inspect-primary")?)
    }

    pub(super) fn supervisor_in(
        &self,
        selected: &PodSelection,
        observation: &crate::transport::ReadObservation<'_>,
    ) -> Result<Inspection, KubernetesError> {
        let output = observation.primary_after_selection(selected)?;
        if output.exit_code != Some(0) || !output.stderr.is_empty() {
            return Err(admission());
        }
        validate_primary(serde_json::from_slice(&output.stdout).map_err(|_| admission())?)
    }

    fn boot_facts(
        &self,
        selected: &PodSelection,
    ) -> Result<(Inspection, ImageRuntimeFiles, PrimaryNetworkFacts), KubernetesError> {
        let output = self.captured(
            selected,
            &[EXECUTABLE.into(), "inspect-boot".into()],
            Zeroizing::default(),
            3 * MAX_RESPONSE_BYTES + 2,
            Duration::from_secs(5),
        )?;
        parse_boot_facts(output.exit_code, &output.stdout, &output.stderr)
    }

    pub(super) fn target_facts(
        &self,
        resources: &KubernetesResourceSet,
        selected: &PodSelection,
        primary: &Inspection,
        facts: PrimaryNetworkFacts,
    ) -> Result<KubernetesNetworkTarget, KubernetesError> {
        let api: Api<Pod> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let pod = self.client.call(
            "read exact boot configuration",
            false,
            api.get(selected.name.as_str()),
        )?;
        handle(resources, ResourceKind::Pod, ResourceScope::Compute)?
            .observe(&self.deployment, &pod.metadata)?;
        let spec = pod.spec.as_ref().ok_or_else(admission)?;
        let security = spec
            .containers
            .first()
            .and_then(|container| container.security_context.as_ref())
            .ok_or_else(admission)?;
        if spec.containers.len() != 1
            || spec.host_users != Some(false)
            || spec.host_network.unwrap_or(false)
            || spec.host_pid.unwrap_or(false)
            || spec.host_ipc.unwrap_or(false)
            || spec.automount_service_account_token != Some(false)
            || spec.containers[0].image.as_deref() != Some(resources.image().as_str())
            || spec.containers[0].command.as_deref() != Some(&[EXECUTABLE.into(), "serve".into()])
            || security.run_as_user != Some(1000)
            || security.run_as_group != Some(1000)
            || security.read_only_root_filesystem != Some(true)
            || security.privileged.unwrap_or(false)
            || security.seccomp_profile.as_ref().is_none_or(|profile| {
                profile.type_ != "Localhost"
                    || profile.localhost_profile.as_deref()
                        != Some(
                            self.deployment
                                .default_runtime
                                .seccomp
                                .profile_name
                                .as_str(),
                        )
            })
        {
            return Err(admission());
        }
        if resources.mode() == PrivilegeMode::Strong
            && (!primary.security.no_new_privileges
                || primary.security.effective_capabilities != 0
                || primary.security.permitted_capabilities != 0
                || primary.security.bounding_capabilities != 0
                || security.allow_privilege_escalation != Some(false)
                || security.capabilities.as_ref().is_none_or(|caps| {
                    caps.drop.as_deref() != Some(&["ALL".into()])
                        || caps.add.as_ref().is_some_and(|add| !add.is_empty())
                }))
        {
            return Err(admission());
        }
        let addresses = pod
            .status
            .and_then(|status| status.pod_ips)
            .ok_or_else(admission)?
            .into_iter()
            .map(|ip| {
                let family = if ip.ip.contains(':') { "ipv6" } else { "ipv4" };
                IpAddress::parse(family, &ip.ip).map_err(|_| admission())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (namespace, interfaces) = facts.bind(&selected.node_name, &addresses)?;
        Ok(KubernetesNetworkTarget {
            runtime_id: NetworkId::new(self.deployment.runtime_id.as_str())
                .map_err(|_| admission())?,
            workload_namespace_uid: self.deployment.workload_namespace.uid.as_str().into(),
            node_name: selected.node_name.clone(),
            pod_uid: selected.uid.as_str().into(),
            container_id: Some(selected.container_id.clone()),
            restart_count: Some(selected.restart_count as u32),
            admission_nonce_digest: Some(digest(&primary.admission_nonce_digest)?),
            supervisor_identity_digest: Some(digest(&primary.supervisor_identity_digest)?),
            network_namespace_identity_digest: namespace,
            interface_inventory_digest: interfaces,
            pod_addresses: addresses,
            role: KubernetesNetworkRole::Environment,
            environment_id: NetworkId::new(resources.environment_id().as_str())
                .map_err(|_| admission())?,
        })
    }

    pub(super) fn baseline_desired(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
        target: KubernetesNetworkTarget,
    ) -> Result<NetworkDesiredTarget, KubernetesError> {
        let ingress = resources
            .private_control_ingress()
            .filter(|_| target.role == KubernetesNetworkRole::Environment)
            .cloned()
            .into_iter()
            .collect();
        let bindings = if resources.private_control_ingress().is_some()
            && target.role == KubernetesNetworkRole::Environment
        {
            self.client.hub_ingress(&self.deployment)?
        } else {
            Vec::new()
        };
        let deployment = &self.deployment;
        let origin =
            NetworkId::new(resources.environment_id().as_str()).map_err(|_| admission())?;
        let plan = NetworkPlan::BaselineIsolation(Box::new(BaselineIsolationPlan {
            policy_id: origin.clone(),
            provider: NetworkProvider::KubernetesHosting,
            workload_namespace_uid: deployment.workload_namespace.uid.as_str().into(),
            system_namespace_uid: deployment.system_namespace.uid.as_str().into(),
            engine_namespace_uid: deployment.network_engine.namespace.uid.as_str().into(),
            origins: vec![GovernedOrigin {
                origin_id: origin.clone(),
                class: OriginClass::PrimaryRuntime,
                provider: NetworkProvider::KubernetesHosting,
                ownership_id: origin.clone(),
                control_handle: origin,
            }],
            protected_addresses: deployment
                .network
                .api_endpoint_ips
                .iter()
                .chain(&deployment.network.metadata_ips)
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            protected_cidrs: deployment
                .network
                .pod_cidrs
                .iter()
                .chain(&deployment.network.service_cidrs)
                .chain(&deployment.network.node_infrastructure_cidrs)
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            selected_dns_addresses: deployment.network.dns_service_ips.clone(),
            private_control_ingress: ingress,
            effective_policy_digest: effect.plan.fingerprint().clone(),
            interface_inventory_digest: target.interface_inventory_digest.clone(),
            default_egress: BaselineEgress::AllowExceptProtectedTargets,
            containment_claim: BaselineContainment::None,
            observation_failure: BaselineObservationFailure::BlockNewAdmissionPreserveHealthyWork,
        }));
        Ok(NetworkDesiredTarget {
            target,
            plan_fingerprint: effect.plan.fingerprint().clone(),
            plan,
            bindings: KubernetesNetworkRealization {
                private_control_ingress: bindings,
                policy: None,
                policy_peer: None,
            },
            expected_program_digest: Digest::of_bytes(&[]),
        })
    }

    fn storage(
        &self,
        resources: &KubernetesResourceSet,
        selected: &PodSelection,
    ) -> Result<Vec<StorageObservation>, KubernetesError> {
        let namespace = self.deployment.workload_namespace.name.as_str();
        let pods: Api<Pod> = Api::namespaced(self.client.api.clone(), namespace);
        let claims: Api<PersistentVolumeClaim> =
            Api::namespaced(self.client.api.clone(), namespace);
        let all = self.client.call(
            "observe environment claim writers",
            false,
            pods.list(&ListParams::default()),
        )?;
        let mut observed = Vec::new();
        for handle in resources
            .handles()
            .iter()
            .filter(|handle| handle.kind == ResourceKind::PersistentVolumeClaim)
        {
            let claim = self.client.call(
                "observe exact environment storage",
                false,
                claims.get(handle.name.as_str()),
            )?;
            handle.observe(&self.deployment, &claim.metadata)?;
            let spec = claim.spec.as_ref().ok_or_else(admission)?;
            if claim.metadata.deletion_timestamp.is_some()
                || claim
                    .status
                    .as_ref()
                    .and_then(|status| status.phase.as_deref())
                    != Some("Bound")
                || spec.storage_class_name.as_deref()
                    != Some(self.deployment.storage.class_name.as_str())
                || spec.access_modes.as_deref() != Some(&["ReadWriteOnce".into()])
            {
                return Err(failure(
                    KubernetesReason::StorageUnavailable,
                    "selected environment claim is not bound and exclusive",
                ));
            }
            let writers: Vec<_> = all
                .items
                .iter()
                .filter(|pod| {
                    pod.spec
                        .as_ref()
                        .and_then(|spec| spec.volumes.as_ref())
                        .is_some_and(|volumes| {
                            volumes.iter().any(|volume| {
                                volume
                                    .persistent_volume_claim
                                    .as_ref()
                                    .is_some_and(|binding| {
                                        binding.claim_name == handle.name.as_str()
                                    })
                            })
                        })
                })
                .filter(|pod| {
                    !pod.status.as_ref().is_some_and(|status| {
                        matches!(status.phase.as_deref(), Some("Failed" | "Succeeded"))
                    })
                })
                .collect();
            if writers.len() != 1
                || writers[0].metadata.uid.as_deref() != Some(selected.uid.as_str())
            {
                return Err(failure(
                    KubernetesReason::FencingRequired,
                    "environment claim has an unknown or additional writer",
                ));
            }
            observed.push(StorageObservation {
                scope: handle.scope,
                claim_uid: handle.uid.clone(),
                volume_name: spec.volume_name.clone().ok_or_else(admission)?,
                state: StorageState::Bound,
                filesystem: StorageFilesystem::OtherQualified,
                qualification_digest: self.deployment.default_runtime.qualification_digest.clone(),
                idmapped_mount: true,
                writer_state: StorageWriterState::Exclusive,
            });
        }
        Ok(observed)
    }

    pub(super) fn physical(
        &self,
        resources: &KubernetesResourceSet,
        selected: &PodSelection,
        primary: Inspection,
        runtime: &CodexRuntimeIdentity,
        network: KubernetesNetworkObservation,
    ) -> Result<PhysicalObservation, KubernetesError> {
        let now = timestamp()?;
        let security = PrimarySecurityObservation {
            mode: resources.mode(),
            uid: primary.security.uid,
            gid: primary.security.gid,
            host_users: !primary.security.root_is_mapped,
            agent_elevation: !primary.security.no_new_privileges,
            no_new_privileges: primary.security.no_new_privileges,
            effective_capabilities: capabilities(primary.security.effective_capabilities)?,
            permitted_capabilities: capabilities(primary.security.permitted_capabilities)?,
            bounding_capabilities: capabilities(primary.security.bounding_capabilities)?,
            qualification_digest: self.deployment.default_runtime.qualification_digest.clone(),
            sandbox_profile_digest: self
                .deployment
                .default_runtime
                .seccomp
                .profile_digest
                .clone(),
        };
        security.validate()?;
        let observation = PhysicalObservation {
            pod_uid: selected.uid.clone(),
            container_id: selected.container_id.clone(),
            node_name: selected.node_name.clone(),
            restart_count: selected.restart_count as u32,
            image_digest: ImagePin::new(resources.image().as_str())?,
            runtime_artifact_digest: runtime.runtime_digest.clone(),
            session: resources.environment_instance_id().clone(),
            environment_generation: handle(resources, ResourceKind::Pod, ResourceScope::Compute)?
                .owner
                .generation
                .unwrap_or(1),
            app_server_process_generation: primary
                .process_generation
                .try_into()
                .map_err(|_| admission())?,
            primary: PrimaryProcessObservation {
                schema_version: PrimaryObservationVersion::V1,
                kind: PrimaryObservationKind::PrimaryProcessObservation,
                pod_uid: selected.uid.clone(),
                container_id: selected.container_id.clone(),
                admission_nonce_digest: digest(&primary.admission_nonce_digest)?,
                supervisor_identity_digest: digest(&primary.supervisor_identity_digest)?,
                complete: primary.complete,
                observed_at: now.clone(),
                app_server_processes: primary
                    .app_server_processes
                    .into_iter()
                    .map(|process| {
                        Ok(PrimaryProcess {
                            pid: u64::from(process.pid),
                            start_time_ticks: process.start_time_ticks,
                            runtime_artifact_digest: digest(&process.runtime_artifact_digest)?,
                        })
                    })
                    .collect::<Result<_, KubernetesError>>()?,
            },
            storage: self.storage(resources, selected)?,
            network,
            termination: TerminationState::Running,
            observed_at: now,
            security,
        };
        observation.validate()?;
        Ok(observation)
    }

    pub(super) fn admit(
        &self,
        effect: &RuntimeEffect<'_>,
        mut resources: KubernetesResourceSet,
        previous: Option<&KubernetesResourceSet>,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        let mut timing =
            RuntimePhaseTiming::new(&effect.operation_id, "kubernetes.boot-observation");
        let selected = self.selected(&resources)?;
        let (primary, image, facts) = self.boot_facts(&selected)?;
        let opens_boot = primary.state == AdmissionState::Closed;
        let mut runtime = parse_image_runtime(&resources, self.deployment.architecture(), image)?;
        if let Some(digest) = resources.runtime_artifact_digest() {
            runtime.runtime_digest = digest.clone();
        }
        let staged = effect.staged_runtime.filter(|package| {
            resources.mode() == PrivilegeMode::Strong
                && runtime.runtime_digest != package.release.package_digest
                && (primary.state == AdmissionState::Closed
                    || primary.app_server_processes.first().is_some_and(|process| {
                        process.runtime_artifact_digest == package.release.package_digest.as_str()
                    }))
        });
        if let Some(package) = staged {
            if !package.release.valid()
                || package.current.runtime_digest != runtime.runtime_digest
                || package.release.architecture != runtime.architecture
            {
                return Err(admission());
            }
            runtime.runtime_digest = package.release.package_digest.clone();
            runtime.release = package.release.release.clone();
        }
        let staged = staged.filter(|_| primary.state == AdmissionState::Closed);
        let target = self.target_facts(&resources, &selected, &primary, facts)?;
        if let Some(previous) = previous {
            let old = previous
                .network_targets()
                .iter()
                .find(|retained| retained.target.role == KubernetesNetworkRole::Environment)
                .map(|retained| &retained.target)
                .or_else(|| {
                    previous
                        .physical()
                        .map(|physical| &physical.network.binding.target)
                });
            if old.is_some_and(|old| old != &target) {
                self.retire_network(
                    previous,
                    handle(previous, ResourceKind::Pod, ResourceScope::Compute)?,
                )?;
            }
            if resources.mode() == PrivilegeMode::Strong {
                resources = self.reconcile_policy_boot(previous, resources, &target)?;
            }
        }
        let (resources, network, installer_receipt, topology) = if resources.mode()
            == PrivilegeMode::Strong
        {
            timing.next("kubernetes.strong-policy-prepare");
            let policy = self.prepare_policy(effect, &resources, target.clone())?;
            timing.next("kubernetes.network-compile");
            let binding = policy
                .application
                .desired
                .bindings
                .policy
                .clone()
                .ok_or_else(admission)?;
            let plans = spacesuit_core::network_control::compile_kubernetes_network_control(
                policy.configuration.input.clone(),
                target.interface_inventory_digest.clone(),
                resources
                    .private_control_ingress()
                    .cloned()
                    .into_iter()
                    .collect(),
                binding.clone(),
            )
            .map_err(|_| admission())?;
            let private_control_ingress = if resources.private_control_ingress().is_some() {
                self.client.hub_ingress(&self.deployment)?
            } else {
                Vec::new()
            };
            let desired = NetworkDesiredTarget {
                target,
                plan_fingerprint: effect.plan.fingerprint().clone(),
                plan: NetworkPlan::Restricted(Box::new(plans.clone())),
                bindings: KubernetesNetworkRealization {
                    private_control_ingress,
                    policy: Some(binding),
                    policy_peer: None,
                },
                expected_program_digest: Digest::of_bytes(&[]),
            };
            // The primary install and policy baseline/listener startup share
            // no mutable state. Join both exact results before opening work.
            let primary_application =
                self.prepare_network(effect, desired, Some(&policy.application))?;
            let resources = resources.with_network_targets(vec![
                primary_application.retained(),
                policy.application.retained(),
            ])?;
            self.record_progress(effect, &resources)?;
            timing.next("kubernetes.network-admission");
            let (policy_result, primary_result) = std::thread::scope(|scope| {
                let primary_job = scope.spawn(|| {
                    let _timing =
                        RuntimePhaseTiming::new(&effect.operation_id, "kubernetes.primary-network");
                    self.apply_network(primary_application)
                });
                let policy_result = {
                    let _timing = RuntimePhaseTiming::new(
                        &effect.operation_id,
                        "kubernetes.policy-network-readiness",
                    );
                    self.apply_network(policy.application)
                        .and_then(|(baseline, _, _)| {
                            self.activate_policy(&resources, &policy.selected, &plans, &baseline)?;
                            Ok(baseline)
                        })
                };
                let primary_result = primary_job
                    .join()
                    .map_err(|_| admission())
                    .and_then(|result| result);
                (policy_result, primary_result)
            });
            let resources = resources.with_policy_network(policy_result?)?;
            let (network, installer_receipt, topology) = primary_result?;
            (resources, network, installer_receipt, topology)
        } else {
            timing.next("kubernetes.network-compile");
            let desired = self.baseline_desired(effect, &resources, target)?;
            let application = self.prepare_network(effect, desired, None)?;
            let resources = resources.with_network_targets(vec![application.retained()])?;
            self.record_progress(effect, &resources)?;
            timing.next("kubernetes.primary-network");
            let (network, installer_receipt, topology) = self.apply_network(application)?;
            (resources, network, installer_receipt, topology)
        };
        let prepared = if opens_boot {
            timing.next("kubernetes.boot-prepare");
            let prepare = PrepareOpenRequest {
                admission_nonce_digest: primary.admission_nonce_digest.clone(),
                runtime_artifact_digest: runtime.runtime_digest.to_string(),
                process_generation: effect.process_generation,
                staged_package: staged.map(|package| {
                    spacesuit_admission_supervisor::StagedPackage {
                        digest: package.release.package_digest.to_string(),
                        release: package.release.release.clone(),
                        architecture: match package.release.architecture {
                            TargetArchitecture::Amd64 => {
                                spacesuit_admission_supervisor::PackageArchitecture::Amd64
                            }
                            TargetArchitecture::Arm64 => {
                                spacesuit_admission_supervisor::PackageArchitecture::Arm64
                            }
                        },
                    }
                }),
            };
            prepare.validate().map_err(|_| admission())?;
            let result = self.captured(
                &selected,
                &[EXECUTABLE.into(), "prepare-open".into()],
                Zeroizing::new(serde_json::to_vec(&prepare).map_err(|_| admission())?),
                1024,
                Duration::from_secs(if staged.is_some() { 120 } else { 8 }),
            )?;
            let stdout = Zeroizing::new(result.stdout);
            let stderr = Zeroizing::new(result.stderr);
            if result.exit_code != Some(0) || !stderr.is_empty() {
                return Err(admission());
            }
            let prepared: PreparedOpen =
                serde_json::from_slice(&stdout).map_err(|_| admission())?;
            if !spacesuit_admission_supervisor::valid_digest(&prepared.admission_attempt_token) {
                return Err(admission());
            }
            Some(prepared)
        } else {
            None
        };
        // New admission reads actual current programs only after preparation.
        // This scope cannot survive into Open or supply authority from status.
        timing.next("kubernetes.protection-readback");
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        let network = if resources.mode() == PrivilegeMode::Strong {
            // Both reads validate the same exact bindings independently. Join
            // their current evidence within this one prepared admission attempt.
            let mut policy = network.clone();
            let mut primary = std::thread::scope(|scope| {
                let primary = scope.spawn(|| self.inspect_network_in(&network, &observation));
                let policy_result =
                    self.observe_policy_in(&resources, &mut policy, &observation, None);
                let primary_result = primary.join().map_err(|_| admission())?;
                policy_result?;
                primary_result
            })?;
            if policy.policy_services != KubernetesPolicyServices::Healthy {
                return Err(failure(
                    KubernetesReason::AdmissionFailed,
                    "current policy services are unavailable or unverifiable",
                ));
            }
            primary.policy_services = policy.policy_services;
            primary.listener_binding_digest = policy.listener_binding_digest;
            primary
        } else {
            self.inspect_network_in(&network, &observation)?
        };
        observation.check_pod(&selected)?;
        observation.finish()?;
        timing.next("kubernetes.preopen-checks");
        if resources.private_control_ingress().is_some()
            && self.client.hub_ingress(&self.deployment)?
                != network.binding.bindings.private_control_ingress
        {
            return Err(admission());
        }
        // Recheck exact Namespace, Pod and storage ownership before this one
        // boot-bound release. A preceding API/engine failure never opens it.
        self.storage(&resources, &selected)?;
        self.client.check_pod(&self.deployment, &selected)?;
        if resources.mode() == PrivilegeMode::Strong {
            self.verify_strong_requirements(&resources, &selected)?;
        }
        timing.next("kubernetes.boot-open");
        if primary.state == AdmissionState::Open {
            if primary.process_generation == 0 && !primary.app_server_processes.is_empty()
                || primary.process_generation > 0
                    && (primary.app_server_processes.len() != 1
                        || primary.app_server_processes[0].runtime_artifact_digest
                            != runtime.runtime_digest.as_str())
            {
                return Err(admission());
            }
        } else {
            let open = OpenRequest {
                admission_nonce_digest: primary.admission_nonce_digest.clone(),
                runtime_artifact_digest: runtime.runtime_digest.to_string(),
                process_generation: effect.process_generation,
                admission_attempt_token: prepared.ok_or_else(admission)?.admission_attempt_token,
            };
            let result = self.captured(
                &selected,
                &[EXECUTABLE.into(), "open".into()],
                Zeroizing::new(serde_json::to_vec(&open).map_err(|_| admission())?),
                1024,
                Duration::from_secs(8),
            )?;
            if result.exit_code != Some(0) {
                return Err(failure(
                    KubernetesReason::AdmissionFailed,
                    "protected boot refused the prepared admission attempt",
                ));
            }
        }
        timing.next("kubernetes.boot-admitted");
        // Open records admission without starting services. Shared publication
        // precedes the first StartRuntime; incomplete inspection is still unknown.
        let current = self.supervisor(&selected)?;
        if current.admission_nonce_digest != primary.admission_nonce_digest
            || current.supervisor_identity_digest != primary.supervisor_identity_digest
            || !current.complete
            || current.state != AdmissionState::Open
            || opens_boot
                && (current.process_generation != 0 || !current.app_server_processes.is_empty())
            || !opens_boot
                && current.process_generation > 0
                && current.app_server_processes.len() != 1
        {
            return Err(failure(
                KubernetesReason::AdmissionFailed,
                "protected boot did not confirm the exact admitted identity and process state",
            ));
        }
        let primary = current;
        timing.next("kubernetes.boot-directories");
        // /run is per-boot tmpfs. The image's Radio transfer directories must
        // exist again before shared runtime inspection and session setup.
        let initialized = self.captured(
            &selected,
            &[
                "/bin/sh".into(),
                "-c".into(),
                "set -eu; install -d -m 0700 /run/spacesuit/radio/inbox /run/spacesuit/radio/outbox; chmod 00700 /run/spacesuit/radio/inbox /run/spacesuit/radio/outbox".into(),
            ],
            Zeroizing::new(Vec::new()),
            1024,
            Duration::from_secs(5),
        )?;
        if initialized.exit_code != Some(0) {
            return Err(admission());
        }
        timing.next("kubernetes.admission-observation");
        let physical = self.physical(&resources, &selected, primary, &runtime, network)?;
        self.client.check_pod(&self.deployment, &selected)?;
        let verified_at = timestamp()?.as_str().to_owned();
        let admission = if opens_boot {
            Some(admitted_snapshot(
                effect.plan.fingerprint(),
                installer_receipt,
                topology,
                &physical,
                verified_at,
            )?)
        } else {
            previous.and_then(|previous| {
                let snapshot = previous.admission_snapshot()?;
                if &snapshot.context.plan_fingerprint != effect.plan.fingerprint() {
                    return None;
                }
                let prior = previous.physical()?;
                if prior.network.binding.bindings.private_control_ingress
                    != physical.network.binding.bindings.private_control_ingress
                {
                    // The install, program read-back and live Hub identity checks
                    // above prove a new binding on the same already-open boot.
                    let rebound = admitted_snapshot(
                        effect.plan.fingerprint(),
                        installer_receipt,
                        topology,
                        &physical,
                        verified_at,
                    )
                    .ok()?;
                    rebind_hub_snapshot(snapshot, prior, &physical, rebound).ok()
                } else {
                    restore_snapshot(snapshot, prior, &physical, verified_at).ok()
                }
            })
        };
        resources
            .observed(KubernetesProviderResponseExtension {
                kind: ProviderResponseKind::KubernetesResponse,
                runtime_id: self.deployment.runtime_id.clone(),
                namespace: self.deployment.workload_namespace.clone(),
                observation: ObservationState::Present,
                resources: resources.handles().to_vec(),
                application_ready: physical.supports_readiness(),
                reason: None,
                physical: Some(physical),
                deletions: Vec::new(),
            })?
            .with_admission(admission)
    }
}

#[cfg(test)]
pub(super) mod admission_tests {
    use super::*;
    use spacesuit_core::{
        backend::ContainerImage, environment::EnvironmentInstanceId, host_control::EnforcementState,
    };

    const ADMITTED: &str = "2026-10-10T12:00:01Z";
    const RESTORED: &str = "2026-10-10T12:00:10Z";

    #[test]
    fn boot_facts_require_three_independently_bounded_complete_records() {
        let identity = spacesuit_admission_supervisor::digest(b"boot-facts");
        let records = [
            serde_json::to_vec(&serde_json::json!({
                "admissionNonceDigest": identity, "supervisorIdentityDigest": identity,
                "state": "closed", "complete": true, "appServerProcesses": [],
                "processGeneration": 0, "security": {
                    "uid": 1000, "gid": 1000, "rootIsMapped": true,
                    "noNewPrivileges": true, "seccompMode": 2,
                    "effectiveCapabilities": 0, "permittedCapabilities": 0, "boundingCapabilities": 0
                }
            })).unwrap(),
            br#"{"image":"image","runtime":"runtime","manifest":"manifest"}"#.to_vec(),
            br#"{"namespaceDevice":1,"namespaceInode":2,"interfaces":[]}"#.to_vec(),
        ];
        let frame = records.join(&[0][..]);
        let (primary, image, network) = parse_boot_facts(Some(0), &frame, b"").unwrap();
        assert_eq!(primary.admission_nonce_digest, identity);
        assert_eq!(image.image, "image");
        assert_eq!(network.namespace_inode, 2);
        for index in 0..records.len() {
            for limit in [
                MAX_RESPONSE_BYTES - 1,
                MAX_RESPONSE_BYTES,
                MAX_RESPONSE_BYTES + 1,
            ] {
                let mut padded = records.clone();
                padded[index].resize(limit, b' ');
                assert_eq!(
                    parse_boot_facts(Some(0), &padded.join(&[0][..]), b"").is_ok(),
                    limit <= MAX_RESPONSE_BYTES
                );
            }
            let mut malformed = records.clone();
            malformed[index] = b"{".to_vec();
            assert!(parse_boot_facts(Some(0), &malformed.join(&[0][..]), b"").is_err());
        }
        let mut maximum = records.clone();
        for record in &mut maximum {
            record.resize(MAX_RESPONSE_BYTES, b' ');
        }
        assert!(parse_boot_facts(Some(0), &maximum.join(&[0][..]), b"").is_ok());
        for invalid in [
            records[..2].join(&[0][..]),
            [frame.as_slice(), b"\0{}"].concat(),
        ] {
            assert!(parse_boot_facts(Some(0), &invalid, b"").is_err());
        }
        assert!(parse_boot_facts(Some(70), &frame, b"").is_err());
        assert!(parse_boot_facts(None, &frame, b"").is_err());
        assert!(parse_boot_facts(Some(0), &frame, b"failed").is_err());
    }

    #[test]
    fn prepared_engine_facts_belong_to_one_operation_and_exact_selection() {
        let request: NetworkEngineRequest =
            serde_json::from_value(crate::test_support::network_request()).unwrap();
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let selected = PodSelection {
            namespace: deployment.network_engine.namespace,
            name: crate::ObjectName::new("network-engine-node").unwrap(),
            uid: crate::ObjectUid::new(request.engine.pod_uid.clone()).unwrap(),
            container_name: crate::ObjectName::new("network-engine").unwrap(),
            container_id: request.engine.container_id.clone(),
            restart_count: 0,
            node_name: request.engine.node_name.clone(),
        };
        let operation = Id::new("prepare-network").unwrap();
        let application = NetworkApplication {
            desired: request.desired.unwrap(),
            engine: selected.clone(),
            hello: crate::network::NetworkEngineHello {
                schema_version: EngineVersion::V1,
                kind: crate::network::HelloKind::Hello,
                engine: request.engine,
                executable_digest: Digest::of_text("qualified engine"),
            },
            operation_id: operation.clone(),
        };
        assert_eq!(
            application.preparation_for(&operation, &selected),
            Some(&application.hello)
        );
        assert!(
            application
                .preparation_for(&Id::new("next-operation").unwrap(), &selected)
                .is_none()
        );
        for change in 0..7 {
            let mut current = selected.clone();
            match change {
                0 => current.node_name.push_str("-replacement"),
                1 => {
                    current.uid =
                        crate::ObjectUid::new("00000000-0000-0000-0000-000000000099").unwrap()
                }
                2 => current.container_id.push_str("-replacement"),
                3 => current.restart_count += 1,
                4 => {
                    current.namespace.uid =
                        crate::ObjectUid::new("00000000-0000-0000-0000-000000000099").unwrap()
                }
                5 => current.name = crate::ObjectName::new("replacement-engine").unwrap(),
                _ => {
                    current.container_name =
                        crate::ObjectName::new("replacement-container").unwrap()
                }
            }
            assert!(application.preparation_for(&operation, &current).is_none());
        }
    }

    fn physical(strong: bool) -> PhysicalObservation {
        let value = if strong {
            crate::test_support::strong_physical_response()
        } else {
            crate::test_support::physical_response()
        };
        let mut physical: PhysicalObservation =
            serde_json::from_value(value["physical"].clone()).unwrap();
        if let Some(binding) = &physical.network.binding.bindings.policy {
            physical.network.listener_binding_digest = Some(binding.canonical_digest().unwrap());
        }
        physical
    }

    fn snapshot(physical: &PhysicalObservation) -> AdmissionSnapshot {
        admitted_snapshot(
            &Digest::of_text("admitted-plan"),
            Id::new("actual-namespace-install").unwrap(),
            Digest::of_text("compiled-topology"),
            physical,
            ADMITTED.into(),
        )
        .unwrap()
    }

    pub(in crate::runtime) fn admitted_resources() -> KubernetesResourceSet {
        let mut response = crate::test_support::physical_response();
        let instance = EnvironmentInstanceId::new("session-1").unwrap();
        let environment =
            spacesuit_core::environment::derive_environment_id("retained-storage", &instance)
                .unwrap();
        response["physical"]["network"]["binding"]["target"]["environmentId"] =
            serde_json::json!(environment);
        response["resources"][0]["owner"]["projectId"] = serde_json::json!("retained-storage");
        response["resources"][0]["owner"]["environmentId"] = serde_json::json!(environment);
        for (kind, scope, name, uid) in [
            ("Pod", "compute", "environment-0", 5),
            ("StatefulSet", "compute", "environment", 20),
            ("Service", "session-service", "environment-ssh", 21),
        ] {
            let mut handle = response["resources"][0].clone();
            handle["kind"] = serde_json::json!(kind);
            handle["apiGroup"] = serde_json::json!(if kind == "StatefulSet" { "apps" } else { "" });
            handle["scope"] = serde_json::json!(scope);
            handle["name"] = serde_json::json!(name);
            handle["uid"] = serde_json::json!(format!("00000000-0000-0000-0000-{uid:012}"));
            response["resources"].as_array_mut().unwrap().push(handle);
        }
        let installation = serde_json::from_value(crate::test_support::deployment()).unwrap();
        let resources = KubernetesResourceSet::from_observation(
            KubernetesTarget::new(&installation, None).unwrap(),
            instance,
            Id::new("workspace").unwrap(),
            Id::new("creation").unwrap(),
            ContainerImage::new(response["physical"]["imageDigest"].as_str().unwrap()).unwrap(),
            Id::new("developer").unwrap(),
            PrivilegeMode::Default,
            serde_json::from_value(response).unwrap(),
            None,
        )
        .unwrap();
        let admission = snapshot(resources.physical().unwrap());
        resources.with_admission(Some(admission)).unwrap()
    }

    pub(in crate::runtime) fn drifted_resources() -> KubernetesResourceSet {
        let resources = admitted_resources();
        let mut network = resources.physical().unwrap().network.clone();
        network.program_state = KubernetesProgramState::Mismatched;
        network.program_disposition = KubernetesProgramDisposition::DropAll;
        network.program_digest = Some(KernelNetworkProgram::drop_all().unwrap().digest().clone());
        resources.with_network_observation(network).unwrap()
    }

    fn phase(resources: &KubernetesResourceSet) -> serde_json::Value {
        serde_json::to_value(
            EnforcementState::from_admission(
                resources.admission_snapshot().unwrap(),
                spacesuit_core::configuration::ProviderKind::Kubernetes,
                resources.environment_id(),
                &resources.admission_origins(),
            )
            .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn retired_pod_observation_precedes_old_network_drift_without_inventing_absence() {
        use std::{
            convert::Infallible,
            sync::{Arc, Mutex},
        };
        let resources = admitted_resources();
        let recorded = handle(&resources, ResourceKind::Pod, ResourceScope::Compute).unwrap();
        let replacement = "00000000-0000-0000-0000-000000000099";
        for (status, uid, retired) in [
            (200, Some(replacement), true),
            (404, None, true),
            (200, Some(recorded.uid.as_str()), false),
            (200, None, false),
            (403, None, false),
            (503, None, false),
        ] {
            let deployment: Deployment =
                serde_json::from_value(crate::test_support::deployment()).unwrap();
            let namespaces = [
                deployment.system_namespace.clone(),
                deployment.workload_namespace.clone(),
                deployment.network_engine.namespace.clone(),
            ];
            let pod_path = format!(
                "/api/v1/namespaces/{}/pods/{}",
                deployment.workload_namespace.name.as_str(),
                recorded.name.as_str()
            );
            let engine_path = format!(
                "/api/v1/namespaces/{}/pods",
                deployment.network_engine.namespace.name.as_str()
            );
            let pod = serde_json::json!({"apiVersion":"v1", "kind":"Pod",
                "metadata":{"name":recorded.name, "namespace":deployment.workload_namespace.name,"uid":uid}});
            let requests = Arc::new(Mutex::new(Vec::new()));
            let observed = requests.clone();
            let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
                observed
                    .lock()
                    .unwrap()
                    .push((request.method().clone(), request.uri().path().to_owned()));
                let namespace = namespaces.iter().find(|namespace| {
                    request.uri().path()
                        == format!("/api/v1/namespaces/{}", namespace.name.as_str())
                });
                let (code, body) = if let Some(namespace) = namespace {
                    (
                        200,
                        serde_json::json!({"apiVersion":"v1", "kind":"Namespace",
                        "metadata":{"name":namespace.name,"uid":namespace.uid}}),
                    )
                } else if request.uri().path() == pod_path && status == 200 {
                    (200, pod.clone())
                } else {
                    let code = if request.uri().path() == pod_path {
                        status
                    } else {
                        503
                    };
                    let reason = match code {
                        404 => "NotFound",
                        403 => "Forbidden",
                        _ => "ServiceUnavailable",
                    };
                    (
                        code,
                        serde_json::json!({"apiVersion":"v1", "kind":"Status",
                        "status":"Failure", "reason":reason, "code":code}),
                    )
                };
                let response = http::Response::builder()
                    .status(code)
                    .body(kube::client::Body::from(serde_json::to_vec(&body).unwrap()))
                    .unwrap();
                async move { Ok::<_, Infallible>(response) }
            });
            let _entered = crate::client::executor().unwrap().enter();
            let client = KubernetesClient {
                api: kube::Client::new(service, "unused"),
                runtime_id: deployment.runtime_id.clone(),
            };
            let mut provider = KubernetesRuntimeProvider::new(client, deployment).unwrap();
            let result = provider.observe_protection(&resources);
            if retired {
                assert!(
                    result.is_err(),
                    "Pod response {status}/{uid:?} did not classify retirement; requests: {:?}",
                    requests.lock().unwrap()
                );
                let error = result.unwrap_err();
                assert_eq!(error.reason, KubernetesReason::TargetMismatch);
                assert!(!error.may_have_mutated);
            }
            let observed = requests.lock().unwrap();
            assert_eq!(
                observed.iter().any(|(_, path)| path == &engine_path),
                !retired
            );
            assert!(
                observed
                    .iter()
                    .all(|(method, _)| method == http::Method::GET)
            );
            drop(observed);
            if uid == Some(replacement) {
                requests.lock().unwrap().clear();
                let revoked =
                    admission_observed(&resources, AdmissionObservation::Revoked).unwrap();
                assert_eq!(provider.observe_protection(&revoked).unwrap(), revoked);
                let historical = revoked.physical().unwrap();
                assert_eq!(historical.primary.app_server_processes.len(), 1);
                let request = AppServerRequest::new(
                    revoked.clone(),
                    Id::new("registered-app-server").unwrap(),
                    u64::from(historical.app_server_process_generation),
                    historical.runtime_artifact_digest.clone(),
                )
                .unwrap();
                let recovery = spacesuit_core::backend::RuntimeProvider::observe_recovery(
                    &mut provider,
                    request,
                )
                .unwrap();
                assert_eq!(recovery.resources, revoked);
                assert!(recovery.services.is_none());
                assert!(!recovery.hub_attachment_required);
                assert!(requests.lock().unwrap().is_empty());
            }
        }
    }

    #[test]
    fn recovery_services_use_current_process_and_keep_failure_distinct_from_absence() {
        let resources = admitted_resources();
        let saved = resources.physical().unwrap();
        let runtime = saved.runtime_artifact_digest.clone();
        let request = AppServerRequest::new(
            resources.clone(),
            Id::new("registered-app-server").unwrap(),
            7,
            runtime.clone(),
        )
        .unwrap();
        let mut current: Inspection = serde_json::from_value(serde_json::json!({
            "admissionNonceDigest": saved.primary.admission_nonce_digest,
            "supervisorIdentityDigest": saved.primary.supervisor_identity_digest,
            "state": "open", "complete": true, "processGeneration": 7,
            "appServerProcesses": [{"pid": 123, "startTimeTicks": 456, "runtimeArtifactDigest": runtime}],
            "security": {"uid": 1000, "gid": 1000, "rootIsMapped": true,
                "noNewPrivileges": true, "seccompMode": 2, "effectiveCapabilities": 0,
                "permittedCapabilities": 0, "boundingCapabilities": 0}
        }))
        .unwrap();
        let process = KubernetesRuntimeProvider::recovery_services(&request, &runtime, &current)
            .unwrap()
            .unwrap();
        assert_eq!(process.pid, Some(123));
        assert_eq!(process.process_generation, 7);
        assert_ne!(
            u64::from(process.pid.unwrap()),
            saved.primary.app_server_processes[0].pid
        );
        current.app_server_processes[0].runtime_artifact_digest =
            Digest::of_text("different-current-runtime").to_string();
        let error =
            KubernetesRuntimeProvider::recovery_services(&request, &runtime, &current).unwrap_err();
        assert!(!error.may_have_mutated);
        current.app_server_processes.clear();
        assert_eq!(
            KubernetesRuntimeProvider::recovery_services(&request, &runtime, &current).unwrap(),
            None
        );
    }

    #[test]
    fn recovery_observation_loss_does_not_return_historical_process_as_current() {
        let resources = admitted_resources();
        let historical = resources.physical().unwrap();
        assert_eq!(historical.primary.app_server_processes.len(), 1);
        let request = AppServerRequest::new(
            resources.clone(),
            Id::new("registered-app-server").unwrap(),
            u64::from(historical.app_server_process_generation),
            historical.runtime_artifact_digest.clone(),
        )
        .unwrap();
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let service = tower::service_fn(|_: http::Request<kube::client::Body>| async {
            Ok::<_, std::convert::Infallible>(
                http::Response::builder()
                    .status(503)
                    .body(kube::client::Body::from(
                        r#"{"apiVersion":"v1","kind":"Status","status":"Failure","reason":"ServiceUnavailable","code":503}"#
                            .as_bytes()
                            .to_vec(),
                    ))
                    .unwrap(),
            )
        });
        let _entered = crate::client::executor().unwrap().enter();
        let client = KubernetesClient {
            api: kube::Client::new(service, "unused"),
            runtime_id: deployment.runtime_id.clone(),
        };
        let mut provider = KubernetesRuntimeProvider::new(client, deployment).unwrap();
        let recovery =
            spacesuit_core::backend::RuntimeProvider::observe_recovery(&mut provider, request)
                .unwrap();
        assert_eq!(
            recovery.resources.admission_snapshot().unwrap().observation,
            AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable)
        );
        assert_eq!(recovery.resources.physical(), resources.physical());
        assert!(recovery.services.is_none());
        assert!(!recovery.hub_attachment_required);
    }

    #[test]
    fn mixed_program_observations_preserve_hard_failures_and_prioritize_drift() {
        let matched = physical(true).network;
        let mismatched = drifted_resources().physical().unwrap().network.clone();
        let mut unknown = matched.clone();
        unknown.program_state = KubernetesProgramState::Unverifiable;
        unknown.program_disposition = KubernetesProgramDisposition::Unknown;
        unknown.program_digest = None;
        for observed in [&matched, &mismatched, &unknown] {
            observed.validate().unwrap();
        }
        assert_eq!(observed_programs([Ok(matched.clone())]).unwrap(), None);
        let invalid = KubernetesError::new(KubernetesReason::TargetMismatch, "invalid observation");
        for outcomes in [
            [Err(invalid.clone()), Ok(unknown.clone())],
            [Ok(unknown), Err(invalid.clone())],
        ] {
            assert_eq!(observed_programs(outcomes).unwrap_err(), invalid);
        }
        for loss in [
            KubernetesReason::ApiUnavailable,
            KubernetesReason::PermissionDenied,
        ] {
            let unavailable = KubernetesError::new(loss, "observer unavailable");
            assert_eq!(
                observed_programs([Err(unavailable.clone()), Ok(matched.clone())]).unwrap_err(),
                unavailable
            );
            for hard in [
                KubernetesReason::TargetMismatch,
                KubernetesReason::AdmissionFailed,
            ] {
                let invalid = KubernetesError::new(hard, "invalid observation");
                for outcomes in [
                    [Err(invalid.clone()), Err(unavailable.clone())],
                    [Err(unavailable.clone()), Err(invalid.clone())],
                ] {
                    assert_eq!(observed_programs(outcomes).unwrap_err(), invalid);
                }
            }
        }
        for reason in [
            KubernetesReason::ApiUnavailable,
            KubernetesReason::PermissionDenied,
            KubernetesReason::TargetMismatch,
            KubernetesReason::AdmissionFailed,
        ] {
            let failure = KubernetesError::new(reason, "observation failed");
            for outcomes in [
                [Err(failure.clone()), Ok(mismatched.clone())],
                [Ok(mismatched.clone()), Err(failure.clone())],
            ] {
                assert_eq!(
                    observed_programs(outcomes).unwrap(),
                    Some(mismatched.clone())
                );
            }
        }
    }

    #[test]
    fn drift_stop_retains_independent_cutoff_and_halt_facts() {
        for cutoff in ["verified", "desired-digest", "unverified"] {
            let mut resources = drifted_resources();
            let original = resources.admission_snapshot().unwrap().clone();
            let mut network = resources.physical().unwrap().network.clone();
            if cutoff == "desired-digest" {
                network.program_digest = Some(original.binding.kernel_program_digest.clone());
            } else if cutoff == "unverified" {
                network.program_digest = None;
                network.program_disposition = KubernetesProgramDisposition::Unknown;
            }
            resources = resources.with_network_observation(network).unwrap();
            let pending = record_quiescence(&resources, None).unwrap();
            assert_eq!(phase(&pending)["state"], "critical-uncontained");
            assert_eq!(
                phase(&pending)["origins"][0],
                serde_json::json!({"state":"unverified","originId":pending.environment_id()})
            );
            let mut halted = record_quiescence(
                &pending,
                Some(Digest::of_text("exact-pod-absent-zero-replicas")),
            )
            .unwrap();
            halted.record_stopped();
            let encoded = serde_json::to_value(&halted).unwrap();
            let retained: KubernetesResourceSet = serde_json::from_value(encoded.clone()).unwrap();
            let observed = retained.admission_snapshot().unwrap();
            assert_eq!(observed.binding, original.binding);
            assert_eq!(observed.verified_at, original.verified_at);
            assert_eq!(observed.observation, AdmissionObservation::Revoked);
            assert_eq!(
                observed.quiescence.as_ref().unwrap().proof.state,
                spacesuit_core::network_control::QuiesceState::Stopped
            );
            assert_eq!(
                phase(&retained)["state"],
                if cutoff == "verified" {
                    "quiesced"
                } else {
                    "critical-uncontained"
                }
            );
            assert_eq!(phase(&retained)["origins"][0]["state"], "stopped");
            if cutoff != "verified" {
                assert_eq!(
                    phase(&retained)["criticalReason"],
                    "traffic-cutoff-unverified"
                );
            }
            assert_eq!(record_quiescence(&retained, None).unwrap(), retained);
            assert_eq!(
                record_quiescence(
                    &retained,
                    Some(Digest::of_text("reconfirmed-absent-pod-zero-replicas")),
                )
                .unwrap(),
                retained,
                "reconfirming stopped compute must preserve the durable halt proof"
            );
            for pointer in [
                "/admission/quiescence/request/origins/0/originId",
                "/admission/quiescence/proof/requestId",
            ] {
                let mut invalid = encoded.clone();
                *invalid.pointer_mut(pointer).unwrap() = serde_json::json!("different");
                if pointer.ends_with("originId") {
                    invalid["admission"]["quiescence"]["proof"]["originProofs"][0]["originId"] =
                        serde_json::json!("different");
                }
                assert!(serde_json::from_value::<KubernetesResourceSet>(invalid).is_err());
            }
            let mut invalid = serde_json::to_value(pending).unwrap();
            invalid["termination"] = serde_json::json!("confirmed");
            invalid.as_object_mut().unwrap().remove("physical");
            assert!(serde_json::from_value::<KubernetesResourceSet>(invalid).is_err());
        }
    }

    #[test]
    fn ordinary_stop_does_not_manufacture_drift_or_admission_history() {
        for observation in [
            AdmissionObservation::Healthy,
            AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable),
        ] {
            let resources = admission_observed(&admitted_resources(), observation).unwrap();
            let mut stopped = record_quiescence(&resources, None).unwrap();
            assert_eq!(stopped, resources);
            stopped.record_stopped();
            assert_eq!(
                stopped.admission_snapshot().unwrap().observation,
                AdmissionObservation::Stopped
            );
            assert!(stopped.admission_snapshot().unwrap().quiescence.is_none());
            assert!(phase(&stopped).is_null());
            serde_json::from_value::<KubernetesResourceSet>(serde_json::to_value(stopped).unwrap())
                .unwrap();
        }
        let resources = drifted_resources().with_admission(None).unwrap();
        assert!(
            record_quiescence(&resources, None)
                .unwrap()
                .admission_snapshot()
                .is_none()
        );
    }

    #[test]
    fn admission_binds_default_absence_and_actual_restricted_listeners() {
        let baseline = physical(false);
        let default = snapshot(&baseline);
        default.validate().unwrap();
        assert_eq!(default.binding.bound_at, ADMITTED);
        assert_eq!(
            default.binding.installer_receipt_id.as_str(),
            "actual-namespace-install"
        );
        assert_eq!(
            serde_json::to_value(&default.binding).unwrap()["installerDisposition"],
            "namespace-program-installed"
        );
        assert_eq!(
            default.binding.admission_nonce_digest,
            baseline.primary.admission_nonce_digest
        );
        assert_eq!(
            default.binding.kernel_program_digest,
            baseline.network.program_digest.unwrap()
        );
        let mut restricted = physical(true);
        let strong = snapshot(&restricted);
        assert_ne!(
            default.binding.gateway_identity_digest,
            strong.binding.gateway_identity_digest
        );
        assert_ne!(
            default.binding.resolver_identity_digest,
            strong.binding.resolver_identity_digest
        );
        restricted.network.policy_services = KubernetesPolicyServices::Unavailable;
        assert!(
            admitted_snapshot(
                &strong.context.plan_fingerprint,
                strong.binding.installer_receipt_id,
                strong.binding.topology_digest,
                &restricted,
                ADMITTED.into()
            )
            .is_err()
        );
    }

    #[test]
    fn successful_start_observation_retains_resources_and_admission_with_real_process_facts() {
        let running = admitted_resources();
        let mut childless = serde_json::to_value(&running).unwrap();
        childless["applicationReady"] = serde_json::json!(false);
        childless["physical"]["appServerProcessGeneration"] = serde_json::json!(0);
        childless["physical"]["primary"]["appServerProcesses"] = serde_json::json!([]);
        let original: KubernetesResourceSet = serde_json::from_value(childless).unwrap();
        assert!(original.admission_snapshot().is_some());
        for generation in [1, 8] {
            let mut physical = running.physical().unwrap().clone();
            physical.app_server_process_generation = generation;
            let returned = KubernetesProviderResponseExtension {
                kind: ProviderResponseKind::KubernetesResponse,
                runtime_id: original.target().runtime_id().clone(),
                namespace: original.target().workload_namespace().clone(),
                observation: ObservationState::Present,
                resources: original.handles().to_vec(),
                application_ready: true,
                reason: None,
                physical: Some(physical),
                deletions: Vec::new(),
            };
            let updated = original.with_observation(&returned).unwrap();
            assert_eq!(updated.physical(), returned.physical.as_ref());
            assert_eq!(
                updated.physical().unwrap().app_server_process_generation,
                generation
            );
            assert!(updated.application_ready());
            assert_eq!(updated.handles(), original.handles());
            assert_eq!(updated.primary_ownership(), original.primary_ownership());
            assert_eq!(
                updated.compute_instance_id(),
                original.compute_instance_id()
            );
            assert_eq!(updated.admission_snapshot(), original.admission_snapshot());
            assert_eq!(
                updated.identity_fingerprint().unwrap(),
                original.identity_fingerprint().unwrap()
            );
        }
        assert_eq!(
            original.physical().unwrap().app_server_process_generation,
            0
        );
        assert!(
            original
                .physical()
                .unwrap()
                .primary
                .app_server_processes
                .is_empty()
        );
        assert!(!original.application_ready());
    }

    #[test]
    fn childless_boot_admission_requires_current_protection_and_exclusive_storage() {
        for strong in [false, true] {
            let mut childless = physical(strong);
            childless.app_server_process_generation = 0;
            childless.primary.app_server_processes.clear();
            childless.validate().unwrap();
            assert!(!childless.supports_readiness());
            let admitted = snapshot(&childless);
            let mut lost = admitted.clone();
            lost.observation = AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable);
            let restored =
                restore_snapshot(&lost, &childless, &childless, RESTORED.into()).unwrap();
            assert_eq!(restored.observation, AdmissionObservation::Healthy);
            assert_eq!(restored.binding, admitted.binding);
            for (pointer, replacement) in [
                ("/primary/complete", serde_json::json!(false)),
                ("/storage/0/state", serde_json::json!("pending")),
                ("/storage/0/writerState", serde_json::json!("unknown")),
                ("/network/programState", serde_json::json!("unverifiable")),
                ("/termination", serde_json::json!("unknown")),
            ] {
                let mut value = serde_json::to_value(&childless).unwrap();
                *value.pointer_mut(pointer).unwrap() = replacement;
                let incomplete: PhysicalObservation = serde_json::from_value(value).unwrap();
                assert!(
                    admitted_snapshot(
                        &admitted.context.plan_fingerprint,
                        admitted.binding.installer_receipt_id.clone(),
                        admitted.binding.topology_digest.clone(),
                        &incomplete,
                        ADMITTED.into(),
                    )
                    .is_err(),
                    "{pointer}"
                );
                assert!(
                    restore_snapshot(&lost, &childless, &incomplete, RESTORED.into()).is_err(),
                    "{pointer}"
                );
            }
            if strong {
                childless.network.policy_services = KubernetesPolicyServices::Unavailable;
                assert!(!childless.supports_boot_admission());
            }
        }
    }

    #[test]
    fn observation_recovery_preserves_admission_and_rejects_changed_boot_or_binding() {
        for strong in [false, true] {
            let previous = physical(strong);
            let original = snapshot(&previous);
            let mut lost = original.clone();
            lost.observation = AdmissionObservation::Degraded(ObservationLoss::EngineUnavailable);
            lost.observed_at = "2026-10-10T12:00:05Z".into();
            let persisted: AdmissionSnapshot =
                serde_json::from_value(serde_json::to_value(&lost).unwrap()).unwrap();
            let mut current = previous.clone();
            current.network.binding.engine.incarnation_digest =
                Digest::of_text("replacement-observer");
            current.network.binding.engine.pod_uid = "00000000-0000-0000-0000-000000000099".into();
            current.network.binding.engine.container_id =
                format!("containerd://{}", "a".repeat(64));
            let mut stale = current.clone();
            stale.network.binding.engine.namespace_uid =
                "00000000-0000-0000-0000-000000000098".into();
            assert!(restore_snapshot(&persisted, &previous, &stale, RESTORED.into()).is_err());
            let mut changed_program = current.clone();
            changed_program.network.program_digest = Some(Digest::of_text("different-program"));
            assert!(
                restore_snapshot(&persisted, &previous, &changed_program, RESTORED.into()).is_err()
            );
            let restored =
                restore_snapshot(&persisted, &previous, &current, RESTORED.into()).unwrap();
            assert_eq!(restored.binding, original.binding);
            assert_eq!(restored.context, original.context);
            assert_eq!(restored.verified_at, RESTORED);
            assert_eq!(persisted.verified_at, ADMITTED);
            assert_eq!(restored.observation, AdmissionObservation::Healthy);
            current.primary.admission_nonce_digest = Digest::of_text("different-boot");
            current.network.binding.target.admission_nonce_digest =
                Some(current.primary.admission_nonce_digest.clone());
            assert!(restore_snapshot(&persisted, &previous, &current, RESTORED.into()).is_err());
            let mut revoked = original.clone();
            revoked.observation = AdmissionObservation::Revoked;
            assert!(restore_snapshot(&revoked, &previous, &previous, RESTORED.into()).is_err());
            if strong {
                let mut changed = previous.clone();
                let binding = changed.network.binding.bindings.policy.as_mut().unwrap();
                binding.policy_boot_nonce_digest = Digest::of_text("replacement-policy-boot");
                changed.network.listener_binding_digest = Some(binding.canonical_digest().unwrap());
                assert!(
                    restore_snapshot(&persisted, &previous, &changed, RESTORED.into()).is_err()
                );
            }
        }
    }

    #[test]
    fn verified_hub_replacement_rebinds_only_the_same_admitted_workload() {
        use spacesuit_core::network_control::{
            PrivateControlIngress, RealizedPrivateControlIngress,
        };

        for strong in [false, true] {
            let mut previous = physical(strong);
            let route = PrivateControlIngress::radio_hub_ssh().unwrap();
            previous.network.binding.bindings.private_control_ingress =
                vec![RealizedPrivateControlIngress {
                    route_id: route.route_id,
                    peer: route.peer,
                    protocol: route.protocol,
                    environment_port: route.environment_port,
                    identity_binding: route.identity_binding,
                    source_address: IpAddress::parse("ipv4", "10.42.0.10").unwrap(),
                    provider_handle: NetworkId::new("original-hub-pod").unwrap(),
                }];
            let original = snapshot(&previous);
            let mut current = previous.clone();
            let ingress = &mut current.network.binding.bindings.private_control_ingress[0];
            ingress.source_address = IpAddress::parse("ipv4", "10.42.0.11").unwrap();
            ingress.provider_handle = NetworkId::new("replacement-hub-pod").unwrap();
            current.network.program_digest = Some(Digest::of_text("replacement-hub-program"));
            let installed = |physical: &PhysicalObservation, plan: &Digest| {
                admitted_snapshot(
                    plan,
                    Id::new("replacement-hub-install").unwrap(),
                    Digest::of_text("replacement-hub-topology"),
                    physical,
                    RESTORED.into(),
                )
                .unwrap()
            };
            let fresh = installed(&current, &original.context.plan_fingerprint);
            let rebound =
                rebind_hub_snapshot(&original, &previous, &current, fresh.clone()).unwrap();
            rebound.validate().unwrap();
            assert_eq!(rebound, fresh);
            assert_eq!(rebound.observation, AdmissionObservation::Healthy);
            assert_eq!(rebound.binding.bound_at, RESTORED);
            assert_eq!(original.binding.bound_at, ADMITTED);
            assert_ne!(rebound.binding.binding_id, original.binding.binding_id);
            assert_ne!(
                rebound.context.network_receipt_id,
                original.context.network_receipt_id
            );
            assert_ne!(
                rebound.context.verification_id,
                original.context.verification_id
            );
            assert!(restore_snapshot(&original, &previous, &current, RESTORED.into()).is_err());
            let mut lost = original.clone();
            lost.observation = AdmissionObservation::Degraded(ObservationLoss::ApiUnavailable);
            assert!(rebind_hub_snapshot(&lost, &previous, &current, fresh.clone()).is_ok());
            lost.observation = AdmissionObservation::Revoked;
            assert!(rebind_hub_snapshot(&lost, &previous, &current, fresh.clone()).is_err());
            assert!(
                rebind_hub_snapshot(
                    &original,
                    &previous,
                    &current,
                    installed(&current, &Digest::of_text("changed-plan")),
                )
                .is_err()
            );
            for change in ["boot", "process", "route"] {
                let mut changed = current.clone();
                match change {
                    "boot" => {
                        changed.primary.admission_nonce_digest = Digest::of_text("changed-boot");
                        changed.network.binding.target.admission_nonce_digest =
                            Some(changed.primary.admission_nonce_digest.clone());
                    }
                    "process" => changed.primary.app_server_processes[0].start_time_ticks += 1,
                    _ => {
                        changed.network.binding.bindings.private_control_ingress[0]
                            .environment_port += 1
                    }
                }
                let fresh = installed(&changed, &original.context.plan_fingerprint);
                assert!(
                    rebind_hub_snapshot(&original, &previous, &changed, fresh).is_err(),
                    "{change}"
                );
            }
            if strong {
                let mut changed = current.clone();
                let policy = changed.network.binding.bindings.policy.as_mut().unwrap();
                policy.policy_boot_nonce_digest = Digest::of_text("changed-policy");
                changed.network.listener_binding_digest = Some(policy.canonical_digest().unwrap());
                let fresh = installed(&changed, &original.context.plan_fingerprint);
                assert!(rebind_hub_snapshot(&original, &previous, &changed, fresh).is_err());
            }
        }
    }
}
