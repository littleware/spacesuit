//! Kubernetes physical effects beneath the one shared lifecycle owner.
mod boot;
mod cleanup;
mod export;
mod facade;
mod hub;
mod materialization;
mod objects;
mod package;
mod policy;
mod process;
mod response;
mod ssh;
mod workspace;

pub use export::KubernetesWorkspaceExporter;
pub(crate) use objects::receipt as resource_receipt;

use crate::*;
use spacesuit_core::{
    backend::{
        AppServerRequest, ProviderOperation, ProviderRequestEnvelope, RuntimeEffect,
        RuntimeRecoveryObservation, RuntimeResources, RuntimeTarget,
    },
    configuration::Digest,
    host_control::Id,
};
use std::time::Duration;

#[derive(Clone)]
pub struct KubernetesRuntimeProvider {
    client: KubernetesClient,
    deployment: Deployment,
    target: KubernetesTarget,
    progress: Option<spacesuit_core::backend::RuntimeProgressRecorder<KubernetesResourceSet>>,
}

fn uninspected_recovery(
    resources: KubernetesResourceSet,
) -> RuntimeRecoveryObservation<KubernetesResourceSet> {
    RuntimeRecoveryObservation {
        resources,
        services: None,
        hub_attachment_required: false,
    }
}

impl KubernetesRuntimeProvider {
    fn recovery_services(
        request: &AppServerRequest<KubernetesResourceSet>,
        runtime: &Digest,
        primary: &spacesuit_admission_supervisor::Inspection,
    ) -> Result<
        Option<spacesuit_core::codex::AppServerProcess>,
        spacesuit_core::backend::ProviderFailure,
    > {
        if runtime != &request.runtime_digest {
            return Err(failure(
                KubernetesReason::StateIncompatible,
                "current Codex runtime differs from its registration",
            )
            .into());
        }
        Self::process_observation(&request.resources, &request.instance_id, runtime, primary)
            .map_err(Into::into)
    }

    pub fn new(client: KubernetesClient, deployment: Deployment) -> Result<Self, KubernetesError> {
        deployment.validate()?;
        if client.runtime_id != deployment.runtime_id {
            return Err(failure(
                KubernetesReason::TargetMismatch,
                "runtime identity differs from the bound installation",
            ));
        }
        let target = KubernetesTarget::new(&deployment, None)?;
        Ok(Self {
            client,
            deployment,
            target,
            progress: None,
        })
    }

    fn check(&self, resources: &KubernetesResourceSet) -> Result<(), KubernetesError> {
        self.check_target(resources)?;
        self.client.check_installation(&self.deployment)
    }

    fn check_target(&self, resources: &KubernetesResourceSet) -> Result<(), KubernetesError> {
        if resources.target_fingerprint() != self.target.fingerprint() {
            return Err(failure(
                KubernetesReason::TargetMismatch,
                "environment belongs to another runtime",
            ));
        }
        Ok(())
    }

    fn record_progress(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
    ) -> Result<(), KubernetesError> {
        if let Some(record) = &self.progress {
            record(effect, resources).map_err(|_| {
                failure(
                    KubernetesReason::StateIncompatible,
                    "Controller could not retain physical effect progress",
                )
            })?;
        }
        Ok(())
    }

    fn check_retained_binding(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
    ) -> Result<(), KubernetesError> {
        let backend = self.deployment.backend_configuration()?;
        // Retained effects keep the accepted environment plan across compatible
        // Controller/Hub upgrades. Creation still checks the entire deployment
        // in objects::build; an existing environment binds the installation and
        // qualification, not the system images that happen to serve it now.
        if resources.target_fingerprint() != self.target.fingerprint()
            || effect.plan.provider_binding().is_none_or(|binding| {
                binding.backend.runtime_id != backend.runtime_id
                    || binding.backend.system_namespace != backend.system_namespace
                    || binding.backend.workload_namespace != backend.workload_namespace
                    || binding.qualification_digest
                        != self.deployment.default_runtime.qualification_digest
            })
        {
            return Err(failure(
                KubernetesReason::TargetMismatch,
                "effect plan belongs to another qualified runtime",
            ));
        }
        Ok(())
    }

