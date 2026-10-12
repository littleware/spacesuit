use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    host_control::Id,
    network_control::{
        KernelNetworkProgram, KubernetesEngineBinding, KubernetesNetworkObservation,
        KubernetesNetworkRealization, KubernetesNetworkTarget, KubernetesProgramDisposition,
        KubernetesProgramState, NetworkPlan, Timestamp,
    },
};

use crate::{KubernetesError, KubernetesReason, ObjectUid};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum EngineVersion {
    #[serde(rename = "spacesuit.namespace-engine/v1")]
    V1,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HelloKind {
    Hello,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestKind {
    Request,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ResponseKind {
    Response,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkEngineHello {
    pub schema_version: EngineVersion,
    pub kind: HelloKind,
    pub engine: KubernetesEngineBinding,
    pub executable_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkDesiredTarget {
    pub target: KubernetesNetworkTarget,
    pub plan_fingerprint: Digest,
    pub plan: NetworkPlan,
    pub bindings: KubernetesNetworkRealization,
    pub expected_program_digest: Digest,
}

impl NetworkDesiredTarget {
    pub fn compile(
        &self,
        engine: &KubernetesEngineBinding,
        network: &crate::ClusterNetwork,
    ) -> Result<KernelNetworkProgram, KubernetesError> {
        let program = self.program(engine, network)?;
        if program.digest() != &self.expected_program_digest {
            return Err(mismatch(
                "compiled program differs from the requested digest",
            ));
        }
        Ok(program)
    }

    /// Both the Controller and engine compile against setup's immutable
    /// cluster inventory. A project plan cannot remove protected destinations.
    pub fn program(
        &self,
        engine: &KubernetesEngineBinding,
        network: &crate::ClusterNetwork,
    ) -> Result<KernelNetworkProgram, KubernetesError> {
        network.validate()?;
        match &self.plan {
            NetworkPlan::BaselineIsolation(plan) => {
                if plan.protected_addresses != network.protected_addresses()
                    || plan.protected_cidrs != network.protected_cidrs()
                    || plan.selected_dns_addresses != network.dns_service_ips
                {
                    return Err(mismatch(
                        "baseline differs from the installed cluster protection",
                    ));
                }
                self.bindings
                    .compile_baseline(plan, &self.target, engine)
                    .map_err(|_| mismatch("baseline plan and physical bindings disagree"))
            }
            NetworkPlan::Restricted(plans) => {
                if plans.policy.input.plan_fingerprint != self.plan_fingerprint {
                    return Err(mismatch(
                        "restricted network intent differs from the desired plan",
                    ));
                }
                self.bindings
                    .compile_restricted(
                        plans,
                        &self.target,
                        engine,
                        &network.protected_addresses(),
                        &network.protected_cidrs(),
                    )
                    .map_err(|_| mismatch("restricted plan and physical bindings disagree"))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NetworkTermination {
    Confirmed,
    Fenced,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuiescedNetworkTarget {
    pub target: KubernetesNetworkTarget,
    pub termination_evidence_digest: Digest,
    pub termination: NetworkTermination,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NetworkEngineOperation {
    Apply,
    Inspect,
    Remove,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkEngineRequest {
    pub schema_version: EngineVersion,
    pub kind: RequestKind,
    pub request_id: Id,
    pub runtime_id: Id,
    pub workload_namespace_uid: ObjectUid,
    pub engine: KubernetesEngineBinding,
    pub operation: NetworkEngineOperation,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub desired: Option<NetworkDesiredTarget>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub quiesced: Option<QuiescedNetworkTarget>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub target: Option<KubernetesNetworkTarget>,
}

impl NetworkEngineRequest {
    pub fn target(&self) -> Result<&KubernetesNetworkTarget, KubernetesError> {
        match (self.operation, &self.desired, &self.quiesced, &self.target) {
            (NetworkEngineOperation::Apply, Some(desired), None, None) => Ok(&desired.target),
            (NetworkEngineOperation::Inspect, None, None, Some(target)) => Ok(target),
            (NetworkEngineOperation::Remove, None, Some(quiesced), None) => Ok(&quiesced.target),
            _ => Err(mismatch("operation must carry exactly one matching target")),
        }
    }

    /// Validate the entire envelope before resolving a namespace or changing rules.
    pub fn validate(
        &self,
        runtime_id: &Id,
        workload_namespace_uid: &ObjectUid,
        engine: &KubernetesEngineBinding,
    ) -> Result<(), KubernetesError> {
        engine
            .validate()
            .map_err(|_| mismatch("engine binding is invalid"))?;
        let target = self.target()?;
        target
            .validate()
            .map_err(|_| mismatch("network target is invalid"))?;
        if &self.runtime_id != runtime_id
            || &self.workload_namespace_uid != workload_namespace_uid
            || &self.engine != engine
            || target.runtime_id.as_str() != runtime_id.as_str()
            || target.workload_namespace_uid != workload_namespace_uid.as_str()
            || target.node_name != engine.node_name
        {
            return Err(mismatch(
                "request, target and current engine identity disagree",
            ));
        }
        if let Some(desired) = &self.desired {
            desired
                .bindings
                .validate_for(target)
                .map_err(|_| mismatch("network target and physical bindings disagree"))?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NetworkEngineState {
    Installed,
    DropAllPendingQuiescence,
    Removed,
    Absent,
    Failed,
    Unverifiable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkEngineResult {
    pub target: KubernetesNetworkTarget,
    pub state: NetworkEngineState,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub observation: Option<KubernetesNetworkObservation>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkEngineResponse {
    pub schema_version: EngineVersion,
    pub kind: ResponseKind,
    pub request_id: Id,
    pub runtime_id: Id,
    pub workload_namespace_uid: ObjectUid,
    pub engine: KubernetesEngineBinding,
    pub operation: NetworkEngineOperation,
    pub result: NetworkEngineResult,
    pub observed_at: Timestamp,
}

impl NetworkEngineResponse {
    pub fn validate_for(&self, request: &NetworkEngineRequest) -> Result<(), KubernetesError> {
        if self.request_id != request.request_id
            || self.runtime_id != request.runtime_id
            || self.workload_namespace_uid != request.workload_namespace_uid
            || self.engine != request.engine
            || self.operation != request.operation
            || &self.result.target != request.target()?
        {
            return Err(mismatch("engine response does not match the request"));
        }
        if let Some(observed) = &self.result.observation {
            observed
                .validate()
                .map_err(|_| mismatch("engine observation is invalid"))?;
            if observed.binding.target != self.result.target
                || observed.binding.engine != self.engine
                || request
                    .desired
                    .as_ref()
                    .is_some_and(|desired| observed.binding.bindings != desired.bindings)
            {
                return Err(mismatch("engine observation belongs to a different target"));
            }
        }
        match (&self.result.state, &self.result.observation) {
            (NetworkEngineState::Installed, Some(observed))
                if observed.program_state == KubernetesProgramState::Matched
                    && observed.program_disposition == KubernetesProgramDisposition::Installed
                    && request.desired.as_ref().is_none_or(|desired| {
                        observed.program_digest.as_ref() == Some(&desired.expected_program_digest)
                    }) =>
            {
                Ok(())
            }
            (NetworkEngineState::DropAllPendingQuiescence, Some(observed))
                if observed.program_disposition == KubernetesProgramDisposition::DropAll
                    && observed.program_digest.is_some() =>
            {
                Ok(())
            }
            (NetworkEngineState::Installed | NetworkEngineState::DropAllPendingQuiescence, _) => {
                Err(mismatch(
                    "engine result is missing the required rule observation",
                ))
            }
            _ => Ok(()),
        }
    }
}

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

pub(super) fn mismatch(detail: &'static str) -> KubernetesError {
    KubernetesError::new(KubernetesReason::TargetMismatch, detail)
}
