//! Shared project capture and preparation before runtime provisioning.
use crate::{
    PreparedProject,
    native_inputs::{
        NativeConfiguredSecretManager, PreparedConfiguredGitContexts,
        prepare_configured_git_contexts,
    },
};
use jiff::{SignedDuration, Timestamp};
use spacesuit_core::{
    backend::{
        ContainerImage, DevContainerAttachIdentity, RuntimeDiscovery, RuntimeProvider,
        RuntimeResources, RuntimeTarget,
    },
    configuration::{
        CompilationInputs, ConfigurationDocument, ConfigurationError, KubernetesProviderBinding,
        OperationalSelector, ResolvedPlan, compile_resolved_plan,
    },
    host_control::HostControlError,
    network_control::CodexEgressRequirement,
    operations::{NamedRuntime, TargetArchitecture},
    projections::{
        AuthenticationCapture, AuthenticationDelivery, AuthenticationSnapshot, PreparedGitContext,
        PreparedProjectionSet, ProjectionError, capture_authentication,
        compile_projection_manifest, prepare_projection_set_with_git_contexts_and_manager,
        projection_target_claims,
    },
    runtime_control::RuntimeControllerQuota,
    workspace::{WorkspaceError, prepare_workspace},
};
use std::{collections::BTreeSet, path::Path};

pub struct PreparedRuntimeProjections<D> {
    pub plan: ResolvedPlan,
    pub projections: PreparedProjectionSet,
    pub git_context_credential_ids: BTreeSet<String>,
    pub discovery: D,
}

pub fn prepare_runtime_projections<P, E>(
    provider: &mut P,
    configuration: &ConfigurationDocument,
    local_project_root: &Path,
    provider_binding: Option<&KubernetesProviderBinding>,
) -> Result<PreparedRuntimeProjections<<P::ResourceSet as RuntimeResources>::Discovery>, E>
where
    P: RuntimeProvider + ?Sized,
    E: From<ConfigurationError> + From<ProjectionError> + From<HostControlError>,
{
    let mut secret_manager = NativeConfiguredSecretManager::new(configuration);
    let PreparedConfiguredGitContexts {
        contexts: prepared_git_contexts,
        forwarded_credential_ids: git_context_credential_ids,
    } = prepare_configured_git_contexts(configuration, local_project_root, &mut secret_manager)?;
    let git_context_resolutions = prepared_git_contexts
        .iter()
        .map(PreparedGitContext::resolution)
        .collect::<Vec<_>>();
    let observed_at = Timestamp::now();
    let discovery = provider
        .discover()
        .map_err(spacesuit_core::backend::effect_failure)?;
    let valid_until = (observed_at + SignedDuration::from_mins(5)).to_string();
    let observed_at = observed_at.to_string();
    let backend = discovery.capabilities(configuration, &observed_at, &valid_until)?;
    let selector = OperationalSelector::policy_for_project(configuration.project_id())?;
    let target_claims = projection_target_claims(configuration)?;
    let plan = compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            provider_binding,
            target_claims: &target_claims,
            reserved_target_claims: &[],
            observed_now: &observed_at,
            git_context_resolutions: &git_context_resolutions,
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )?;
    let projection_manifest = compile_projection_manifest(configuration, &plan)?;
    let bound_git_contexts = prepared_git_contexts
        .into_iter()
        .map(|context| context.bind(plan.fingerprint().clone()))
        .collect();
    let projections = prepare_projection_set_with_git_contexts_and_manager(
        projection_manifest,
        local_project_root,
        bound_git_contexts,
        &mut secret_manager,
    )?;
    Ok(PreparedRuntimeProjections {
        plan,
        projections,
        git_context_credential_ids,
        discovery,
    })
}

