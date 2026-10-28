//! Exact workload ownership and ordinary Kubernetes deletion beneath the
//! shared Controller's preview and operation journal.
use super::*;
use k8s_openapi::api::{
    apps::v1::StatefulSet,
    core::v1::{ConfigMap, PersistentVolumeClaim, Pod, Service},
};
use kube::{Api, Resource, api::ListParams};
use spacesuit_core::{
    backend::{DeletionObservation, DeletionOutcome, RuntimeEffectResponse},
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::OwnershipProof,
    operations::{DestructivePreview, ResourceObservation},
};

fn conflict() -> KubernetesError {
    failure(
        KubernetesReason::ResourceConflict,
        "cleanup ownership or quiescence does not match",
    )
}

impl KubernetesRuntimeProvider {
    /// Labels only narrow this read. Every returned object must carry the
    /// exact runtime, namespace, logical owner and closed receipt annotations.
    fn environment_handles(
        &self,
        project: &Id,
        environment: &Id,
    ) -> Result<Vec<ResourceHandle>, KubernetesError> {
        self.client.check_installation(&self.deployment)?;
        let params = ListParams::default().limit(256).labels(&format!(
            "{}={},spacesuit.dev/project={},spacesuit.dev/environment={}",
            crate::installation::RUNTIME_LABEL,
            resource_label(&self.deployment.runtime_id),
            resource_label(project),
            resource_label(environment),
        ));
        let mut handles = Vec::new();
        macro_rules! collect {
            ($type:ty, $kind:ident) => {{
                let api: Api<$type> = Api::namespaced(
                    self.client.api.clone(),
                    self.deployment.workload_namespace.name.as_str(),
                );
                let listed = self.client.call(
                    "observe environment cleanup ownership",
                    false,
                    api.list(&params),
                )?;
                if listed
                    .metadata
                    .continue_
                    .as_ref()
                    .is_some_and(|value| !value.is_empty())
                {
                    return Err(conflict());
                }
                for object in listed.items {
                    let receipt =
                        objects::receipt(&self.deployment, ResourceKind::$kind, object.meta())?;
                    if receipt.owner.project_id != *project
                        || receipt.owner.environment_id != *environment
                    {
                        return Err(conflict());
                    }
                    handles.push(receipt);
                }
            }};
        }
        collect!(StatefulSet, StatefulSet);
        collect!(Pod, Pod);
        collect!(PersistentVolumeClaim, PersistentVolumeClaim);
        collect!(Service, Service);
        collect!(ConfigMap, ConfigMap);
        self.client.check_installation(&self.deployment)?;
        if handles.len() > 256 {
            return Err(conflict());
        }
        Ok(handles)
    }

    fn creation_handles(
        &self,
        project: &Id,
        instance: &EnvironmentInstanceId,
        effects: &[(Id, Id)],
    ) -> Result<Vec<ResourceHandle>, KubernetesError> {
        let environment =
            Id::new(derive_environment_id(project.as_str(), instance).map_err(|_| conflict())?)
                .map_err(|_| conflict())?;
        let handles = self.environment_handles(project, &environment)?;
        if handles.iter().any(|handle| {
            !effects
                .iter()
                .any(|(_, key)| handle.owner.creation_idempotency_key.as_ref() == Some(key))
        }) {
            return Err(conflict());
        }
        Ok(handles)
    }

