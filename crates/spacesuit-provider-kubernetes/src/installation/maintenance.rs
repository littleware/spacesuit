//! Reuse the installed Controller Pod and retained claim for offline cleanup.
use super::{
    CONTROLLER,
    control::unavailable,
    objects,
    workloads::{CONTROLLER_COMMAND, MAINTENANCE_COMMAND},
};
use crate::{Deployment, KubernetesClient, KubernetesError, KubernetesReason};
use k8s_openapi::api::{apps::v1::StatefulSet, core::v1::Pod};
use kube::Api;
use std::time::{Duration, Instant};

pub(super) fn maintenance(workload: &StatefulSet) -> bool {
    workload
        .spec
        .as_ref()
        .and_then(|spec| spec.template.spec.as_ref())
        .and_then(|pod| pod.containers.first())
        .and_then(|container| container.command.as_deref())
        .is_some_and(|command| command == MAINTENANCE_COMMAND)
}

pub(super) fn require_controller_workload(
    deployment: &Deployment,
    workload: &StatefulSet,
) -> Result<(), KubernetesError> {
    objects::require_owned(&workload.metadata, deployment, &deployment.system_namespace)?;
    let spec = workload.spec.as_ref().ok_or_else(unavailable)?;
    let pod = spec.template.spec.as_ref().ok_or_else(unavailable)?;
    if !(0..=1).contains(&spec.replicas.unwrap_or(1))
        || pod.containers.len() != 1
        || pod.containers[0].name != CONTROLLER
        || pod.containers[0].image.as_deref() != Some(deployment.images.controller.as_str())
        || pod.containers[0]
            .command
            .as_deref()
            .is_none_or(|command| command != CONTROLLER_COMMAND && command != MAINTENANCE_COMMAND)
    {
        return Err(unavailable());
    }
    Ok(())
}

impl KubernetesClient {
    /// Inspect the bound Controller intent without starting or changing a Pod.
    pub fn controller_in_maintenance(
        &self,
        deployment: &Deployment,
    ) -> Result<bool, KubernetesError> {
        Ok(maintenance(&self.removal_controller(deployment)?))
    }

    /// Setup can restart the retained Controller only after the prior Pod is
    /// absent. The retained claim and StatefulSet identity remain unchanged.
    pub fn start_controller(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        self.require_setup_available(&deployment.system_namespace)?;
        let current = self.removal_controller(deployment)?;
        if !maintenance(&current)
            && current.spec.as_ref().ok_or_else(unavailable)?.replicas == Some(1)
        {
            return Ok(());
        }
        self.stop_controller(deployment)?;
        let stopped = self.removal_controller(deployment)?;
        if stopped.metadata.uid != current.metadata.uid
            || stopped.spec.as_ref().ok_or_else(unavailable)?.replicas != Some(0)
        {
            return Err(unavailable());
        }
        self.require_setup_available(&deployment.system_namespace)?;
        self.write_removal_controller(deployment, &stopped, true, false)?;
        Ok(())
    }

    fn removal_controller(&self, deployment: &Deployment) -> Result<StatefulSet, KubernetesError> {
        self.check_installation(deployment)?;
        let api: Api<StatefulSet> =
            Api::namespaced(self.api.clone(), deployment.system_namespace.name.as_str());
        let workload = self.call("read removal Controller", false, api.get(CONTROLLER))?;
        require_controller_workload(deployment, &workload)?;
        self.check_installation(deployment)?;
        Ok(workload)
    }

    fn write_removal_controller(
        &self,
        deployment: &Deployment,
        current: &StatefulSet,
        running: bool,
        maintenance: bool,
    ) -> Result<StatefulSet, KubernetesError> {
        let mut desired = current.clone();
        let spec = desired.spec.as_mut().ok_or_else(unavailable)?;
        spec.replicas = Some(i32::from(running));
        let command = if maintenance {
            &MAINTENANCE_COMMAND[..]
        } else {
            &CONTROLLER_COMMAND[..]
        };
        spec.template
            .spec
            .as_mut()
            .ok_or_else(unavailable)?
            .containers[0]
            .command = Some(
            command
                .iter()
                .map(|argument| (*argument).to_owned())
                .collect(),
        );
        desired.status = None;
        desired.metadata.managed_fields = None;
        objects::patch_owned(
            self,
            deployment,
            &deployment.system_namespace,
            &Api::namespaced(self.api.clone(), deployment.system_namespace.name.as_str()),
            &desired,
            current,
        )
    }