    fn effect_request(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
        kind: ProviderOperation,
        authorization: Option<Id>,
    ) -> Result<ProviderRequestEnvelope, KubernetesError> {
        self.check_retained_binding(effect, resources)?;
        let owner = &handle(resources, ResourceKind::StatefulSet, ResourceScope::Compute)?.owner;
        let creates = matches!(
            kind,
            ProviderOperation::Create | ProviderOperation::Reconcile
        );
        let extension = KubernetesProviderRequestExtension {
            kind: KubernetesRequestKind::KubernetesRequest,
            runtime_id: self.deployment.runtime_id.clone(),
            namespace: self.deployment.workload_namespace.clone(),
            environment: Some(EnvironmentSelection {
                session: resources.environment_instance_id().clone(),
                generation: owner.generation,
                creation_idempotency_key: owner.creation_idempotency_key.clone(),
            }),
            image_digest: creates
                .then(|| ImagePin::new(resources.image().as_str()))
                .transpose()?,
            source_bindings: creates.then(Vec::new),
            resources: resources.owned_handles().cloned().collect(),
        };
        let invalid = || {
            failure(
                KubernetesReason::StateIncompatible,
                "effect envelope is not valid for this environment",
            )
        };
        let mut request = ProviderRequestEnvelope::new(
            spacesuit_core::backend::ProviderKind::Kubernetes,
            kind,
            effect.operation_id.clone(),
            effect.idempotency_key.clone(),
            resources.project_id().clone(),
            resources.environment_id().clone(),
            self.target.fingerprint().clone(),
            Some(effect.plan),
            authorization,
        )
        .map_err(|_| invalid())?;
        request.seal(&extension).map_err(|_| invalid())?;
        extension.validate_for(&request, &self.deployment)?;
        Ok(request)
    }

    fn selected(&self, resources: &KubernetesResourceSet) -> Result<PodSelection, KubernetesError> {
        self.check(resources)?;
        let handle = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        let pods: kube::Api<k8s_openapi::api::core::v1::Pod> = kube::Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let pod = self.client.call(
            "read owned environment boot",
            false,
            pods.get(handle.name.as_str()),
        )?;
        self.select_owned_pod(resources, pod)
    }

    fn select_owned_pod(
        &self,
        resources: &KubernetesResourceSet,
        pod: k8s_openapi::api::core::v1::Pod,
    ) -> Result<PodSelection, KubernetesError> {
        let handle = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        handle.observe(&self.deployment, &pod.metadata)?;
        let current = crate::transport::select(
            &self.deployment,
            &self.deployment.workload_namespace,
            pod,
            &ObjectName::new("environment")?,
        )?;
        if current.uid != handle.uid
            || resources.physical().is_some_and(|physical| {
                physical.container_id != current.container_id
                    || physical.restart_count != current.restart_count as u32
            })
        {
            return Err(failure(
                KubernetesReason::TargetMismatch,
                "environment boot changed",
            ));
        }
        Ok(current)
    }

    fn captured(
        &self,
        selected: &PodSelection,
        argv: &[String],
        input: zeroize::Zeroizing<Vec<u8>>,
        maximum: usize,
        timeout: Duration,
    ) -> Result<spacesuit_core::backend::CapturedExecResult, KubernetesError> {
        self.client.exec_captured(
            &self.deployment,
            selected,
            argv,
            input,
            maximum,
            timeout,
            spacesuit_core::process::CancellationToken::default(),
        )
    }

    pub fn inspect_environment(
        &self,
        effect: &RuntimeEffect<'_>,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        self.effect_request(effect, resources, ProviderOperation::Inspect, None)?;
        self.observe_environment(resources)
    }