/// Capture and validate one project before provisioning its Controller.
/// Image preparation is the provider effect; input and registration ordering
/// are identical for every runtime.
pub fn prepare_project<P, T, E>(
    project_root: &Path,
    configuration: ConfigurationDocument,
    runtime: &NamedRuntime<<P::ResourceSet as RuntimeResources>::Target>,
    provider: &mut P,
    provider_binding: Option<&KubernetesProviderBinding>,
    prepare_image: impl FnOnce(
        TargetArchitecture,
    ) -> Result<
        (
            ContainerImage,
            bool,
            Option<spacesuit_core::backend::ImageRootLayout>,
        ),
        E,
    >,
    connect: impl FnOnce() -> Result<(RuntimeControllerQuota, T), E>,
) -> Result<(PreparedProject, T), E>
where
    P: RuntimeProvider + ?Sized,
    E: From<ConfigurationError>
        + From<ProjectionError>
        + From<WorkspaceError>
        + From<HostControlError>,
{
    let PreparedRuntimeProjections {
        plan,
        mut projections,
        git_context_credential_ids,
        discovery,
    } = prepare_runtime_projections::<_, E>(
        provider,
        &configuration,
        project_root,
        provider_binding,
    )?;
    let workspace = prepare_workspace(&configuration, &plan)?;
    let workspace_credential = workspace
        .remote_intent()
        .and_then(|intent| intent.repository().credential_handle());
    projections.forwarded_secrets.retain(|secret| {
        !git_context_credential_ids.contains(secret.projection_id().as_str())
            || Some(secret.projection_id().as_str()) == workspace_credential
    });
    let (authentication, codex_egress) =
        capture_project_authentication(&configuration, &mut projections)?;
    crate::project::validate_codex_egress(
        &configuration,
        runtime.target.provider(),
        codex_egress.as_ref(),
    )?;
    let (image, codex_image_refresh_allowed, image_root_layout) =
        prepare_image(discovery.architecture())?;
    let (project_quota, connection) = connect()?;
    let project = PreparedProject {
        prepared_input_reference: Some(PreparedProject::new_input_reference()?),
        runtime_id: runtime.runtime_id.clone(),
        target_fingerprint: runtime.target.fingerprint().clone(),
        configuration,
        plan_fingerprint: plan.fingerprint().clone(),
        plan,
        image,
        image_root_layout,
        codex_image_refresh_allowed,
        workspace,
        projections,
        authentication,
        codex_egress,
        dev_container_attach: DevContainerAttachIdentity::for_project_root(project_root)?,
        project_quota,
    };
    project.validate(&project.runtime_id, &runtime.target)?;
    Ok((project, connection))
}

/// Capture authentication and its routing metadata before provider effects.
fn capture_project_authentication(
    configuration: &ConfigurationDocument,
    projections: &mut PreparedProjectionSet,
) -> Result<
    (
        Option<AuthenticationSnapshot>,
        Option<CodexEgressRequirement>,
    ),
    HostControlError,
> {
    let mut codex_egress = None;
    let authentication = match projections.authentication.take() {
        Some(intent)
            if intent.delivery() == AuthenticationDelivery::Copy
                || configuration.network_control_enabled() =>
        {
            let copy = intent.delivery() == AuthenticationDelivery::Copy;
            match capture_authentication(intent, None) {
                AuthenticationCapture::Available(snapshot) => {
                    if configuration.network_control_enabled() {
                        let mode = snapshot.codex_authentication_mode().map_err(|_| HostControlError::invalid("selected authentication mode is unavailable for network compilation"))?;
                        codex_egress = Some(
                            spacesuit_core::network_control::resolve_active_codex_egress(
                                configuration,
                                mode,
                            )
                            .map_err(|error| HostControlError::invalid(error.message))?,
                        );
                    }
                    copy.then_some(snapshot)
                }
                AuthenticationCapture::Unavailable(_) => {
                    if configuration.network_control_enabled() {
                        return Err(HostControlError::invalid(
                            "strong network registration requires the selected Codex authentication mode",
                        ));
                    }
                    eprintln!(
                        "Selected copy-auth source is unavailable; no replacement will be published and any retained environment authentication will be preserved."
                    );
                    None
                }
            }
        }
        _ => None,
    };
    Ok((authentication, codex_egress))
}