    /// Close ordinary local/remote admission and observe the old writer gone
    /// before starting the same Pod in a mode that has no server or recovery loop.
    /// An interrupted removal resumes this mode without restarting the server.
    pub fn start_controller_maintenance(
        &self,
        deployment: &Deployment,
    ) -> Result<(), KubernetesError> {
        let current = self.removal_controller(deployment)?;
        let was_maintenance = maintenance(&current);
        if !was_maintenance {
            self.stop_controller(deployment)?;
        }
        let stopped = self.removal_controller(deployment)?;
        if stopped.metadata.uid != current.metadata.uid
            || (!was_maintenance
                && stopped.spec.as_ref().ok_or_else(unavailable)?.replicas != Some(0))
        {
            return Err(unavailable());
        }
        if !was_maintenance || stopped.spec.as_ref().ok_or_else(unavailable)?.replicas != Some(1) {
            self.write_removal_controller(deployment, &stopped, true, true)?;
        }
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            match self.select_controller(deployment, true) {
                Ok(_) => return Ok(()),
                Err(error) if Instant::now() >= deadline => return Err(error),
                Err(error)
                    if !matches!(
                        error.reason,
                        KubernetesReason::StateIncompatible | KubernetesReason::TargetMismatch
                    ) =>
                {
                    return Err(error);
                }
                Err(_) => std::thread::sleep(Duration::from_millis(250)),
            }
        }
    }

    /// Stop either Controller mode and prove the retained claim has no Pod writer.
    pub fn stop_controller(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        let current = self.removal_controller(deployment)?;
        let spec = current.spec.as_ref().ok_or_else(unavailable)?;
        if spec.replicas.unwrap_or(1) != 0 {
            self.write_removal_controller(deployment, &current, false, maintenance(&current))?;
        }
        self.wait_system_stopped(deployment, &current)
    }

    /// Stop the independent Hub and wait for its retained-state writer to exit.
    pub fn stop_hub(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        if !deployment.radio_enabled {
            return Ok(());
        }
        self.check_installation(deployment)?;
        let api: Api<StatefulSet> =
            Api::namespaced(self.api.clone(), deployment.system_namespace.name.as_str());
        let current = self.call("read Hub before removal", false, api.get("hub"))?;
        objects::require_owned(&current.metadata, deployment, &deployment.system_namespace)?;
        let replicas = current
            .spec
            .as_ref()
            .ok_or_else(unavailable)?
            .replicas
            .unwrap_or(1);
        if !(0..=1).contains(&replicas) {
            return Err(unavailable());
        }
        if replicas != 0 {
            let mut desired = current.clone();
            desired.spec.as_mut().ok_or_else(unavailable)?.replicas = Some(0);
            desired.status = None;
            desired.metadata.managed_fields = None;
            objects::patch_owned(
                self,
                deployment,
                &deployment.system_namespace,
                &api,
                &desired,
                &current,
            )?;
        }
        self.wait_system_stopped(deployment, &current)
    }

    fn wait_system_stopped(
        &self,
        deployment: &Deployment,
        original: &StatefulSet,
    ) -> Result<(), KubernetesError> {
        let name = original.metadata.name.as_deref().ok_or_else(unavailable)?;
        let api: Api<StatefulSet> =
            Api::namespaced(self.api.clone(), deployment.system_namespace.name.as_str());
        let pods: Api<Pod> =
            Api::namespaced(self.api.clone(), deployment.system_namespace.name.as_str());
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            self.check_installation(deployment)?;
            let observed = self.call("confirm stopped system workload", false, api.get(name))?;
            objects::require_owned(&observed.metadata, deployment, &deployment.system_namespace)?;
            if observed.metadata.uid != original.metadata.uid
                || observed.spec.as_ref().ok_or_else(unavailable)?.replicas != Some(0)
            {
                return Err(unavailable());
            }
            if crate::resources::compute_stopped(&observed)
                && self
                    .call(
                        "confirm stopped system Pod absence",
                        false,
                        pods.get_opt(&format!("{name}-0")),
                    )?
                    .is_none()
            {
                self.check_installation(deployment)?;
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(KubernetesError::new(
                    KubernetesReason::FencingRequired,
                    "system service writer has not been confirmed stopped",
                ));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}