    pub(super) fn observe_environment(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, KubernetesError> {
        self.observe_environment_with_programs(resources, None, None)
            .map(|observation| observation.resources)
    }

    fn observe_environment_with_programs(
        &self,
        resources: &KubernetesResourceSet,
        programs: Option<&boot::MatchedPrograms>,
        request: Option<&AppServerRequest<KubernetesResourceSet>>,
    ) -> Result<RuntimeRecoveryObservation<KubernetesResourceSet>, KubernetesError> {
        self.check_target(resources)?;
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        let primary = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        let Some(pod) = observation.pod(primary)? else {
            let workload = handle(resources, ResourceKind::StatefulSet, ResourceScope::Compute)?;
            let workloads: kube::Api<k8s_openapi::api::apps::v1::StatefulSet> =
                kube::Api::namespaced(
                    self.client.api.clone(),
                    self.deployment.workload_namespace.name.as_str(),
                );
            let current = self.client.call(
                "observe retained compute intent",
                false,
                workloads.get(workload.name.as_str()),
            )?;
            let observed_workload = workload.observe(&self.deployment, &current.metadata)?;
            if !objects::compute_stopped(&current) {
                return Err(failure(
                    KubernetesReason::SchedulingBlocked,
                    "environment compute stop is not confirmed",
                ));
            }
            for policy in resources
                .handles()
                .iter()
                .filter(|handle| handle.scope == ResourceScope::PolicyPod)
            {
                if observation.resource(policy)?.is_some() {
                    return Err(failure(
                        KubernetesReason::FencingRequired,
                        "policy compute stop is not confirmed",
                    ));
                }
            }
            for resource in resources
                .handles()
                .iter()
                .filter(|resource| resource.kind != ResourceKind::Pod)
            {
                if observation.resource(resource)?.is_none() {
                    return Err(failure(
                        KubernetesReason::ResourceConflict,
                        "retained environment resource is absent",
                    ));
                }
            }
            if observation.pod(primary)?.is_some() {
                return Err(failure(
                    KubernetesReason::FencingRequired,
                    "environment compute stop is not confirmed",
                ));
            }
            let halt = Digest::of_json(&serde_json::json!({
                "absentPod": primary, "zeroReplicaWorkload": observed_workload,
                "admittedBoot": resources.compute_instance_id(),
            }))
            .map_err(|_| {
                failure(
                    KubernetesReason::StateIncompatible,
                    "halt evidence is invalid",
                )
            })?;
            let mut stopped = boot::record_quiescence(resources, Some(halt))?;
            stopped.record_stopped();
            observation.finish()?;
            return Ok(uninspected_recovery(stopped));
        };
        let selected = self.select_owned_pod(resources, pod)?;
        let (selected, primary, network) = self.inspect_selected_primary(
            resources,
            spacesuit_core::backend::RuntimeTransportAccess::New,
            programs,
            selected,
            &observation,
        )?;
        let runtime = self.active_runtime_in(resources, &selected, &observation)?;
        // Capture services from this exact supervisor/runtime read, before
        // physical() consumes it. Historical protection fields are never used.
        let services = request
            .map(|request| Self::recovery_services(request, &runtime.runtime_digest, &primary));
        let physical = self.physical(resources, &selected, primary, &runtime, network)?;
        let handles = resources
            .handles()
            .iter()
            .map(|resource| {
                observation.resource(resource)?.ok_or_else(|| {
                    failure(
                        KubernetesReason::ResourceConflict,
                        "environment resource is absent",
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        observation.check_pod(&selected)?;
        observation.finish()?;
        let resources = resources.observed(KubernetesProviderResponseExtension {
            kind: ProviderResponseKind::KubernetesResponse,
            runtime_id: self.deployment.runtime_id.clone(),
            namespace: self.deployment.workload_namespace.clone(),
            observation: ObservationState::Present,
            resources: handles,
            application_ready: physical.supports_readiness(),
            reason: None,
            physical: Some(physical),
            deletions: Vec::new(),
        })?;
        Ok(RuntimeRecoveryObservation {
            resources,
            services,
            hub_attachment_required: false,
        })
    }
}

fn handle(
    resources: &KubernetesResourceSet,
    kind: ResourceKind,
    scope: ResourceScope,
) -> Result<&ResourceHandle, KubernetesError> {
    resources
        .handles()
        .iter()
        .find(|handle| handle.kind == kind && handle.scope == scope)
        .ok_or_else(|| {
            failure(
                KubernetesReason::ResourceConflict,
                "required owned resource is absent",
            )
        })
}

fn failure(reason: KubernetesReason, detail: &'static str) -> KubernetesError {
    KubernetesError::new(reason, detail)
}

fn after_mutation(mut error: KubernetesError) -> KubernetesError {
    error.may_have_mutated = true;
    error
}

fn timestamp() -> Result<spacesuit_core::network_control::Timestamp, KubernetesError> {
    spacesuit_core::network_control::Timestamp::new(jiff::Timestamp::now().to_string()).map_err(
        |_| {
            failure(
                KubernetesReason::StateIncompatible,
                "observation time is invalid",
            )
        },
    )
}
