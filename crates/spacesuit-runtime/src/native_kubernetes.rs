//! Native capture for a saved cluster. Lifecycle and prepared-project ownership
//! remain in the same shared Controller implementation used by Docker.
use crate::{KubernetesControllerAdministration, PreparedProject};
use spacesuit_core::{
    backend::ContainerImage,
    configuration::{ConfigurationDocument, ConfigurationError},
    environment::{compose_default_image_reference, compose_project_image_reference},
    host_control::HostControlError,
    operations::{NamedRuntime, TargetArchitecture},
    projections::{ProjectionError, prepare_live_mounts},
    workspace::WorkspaceError,
};
use spacesuit_provider_kubernetes::{ImagePin, KubernetesRuntimeProvider, KubernetesTarget};
use std::path::Path;

pub fn prepare_project<E>(
    root: &Path,
    configuration: ConfigurationDocument,
    runtime: &NamedRuntime<KubernetesTarget>,
    rebuild: bool,
) -> Result<(PreparedProject, KubernetesControllerAdministration), E>
where
    E: From<ConfigurationError>
        + From<ProjectionError>
        + From<WorkspaceError>
        + From<HostControlError>,
{
    prepare_project_with_image_resolver(
        root,
        configuration,
        runtime,
        rebuild,
        crate::installation::resolve_image,
    )
}

pub(crate) fn prepare_project_with_image_resolver<E>(
    root: &Path,
    configuration: ConfigurationDocument,
    runtime: &NamedRuntime<KubernetesTarget>,
    rebuild: bool,
    resolve_image: impl FnOnce(&str, TargetArchitecture) -> Result<ImagePin, HostControlError>,
) -> Result<(PreparedProject, KubernetesControllerAdministration), E>
where
    E: From<ConfigurationError>
        + From<ProjectionError>
        + From<WorkspaceError>
        + From<HostControlError>,
{
    if rebuild {
        return Err(HostControlError::invalid(
            "Kubernetes does not build project images; publish the selected image before registration",
        ).into());
    }
    let system = KubernetesControllerAdministration::for_runtime(runtime)?;
    let deployment = system.deployment();
    system
        .client()
        .require_setup_available(&deployment.system_namespace)
        .map_err(HostControlError::from)?;
    if configuration.radio_enabled() && !deployment.radio_enabled {
        return Err(HostControlError::invalid(
            "this project requires Radio; provision the named runtime with --radio",
        )
        .into());
    }
    let reference = if configuration.compose_build_enabled() {
        compose_project_image_reference(configuration.project_id())
    } else {
        compose_default_image_reference(root)?
    };
    let configuration = configuration.with_kubernetes_backend(
        &deployment
            .backend_configuration()
            .map_err(HostControlError::from)?,
    )?;
    let mounts = prepare_live_mounts(&configuration, root)?;
    let sources = system
        .client()
        .prepare_source_bindings(deployment, &mounts)
        .map_err(HostControlError::from)?;
    let discovery = system
        .client()
        .discover_runtime(deployment)
        .map_err(HostControlError::from)?;
    let binding = discovery
        .plan_binding(deployment, &sources)
        .map_err(HostControlError::from)?;
    let mut provider = KubernetesRuntimeProvider::new(system.client().clone(), deployment.clone())
        .map_err(HostControlError::from)?;
    let normal = !configuration.network_control_enabled();
    let (project, ()) = crate::preparation::prepare_project(
        root,
        configuration,
        runtime,
        &mut provider,
        Some(&binding),
        |_| {
            let image = ContainerImage::new(
                resolve_image(&reference, deployment.architecture())?.as_str(),
            )?;
            let layout = normal
                .then(|| {
                    crate::installation::inspect_image_root_layout(
                        &image,
                        deployment.architecture(),
                    )
                })
                .transpose()?;
            Ok::<_, E>((image, false, layout))
        },
        || Ok((deployment.quotas, ())),
    )?;
    if project.projections.mounts != mounts {
        return Err(HostControlError::backend_rejected(
            "selected live sources changed during project preparation",
        )
        .into());
    }
    Ok((project, system))
}

/// Explicit registration is the publication boundary. Launches of registered
/// projects do not call this function and cannot overwrite renewed cluster data.
pub fn publish_sources(
    system: &KubernetesControllerAdministration,
    project: &PreparedProject,
    refresh: bool,
) -> Result<usize, HostControlError> {
    system.check_project_name_for_registration(project)?;
    let sources = system
        .client()
        .prepare_source_bindings(system.deployment(), &project.projections.mounts)?;
    if project.plan.provider_binding().is_none_or(|binding| {
        sources.digest().as_ref().ok() != Some(&binding.source_bindings_digest)
    }) {
        return Err(HostControlError::provider_contract_mismatch());
    }
    system
        .client()
        .materialize_sources(
            system.deployment(),
            &project.projections.mounts,
            &sources,
            refresh,
        )
        .map_err(Into::into)
}
