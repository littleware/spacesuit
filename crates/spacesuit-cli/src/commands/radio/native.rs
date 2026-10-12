//! Thin native dispatch over a project's saved installation.
use super::*;
use spacesuit_core::backend::RuntimeServiceStatus;
use spacesuit_runtime::{
    HubAdministration, KubernetesControllerAdministration, registration::NativeTarget,
};

pub(crate) enum System {
    Docker(DockerRadioSystem),
    Kubernetes(Box<KubernetesControllerAdministration>),
}

impl System {
    pub(crate) fn selected(project: Option<&str>) -> Result<Self, CommandError> {
        let selected = if let Some(project) = project {
            runtime::registered_native_runtime(&Id::new(project)?)?
        } else if std::path::Path::new(CONFIGURATION_PATH)
            .try_exists()
            .map_err(|_| HostControlError::invalid("project configuration is unavailable"))?
        {
            Some(runtime::kubernetes::selected_runtime(
                &ConfigurationDocument::from_path(CONFIGURATION_PATH)?,
            )?)
        } else {
            None
        };
        Ok(match selected {
            Some(saved) => match saved.target {
                NativeTarget::Docker(target) => {
                    Self::Docker(DockerRadioSystem::open(target, radio_system_root()?)?)
                }
                NativeTarget::Kubernetes(target) => {
                    Self::Kubernetes(Box::new(KubernetesControllerAdministration::for_runtime(
                        &spacesuit_core::operations::NamedRuntime {
                            name: saved.name,
                            runtime_id: saved.runtime_id,
                            target,
                        },
                    )?))
                }
            },
            None => Self::Docker(radio_system()?),
        })
    }

    pub(super) fn ensure_hub(&self, image: Option<&str>) -> Result<(), CommandError> {
        match self {
            Self::Docker(system) => ensure_docker_radio_system(system, image),
            Self::Kubernetes(system) => {
                installed_image(image)?;
                ensure_kubernetes_hub(system)
            }
        }
    }

    pub(super) fn hub_status(&self) -> Result<RuntimeServiceStatus, CommandError> {
        match self {
            Self::Docker(system) => system.hub_status().map_err(Into::into),
            Self::Kubernetes(system) => system
                .client()
                .hub_status(system.deployment())
                .map_err(HostControlError::from)
                .map_err(Into::into),
        }
    }

    pub(super) fn stop_hub(&self) -> Result<(), CommandError> {
        match self {
            Self::Docker(system) => system.stop_hub().map_err(Into::into),
            Self::Kubernetes(system) => system
                .client()
                .stop_hub(system.deployment())
                .map_err(HostControlError::from)
                .map_err(Into::into),
        }
    }

    pub(crate) fn remove_hub(&self) -> Result<(), CommandError> {
        match self {
            Self::Docker(system) => system.remove_hub_runtime().map_err(Into::into),
            // Kubernetes stop removes the Pod and retains its exact workload/claim.
            Self::Kubernetes(_) => self.stop_hub(),
        }
    }

    pub(super) fn controller_status(&self) -> Result<RuntimeServiceStatus, CommandError> {
        match self {
            Self::Docker(system) => system.runtime_controller_status().map_err(Into::into),
            Self::Kubernetes(system) => system
                .client()
                .controller_status(system.deployment())
                .map_err(HostControlError::from)
                .map_err(Into::into),
        }
    }

    pub(super) fn ensure_controller(&self, image: Option<&str>) -> Result<(), CommandError> {
        match self {
            Self::Docker(system) => system.ensure_runtime_controller(image).map_err(Into::into),
            Self::Kubernetes(system) => {
                installed_image(image)?;
                system.ensure_controller().map_err(Into::into)
            }
        }
    }

    pub(super) fn stop_controller(&self) -> Result<(), CommandError> {
        match self {
            Self::Docker(system) => system.stop_runtime_controller().map_err(Into::into),
            Self::Kubernetes(system) => system
                .client()
                .stop_controller(system.deployment())
                .map_err(HostControlError::from)
                .map_err(Into::into),
        }
    }

    pub(crate) fn remove_controller(&self) -> Result<(), CommandError> {
        match self {
            Self::Docker(system) => system.remove_runtime_controller().map_err(Into::into),
            Self::Kubernetes(_) => self.stop_controller(),
        }
    }

    pub(crate) fn runtime_id(&self) -> Option<&Id> {
        match self {
            Self::Docker(_) => None,
            Self::Kubernetes(system) => Some(&system.deployment().runtime_id),
        }
    }
}

impl HubAdministration for System {
    fn exchange_hub(
        &self,
        action: &'static str,
        body: Zeroizing<Vec<u8>>,
    ) -> Result<Vec<u8>, HostControlError> {
        match self {
            Self::Docker(system) => system.exchange_hub(action, body),
            Self::Kubernetes(system) => system.exchange_hub(action, body),
        }
    }
}

fn installed_image(image: Option<&str>) -> Result<(), CommandError> {
    if image.is_some() {
        return Err(HostControlError::invalid(
            "Kubernetes uses verified installation images; update them with spacesuit runtime add",
        )
        .into());
    }
    Ok(())
}

pub(super) fn ensure_kubernetes_hub(
    system: &KubernetesControllerAdministration,
) -> Result<(), CommandError> {
    system.ensure_hub()?;
    // Check the Hub itself. Its independent start never depends on a live Controller.
    let observed = hub_json::<Value>(system, "status", None)?;
    if !observed.ok || !matches!(observed.result, Some(HubAdminResult::Status { .. })) {
        return Err(HostControlError::backend_failure(false).into());
    }
    Ok(())
}