    pub fn preview_creation_resources(
        &self,
        project: &Id,
        instance: &EnvironmentInstanceId,
        effects: &[(Id, Id)],
    ) -> Result<Vec<OwnershipProof>, KubernetesError> {
        let mut proofs = self
            .creation_handles(project, instance, effects)?
            .iter()
            .map(|handle| {
                // Before a complete environment receipt exists, the shared
                // journal's exact creation key supplies its cleanup nonce.
                handle.ownership_proof(
                    handle
                        .owner
                        .creation_idempotency_key
                        .as_ref()
                        .ok_or_else(conflict)?,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        proofs.sort_by(|left, right| left.resource_id.cmp(&right.resource_id));
        Ok(proofs)
    }

    pub fn remove_creation_resources(
        &self,
        project: &Id,
        instance: &EnvironmentInstanceId,
        effects: &[(Id, Id)],
        progress: Option<&KubernetesResourceSet>,
    ) -> Result<(), KubernetesError> {
        if let Some(progress) = progress {
            self.check(progress)?;
            if progress.project_id() != project
                || progress.environment_instance_id() != instance
                || progress.handles().iter().any(|handle| {
                    !effects
                        .iter()
                        .any(|(_, key)| handle.owner.creation_idempotency_key.as_ref() == Some(key))
                })
            {
                return Err(conflict());
            }
        }
        let handles = self.creation_handles(project, instance, effects)?;
        let mut changed = false;
        (|| {
            for workload in handles
                .iter()
                .filter(|handle| handle.kind == ResourceKind::StatefulSet)
            {
                self.client
                    .set_compute_running(&self.deployment, workload, false)?;
                changed = true;
                let _ = self.wait_compute_stopped(workload)?;
            }
            // Include any Pod created while the old StatefulSet generation
            // was still reconciling. Zero observed replicas fences that start.
            let handles = self.creation_handles(project, instance, effects)?;
            for pod in handles
                .iter()
                .filter(|handle| handle.kind == ResourceKind::Pod)
            {
                // The environment Pod is owned by the scaled StatefulSet.
                // A separate policy Pod is retired with ordinary deletion.
                if pod.scope == ResourceScope::PolicyPod {
                    self.client.delete_resource(&self.deployment, pod)?;
                    changed = true;
                }
                self.wait_resource_absent(pod)?;
            }
            if let Some(progress) = progress {
                for pod in progress
                    .handles()
                    .iter()
                    .filter(|handle| handle.kind == ResourceKind::Pod)
                {
                    self.retire_network(progress, pod)?;
                }
            }
            for handle in handles
                .iter()
                .filter(|handle| handle.kind != ResourceKind::Pod)
            {
                let outcome = self.client.delete_resource(&self.deployment, handle)?;
                changed = true;
                if outcome == DeletionOutcome::Pending {
                    self.wait_resource_absent(handle)?;
                }
            }
            // Confirm the entire creation inventory after ordinary deletion.
            if self
                .creation_handles(project, instance, effects)?
                .is_empty()
            {
                Ok(())
            } else {
                Err(failure(
                    KubernetesReason::FencingRequired,
                    "owned creation resources await ordinary deletion",
                ))
            }
        })()
        .map_err(|error| {
            if changed {
                after_mutation(error)
            } else {
                error
            }
        })
    }

    pub fn fresh_resources_absent(
        &self,
        project: &Id,
        environment: &Id,
    ) -> Result<bool, KubernetesError> {
        Ok(self.environment_handles(project, environment)?.is_empty())
    }

    pub fn observe_cleanup_resources(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        self.observe_cleanup_resources_with_programs(resources, None, None)
            .map(|observation| observation.resources)
    }

    pub(super) fn observe_cleanup_resources_with_programs(
        &self,
        resources: &KubernetesResourceSet,
        programs: Option<&super::boot::MatchedPrograms>,
        request: Option<&AppServerRequest<KubernetesResourceSet>>,
    ) -> Result<RuntimeRecoveryObservation<KubernetesResourceSet>, KubernetesError> {
        self.check(resources)?;
        let pod = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        if self
            .client
            .inspect_resource(&self.deployment, pod)?
            .is_some()
        {
            let mut observed =
                self.observe_environment_with_programs(resources, programs, request)?;
            // Only a positively identified replacement requests a journaled
            // rebind. A stopped or unreachable optional Hub does not request a
            // compute restart; restore_hub_attachment still blocks publication
            // of fresh Radio authority until the current peer is verified.
            if resources.private_control_ingress().is_some() {
                match self.client.hub_ingress(&self.deployment) {
                    Ok(ingress)
                        if observed.resources.physical().is_some_and(|physical| {
                            physical.network.binding.bindings.private_control_ingress != ingress
                        }) =>
                    {
                        return Err(failure(
                            KubernetesReason::StateIncompatible,
                            "owned Hub source changed; current boot requires network rebinding",
                        ));
                    }
                    Err(error) if request.is_some() => {
                        observed.services = Some(Err(error.into()));
                    }
                    _ => {}
                }
            }
            return Ok(observed);
        }
        let workload = handle(resources, ResourceKind::StatefulSet, ResourceScope::Compute)?;
        let api: Api<StatefulSet> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let observed_workload = if let Some(current) = self.client.call(
            "observe cleanup compute intent",
            false,
            api.get_opt(workload.name.as_str()),
        )? {
            let observed = workload.observe(&self.deployment, &current.metadata)?;
            if !objects::compute_stopped(&current) {
                return Err(failure(
                    KubernetesReason::FencingRequired,
                    "compute stop has not reconciled to zero replicas",
                ));
            }
            Some(observed)
        } else {
            None
        };
        for resource in resources.owned_handles() {
            let observed = self.client.inspect_resource(&self.deployment, resource)?;
            if resource.kind == ResourceKind::Pod && observed.is_some() {
                return Err(failure(
                    KubernetesReason::FencingRequired,
                    "owned policy compute stop is not confirmed",
                ));
            }
        }
        let halted = resources
            .admission_snapshot()
            .and_then(|admission| admission.quiescence.as_ref())
            .is_some_and(|quiescence| {
                quiescence.proof.state == spacesuit_core::network_control::QuiesceState::Stopped
            });
        let mut stopped = if resources.protection_requires_stop() && !halted {
            let workload = observed_workload.ok_or_else(|| {
                failure(
                    KubernetesReason::FencingRequired,
                    "compute halt requires exact zero-replica workload observation",
                )
            })?;
            let halt = Digest::of_json(&serde_json::json!({
                "absentPod": pod, "zeroReplicaWorkload": workload,
                "admittedBoot": resources.compute_instance_id(),
            }))
            .map_err(|_| conflict())?;
            boot::record_quiescence(resources, Some(halt))?
        } else {
            resources.clone()
        };
        stopped.record_stopped();
        Ok(uninspected_recovery(stopped))
    }

    pub fn remaining_resources(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<Vec<ResourceObservation>, KubernetesError> {
        let observed = self.observe_cleanup_resources(resources)?;
        let observations = observed.resource_observations().map_err(|_| conflict())?;
        let mut remaining = Vec::new();
        for (handle, observation) in observed.owned_handles().zip(observations) {
            if self
                .client
                .inspect_resource(&self.deployment, handle)?
                .is_some()
            {
                remaining.push(observation);
            }
        }
        Ok(remaining)
    }

    pub fn remove_environment_resources(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
        preview: &DestructivePreview,
        authorization: Id,
    ) -> Result<
        RuntimeEffectResponse<KubernetesResourceSet, Vec<DeletionObservation>>,
        KubernetesError,
    > {
        resources
            .validate_removal(preview)
            .map_err(|_| conflict())?;
        let request = self.effect_request(
            effect,
            resources,
            ProviderOperation::Remove,
            Some(authorization),
        )?;
        let observed = self.observe_cleanup_resources(resources)?;
        if !observed.compute_stopped() {
            return Err(conflict());
        }
        let mut deletions = Vec::new();
        let selected = preview
            .selected_candidates()
            .map(|candidate| {
                observed
                    .owned_handles()
                    .find(|handle| {
                        handle.ownership_proof(observed.creation_nonce()).as_ref()
                            == Ok(&candidate.ownership)
                    })
                    .ok_or_else(conflict)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut changed = false;
        (|| {
            for selected in selected {
                let mut outcome = self.client.delete_resource(&self.deployment, selected)?;
                changed |= outcome != DeletionOutcome::Absent;
                if outcome == DeletionOutcome::Pending {
                    self.wait_resource_absent(selected)?;
                    outcome = DeletionOutcome::Deleted;
                }
                deletions.push(KubernetesDeletionObservation {
                    resource: selected.clone(),
                    outcome,
                    observed_at: timestamp().map_err(after_mutation)?,
                });
            }
            let now = timestamp()?;
            let payload = deletions
                .iter()
                .map(|deletion| {
                    Ok(DeletionObservation {
                        ownership: deletion
                            .resource
                            .ownership_proof(observed.creation_nonce())?,
                        outcome: deletion.outcome,
                        observed_at: now.clone(),
                    })
                })
                .collect::<Result<Vec<_>, KubernetesError>>()?;
            // Stop has already proved this Pod absent even when compute was not
            // among the selected data scopes. Do not return a present Pod receipt.
            let pod = handle(&observed, ResourceKind::Pod, ResourceScope::Compute)?;
            if !deletions
                .iter()
                .any(|deletion| deletion.resource.uid == pod.uid)
            {
                deletions.push(KubernetesDeletionObservation {
                    resource: pod.clone(),
                    outcome: DeletionOutcome::Absent,
                    observed_at: now,
                });
            }
            self.effect_response(&request, &observed, payload, deletions)
        })()
        .map_err(|error| {
            if changed {
                after_mutation(error)
            } else {
                error
            }
        })
    }
    /// Shared import saved the durable successor before authorizing retirement.
    pub(super) fn complete_storage_transfer(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        self.check(resources)?;
        for current in resources.handles().iter().filter(|handle| {
            matches!(
                handle.kind,
                ResourceKind::StatefulSet | ResourceKind::PersistentVolumeClaim
            )
        }) {
            if self
                .client
                .inspect_resource(&self.deployment, current)?
                .is_none()
            {
                return Err(failure(
                    KubernetesReason::StorageUnavailable,
                    "storage transfer successor is absent",
                ));
            }
        }
        let mut changed = false;
        let result = (|| {
            for retired in resources.retired_claims() {
                changed |= self.client.delete_resource(&self.deployment, retired)?
                    != DeletionOutcome::Absent;
                self.wait_resource_absent(retired)?;
            }
            resources.clone().with_retired_claims(Vec::new())
        })();
        result.map_err(|error| {
            if changed {
                after_mutation(error)
            } else {
                error
            }
        })
    }
}
