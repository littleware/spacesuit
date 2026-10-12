//! The shared publishers supply their bounded commands and private stdin;
//! this adapter supplies fresh physical admission and authenticated API exec.
use super::*;
use spacesuit_core::{
    backend::{CapturedExecResult, ProviderFailure, RuntimeTransportAccess},
    host_control::WorkloadGate,
    projections::{
        AuthenticationSnapshot, ContextInjectionFile, ProjectionFile, ProjectionFileRecord,
        SecretBytes, materialize,
    },
};

impl KubernetesRuntimeProvider {
    pub fn reconcile_codex_managed_requirements(
        &self,
        resources: &KubernetesResourceSet,
        requirements: Option<spacesuit_core::projections::PreparedManagedCodexRequirements>,
    ) -> Result<(), ProviderFailure> {
        materialize::reconcile_managed_requirements(requirements, &mut |_, argv, input| {
            let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
            self.package_command(
                &selected,
                argv,
                true,
                input.map_or_else(Default::default, SecretBytes::into_zeroizing),
                Duration::from_secs(30),
            )
            .map_err(Into::into)
        })
    }

    fn materialization_command(
        &self,
        resources: &KubernetesResourceSet,
        _gate: WorkloadGate,
        argv: Vec<String>,
        input: Option<SecretBytes>,
    ) -> Result<CapturedExecResult, ProviderFailure> {
        // No publication can use the retained-transport exception. This also
        // permits the intentionally drained Codex process during auth refresh.
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        self.captured(
            &selected,
            &argv,
            input.map_or_else(Default::default, SecretBytes::into_zeroizing),
            4 * 1024 * 1024,
            Duration::from_secs(60),
        )
        .map_err(Into::into)
    }

    pub fn reconcile_projection_files(
        &self,
        resources: &KubernetesResourceSet,
        previous: &[ProjectionFileRecord],
        files: Vec<ProjectionFile>,
    ) -> Result<Vec<ProjectionFileRecord>, ProviderFailure> {
        materialize::reconcile_files(
            resources.primary_ownership(),
            previous,
            files,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
    }

    pub fn publish_generated(
        &self,
        resources: &KubernetesResourceSet,
        files: Vec<ProjectionFile>,
    ) -> Result<(), ProviderFailure> {
        materialize::publish_files(
            resources.primary_ownership(),
            files,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
        .map(|_| ())
    }

    pub fn publish_context_injection(
        &self,
        resources: &KubernetesResourceSet,
        files: Vec<ContextInjectionFile>,
    ) -> Result<(), ProviderFailure> {
        materialize::publish_context(
            resources.primary_ownership(),
            resources.workspace_id(),
            files,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
        .map(|_| ())
    }

    pub fn authentication_matches(
        &self,
        resources: &KubernetesResourceSet,
        snapshot: &AuthenticationSnapshot,
    ) -> Result<bool, ProviderFailure> {
        materialize::authentication_matches(
            resources.runtime_user(),
            snapshot,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
    }

    pub fn has_authentication(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<bool, ProviderFailure> {
        materialize::has_authentication(resources.runtime_user(), &mut |gate, argv, input| {
            self.materialization_command(resources, gate, argv, input)
        })
    }

    pub fn publish_authentication(
        &self,
        resources: &KubernetesResourceSet,
        snapshot: AuthenticationSnapshot,
    ) -> Result<(), ProviderFailure> {
        materialize::publish_authentication(
            resources.primary_ownership(),
            resources.runtime_user(),
            snapshot,
            &mut |gate, argv, input| self.materialization_command(resources, gate, argv, input),
        )
        .map(|_| ())
    }
}
