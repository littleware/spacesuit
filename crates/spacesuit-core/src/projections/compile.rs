use std::{env, fs, path::PathBuf};

use serde_json::Value;

use crate::configuration::{
    CaseMode, ConfigurationDocument, Digest, ResolvedPlan, TargetAccess, TargetClaim, TargetKind,
    compile_target_claims,
};
use crate::host_control::Id;

use super::{
    AuthenticationDelivery, AuthenticationIntent, ProjectionDescriptor, ProjectionError,
    ProjectionManifest, ProjectionSourceKind, ProjectionTargetMechanism,
    contract::{ManagedCodexRequirementsIntent, ProjectionDeclaration},
    kubeconfig::{KUBECONFIG_PROJECTION_ID, copied_declaration},
};

const OWNER_MODULE: &str = "projections";

pub(super) struct DerivedConfiguration {
    pub(super) descriptors: Vec<ProjectionDescriptor>,
    pub(super) target_claims: Vec<TargetClaim>,
    pub(super) declarations: Vec<ProjectionDeclaration>,
    pub(super) authentication: Option<AuthenticationDeclaration>,
}

pub(super) struct AuthenticationDeclaration {
    pub(super) delivery: AuthenticationDelivery,
    pub(super) writable: bool,
    pub(super) follow_symlink: bool,
    pub(super) projection_id: String,
    pub(super) target_claim_id: String,
    pub(super) target_path: String,
    source: AuthenticationSource,
}

impl AuthenticationDeclaration {
    pub(super) fn source_path(&self) -> Result<PathBuf, ProjectionError> {
        authentication_source_path(&self.source)
    }
}

enum AuthenticationSource {
    OfficialCodexHome,
    Explicit { base: String, path: String },
}

/// Produce the exact projection-owned claims that must join every other
/// component's claims before the global accepted plan is compiled.
pub fn projection_target_claims(
    configuration: &ConfigurationDocument,
) -> Result<Vec<TargetClaim>, ProjectionError> {
    Ok(derive(configuration)?.target_claims)
}

/// Read only the selected source metadata before binding a provider plan.
/// Accepted-plan preparation repeats these same checks before any publication.
pub fn prepare_live_mounts(
    configuration: &ConfigurationDocument,
    project_root: &std::path::Path,
) -> Result<Vec<super::ProjectionMount>, ProjectionError> {
    let derived = derive(configuration)?;
    compile_target_claims(&derived.target_claims, &[])
        .map_err(|_| ProjectionError::target("live source targets collide"))?;
    let mut mounts = Vec::new();
    for declaration in &derived.declarations {
        if let ProjectionDeclaration::Mount { value, writable } = declaration {
            super::prepare::prepare_mount(
                value,
                *writable,
                project_root,
                runtime_user(configuration.resolved_value())?,
                &derived.descriptors,
                &mut mounts,
            )?;
        }
    }
    if let Some(authentication) = derived.authentication
        && authentication.delivery == AuthenticationDelivery::Live
    {
        let path = authentication_source_path(&authentication.source)?;
        mounts.push(super::source::authentication_mount(
            Id::new(authentication.projection_id)
                .map_err(|_| ProjectionError::contract("invalid authentication source identity"))?,
            Digest::of_text(&authentication.target_claim_id),
            &path,
            authentication.target_path,
            authentication.writable,
            authentication.follow_symlink,
        )?);
    }
    mounts.sort_by(|left, right| left.target_path.cmp(&right.target_path));
    Ok(mounts)
}

/// Validate transported selected inputs without reopening any host source.
/// The caller is the private registration boundary, never the Hub request path.
pub fn validate_prepared_projections(
    configuration: &ConfigurationDocument,
    prepared: &super::PreparedProjectionSet,
    plan_fingerprint: &Digest,
    authentication: Option<&super::AuthenticationSnapshot>,
) -> Result<(), ProjectionError> {
    let derived = derive(configuration)?;
    compile_target_claims(&derived.target_claims, &[])
        .map_err(|_| ProjectionError::target("prepared projection claims collide"))?;
    let claim = |id: &Id, digest: &Digest| {
        derived
            .descriptors
            .iter()
            .find(|descriptor| {
                descriptor.id == id.as_str() && descriptor.target_claim_id_digests.contains(digest)
            })
            .and_then(|_| {
                derived
                    .target_claims
                    .iter()
                    .find(|claim| Digest::of_text(&claim.claim_id) == *digest)
            })
            .ok_or_else(|| ProjectionError::target("prepared input has no declared target"))
    };
    prepared
        .files
        .iter()
        .map(|file| file.content.len())
        .chain(
            prepared
                .context_injection
                .iter()
                .map(|file| file.content.len()),
        )
        .chain(
            prepared
                .environment
                .iter()
                .map(|binding| binding.value.len()),
        )
        .chain(
            prepared
                .forwarded_secrets
                .iter()
                .map(|secret| secret.value.len()),
        )
        .chain(
            prepared
                .managed_codex_requirements
                .iter()
                .map(|file| file.content.len()),
        )
        .chain(authentication.iter().map(|snapshot| snapshot.secret.len()))
        .try_fold(0usize, |total, size| {
            total
                .checked_add(size)
                .filter(|total| *total <= 256 * 1024 * 1024)
                .ok_or_else(|| ProjectionError::source("prepared inputs exceed their byte bound"))
        })?;
    let mut targets = std::collections::BTreeSet::new();
    let mut accept_file = |target: &str| -> Result<(), ProjectionError> {
        if !safe_prepared_path(target)
            || !targets.insert(target.to_owned())
            || targets.len() > 10_000
        {
            return Err(ProjectionError::target(
                "prepared targets are invalid or repeated",
            ));
        }
        Ok(())
    };
    for mount in &prepared.mounts {
        let expected = claim(&mount.projection_id, &mount.target_claim_id_digest)?;
        let access = if mount.writable {
            TargetAccess::ReadWrite
        } else {
            TargetAccess::ReadOnly
        };
        if expected.target_kind != TargetKind::Path
            || expected.normalized_target != mount.target_path
            || expected.access != access
            || !mount.has_valid_engine_source()
            || mount.follow_symlink
                != derived.authentication.as_ref().is_some_and(|auth| {
                    auth.follow_symlink && mount.projection_id.as_str() == auth.projection_id
                })
            || (mount.follow_symlink
                && (mount.writable || mount.entry_type != Some(super::ProjectionEntryType::File)))
        {
            return Err(ProjectionError::target(
                "prepared mount differs from its declaration",
            ));
        }
        accept_file(&mount.target_path)?;
    }
    for file in &prepared.files {
        let expected = claim(&file.projection_id, &file.target_claim_id_digest)?;
        if expected.target_kind != TargetKind::Path
            || !matches!(
                expected.access,
                TargetAccess::Create | TargetAccess::Exclusive
            )
            || !(file.target_path == expected.normalized_target
                || (expected.access == TargetAccess::Create
                    && file
                        .target_path
                        .starts_with(&format!("{}/", expected.normalized_target))))
            || file.permissions > 0o777
            || (super::PERSONAL_CODEX_INSTRUCTION_FILES
                .iter()
                .any(|(id, _)| *id == file.projection_id.as_str())
                && file.permissions != 0o600)
            || file.content.expose(Digest::of_bytes) != file.integrity_digest
        {
            return Err(ProjectionError::target(
                "prepared file differs from its declaration",
            ));
        }
        accept_file(&file.target_path)?;
    }
    let mut names = std::collections::BTreeSet::new();
    for binding in &prepared.environment {
        let expected = claim(&binding.projection_id, &binding.target_claim_id_digest)?;
        if expected.target_kind != TargetKind::Namespace
            || expected.normalized_target != format!("environment:{}", binding.name)
            || !names.insert(&binding.name)
            || Digest::of_bytes(binding.value.as_bytes()) != binding.value_digest
        {
            return Err(ProjectionError::target(
                "prepared environment binding differs from its declaration",
            ));
        }
    }
    for secret in &prepared.forwarded_secrets {
        let expected = claim(&secret.projection_id, &secret.target_claim_id_digest)?;
        if expected.target_kind != TargetKind::ResourceName
            || expected.normalized_target
                != format!("secret-channel:runtime-forward:{}", secret.consumer)
            || secret.value.is_empty()
        {
            return Err(ProjectionError::target(
                "prepared secret differs from its declared consumer",
            ));
        }
    }
    if prepared.context_injection.len() > 64 {
        return Err(ProjectionError::source("too many prepared context files"));
    }
    for file in &prepared.context_injection {
        if !derived.descriptors.iter().any(|descriptor| {
            descriptor.id == file.projection_id.as_str()
                && descriptor.target_claim_id_digests.is_empty()
        }) || file.preferred_name.is_empty()
            || matches!(file.preferred_name.as_str(), "." | "..")
            || file.preferred_name.contains(['/', '\\'])
            || file.preferred_name.chars().any(char::is_control)
            || file.content.expose(Digest::of_bytes) != file.integrity_digest
        {
            return Err(ProjectionError::target(
                "prepared context differs from its declaration",
            ));
        }
    }
    match (derived.authentication, authentication) {
        (None, None) => {}
        // An unavailable copy source retains the existing target or none;
        // absence never authorizes an empty replacement or a different source.
        (Some(expected), None) if expected.delivery == AuthenticationDelivery::Copy => {}
        (Some(expected), None)
            if expected.delivery == AuthenticationDelivery::Live
                && prepared.mounts.iter().any(|mount| {
                    mount.projection_id.as_str() == expected.projection_id
                        && mount.target_path == expected.target_path
                        && mount.writable == expected.writable
                }) => {}
        (Some(expected), Some(snapshot))
            if expected.delivery == AuthenticationDelivery::Copy
                && snapshot.plan_fingerprint == *plan_fingerprint
                && expected.projection_id == snapshot.projection_id.as_str()
                && expected.target_path == snapshot.target_path
                && Digest::of_text(&expected.target_claim_id)
                    == snapshot.target_claim_id_digest
                && !snapshot.secret.is_empty()
                && snapshot.secret.expose(Digest::of_bytes) == snapshot.integrity_digest => {}
        _ => return Err(ProjectionError::authentication_unavailable()),
    }
    match (
        &prepared.managed_codex_requirements,
        configuration.codex_commit_attribution(),
    ) {
        (None, None) => {}
        (Some(prepared), Some(identity)) => {
            let expected = super::prepare::prepare_managed_codex_requirements(
                ManagedCodexRequirementsIntent::new(identity),
            )?;
            if prepared.integrity_digest != expected.integrity_digest
                || prepared.content.expose(Digest::of_bytes) != expected.integrity_digest
            {
                return Err(ProjectionError::contract(
                    "prepared managed requirements differ",
                ));
            }
        }
        _ => {
            return Err(ProjectionError::contract(
                "prepared managed requirements are incomplete",
            ));
        }
    }
    Ok(())
}

fn safe_prepared_path(path: &str) -> bool {
    path.starts_with('/')
        && path != "/"
        && path.len() <= 4096
        && !path.chars().any(char::is_control)
        && !path[1..]
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
}

/// Compile enabled projection intent only when the plan binds the exact
/// configuration and contains every globally accepted projection claim.
pub fn compile_projection_manifest(
    configuration: &ConfigurationDocument,
    plan: &ResolvedPlan,
) -> Result<ProjectionManifest, ProjectionError> {
    if !plan.binds_configuration(configuration) {
        return Err(ProjectionError::contract(
            "the accepted plan does not bind the selected configuration",
        ));
    }
    let derived = derive(configuration)?;
    let expected = compile_target_claims(&derived.target_claims, &[]).map_err(|_| {
        ProjectionError::target("projection targets are not globally collision-free")
    })?;
    if expected
        .iter()
        .any(|claim| !plan.target_claims().contains(claim))
    {
        return Err(ProjectionError::target(
            "the accepted plan is missing an exact projection target claim",
        ));
    }

    let authentication = derived
        .authentication
        .map(|declaration| resolve_authentication(declaration, plan.fingerprint().clone()))
        .transpose()?;
    Ok(ProjectionManifest {
        plan_fingerprint: plan.fingerprint().clone(),
        runtime_user: runtime_user(configuration.resolved_value())?.to_owned(),
        descriptors: derived.descriptors,
        declarations: derived.declarations,
        authentication,
        managed_codex_requirements: configuration
            .codex_commit_attribution()
            .map(ManagedCodexRequirementsIntent::new),
    })
}

/// Read transported delivery metadata without resolving the original host source.
pub fn configured_authentication_delivery(
    configuration: &ConfigurationDocument,
) -> Result<Option<AuthenticationDelivery>, ProjectionError> {
    Ok(derive(configuration)?
        .authentication
        .map(|intent| intent.delivery))
}

/// Resolve only the configured authentication source against an already
/// accepted environment plan identity. This performs no source-byte read and
/// grants nothing; callers must separately prove the configuration digest is
/// the one recorded for that accepted plan before materialization.
pub fn configured_authentication_intent(
    configuration: &ConfigurationDocument,
    plan_fingerprint: Digest,
) -> Result<Option<AuthenticationIntent>, ProjectionError> {
    derive(configuration)?
        .authentication
        .map(|declaration| resolve_authentication(declaration, plan_fingerprint))
        .transpose()
}

/// Reconstruct the projection manifest for the exact configuration digest
/// retained with an accepted environment record. This is intentionally
/// narrower than plan compilation: it cannot accept configuration drift or
/// introduce target claims that were not part of that unchanged document.
pub fn compile_recorded_projection_manifest(
    configuration: &ConfigurationDocument,
    plan_fingerprint: Digest,
    recorded_configuration_digest: &Digest,
) -> Result<ProjectionManifest, ProjectionError> {
    if configuration.configuration_digest() != recorded_configuration_digest {
        return Err(ProjectionError::contract(
            "the recorded plan does not bind the selected configuration",
        ));
    }
    let derived = derive(configuration)?;
    let authentication = derived
        .authentication
        .map(|declaration| resolve_authentication(declaration, plan_fingerprint.clone()))
        .transpose()?;
    Ok(ProjectionManifest {
        plan_fingerprint,
        runtime_user: runtime_user(configuration.resolved_value())?.to_owned(),
        descriptors: derived.descriptors,
        declarations: derived.declarations,
        authentication,
        managed_codex_requirements: configuration
            .codex_commit_attribution()
            .map(ManagedCodexRequirementsIntent::new),
    })
}

pub(super) fn derive(
    configuration: &ConfigurationDocument,
) -> Result<DerivedConfiguration, ProjectionError> {
    let value = configuration.resolved_value();
    let mut derived = DerivedConfiguration {
        descriptors: Vec::new(),
        target_claims: Vec::new(),
        declarations: Vec::new(),
        authentication: None,
    };
    derive_spacesuit_context(value, &mut derived)?;
    if !enabled(value.pointer("/capabilities")) {
        return Ok(derived);
    }

    if enabled(value.pointer("/capabilities/hostInputs")) {
        derive_path_inputs(
            value,
            "/capabilities/hostInputs/copied",
            ProjectionSourceKind::HostPath,
            ProjectionTargetMechanism::Copy,
            TargetAccess::Create,
            &mut derived,
        )?;
        derive_path_inputs(
            value,
            "/capabilities/hostInputs/generated",
            ProjectionSourceKind::Generated,
            ProjectionTargetMechanism::Generate,
            TargetAccess::Create,
            &mut derived,
        )?;
        derive_path_inputs(
            value,
            "/capabilities/hostInputs/liveReadOnly",
            ProjectionSourceKind::HostPath,
            ProjectionTargetMechanism::LiveReadOnly,
            TargetAccess::ReadOnly,
            &mut derived,
        )?;
        derive_path_inputs(
            value,
            "/capabilities/hostInputs/liveReadWrite",
            ProjectionSourceKind::HostPath,
            ProjectionTargetMechanism::LiveReadWrite,
            TargetAccess::ReadWrite,
            &mut derived,
        )?;
        derive_environment_inputs(value, &mut derived)?;
        derive_context_inputs(value, &mut derived)?;
    }

    if enabled(value.pointer("/capabilities/credentials")) {
        derive_secret_inputs(value, &mut derived)?;
        derive_authentication_input(value, &mut derived)?;
    }
    derive_kubeconfig(value, &mut derived)?;
    derive_codex_configuration(value, &mut derived)?;
    if value.pointer("/codex/personalInstructions") != Some(&Value::Bool(false)) {
        for (id, filename) in super::PERSONAL_CODEX_INSTRUCTION_FILES {
            let claim = claim_id(ProjectionTargetMechanism::Copy, id, None);
            push_claim(
                &mut derived,
                claim.clone(),
                TargetKind::Path,
                format!("/home/{}/.codex/{filename}", runtime_user(value)?),
                TargetAccess::Exclusive,
            );
            push_descriptor(
                &mut derived,
                id,
                ProjectionSourceKind::HostPath,
                ProjectionTargetMechanism::Copy,
                vec![claim],
            );
        }
        derived
            .declarations
            .push(ProjectionDeclaration::PersonalCodexInstructions);
    }
    collect_declarations(configuration, &mut derived)?;
    Ok(derived)
}

fn derive_spacesuit_context(
    value: &Value,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let Some(injection) = value.pointer("/spacesuitContext/injection") else {
        return Ok(());
    };
    if !enabled(Some(injection)) {
        return Ok(());
    }
    let sources = injection
        .get("sources")
        .and_then(Value::as_array)
        .ok_or_else(|| ProjectionError::contract("context injection sources are absent"))?;
    for source in sources {
        let id = text(source, "id")?;
        if source.get("source").is_none() {
            return Err(ProjectionError::contract(
                "a context injection source is absent",
            ));
        }
        push_descriptor(
            derived,
            id,
            ProjectionSourceKind::Context,
            ProjectionTargetMechanism::Context,
            Vec::new(),
        );
        derived
            .declarations
            .push(ProjectionDeclaration::SpacesuitContext(source.clone()));
    }
    Ok(())
}

fn derive_kubeconfig(
    value: &Value,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let Some(configuration) = value.get("kubeconfig") else {
        return Ok(());
    };
    let Some(copied) = copied_declaration(configuration)? else {
        return Ok(());
    };
    let target = normalize_environment_path(
        copied
            .get("target")
            .ok_or_else(|| ProjectionError::contract("kubeconfig target is absent"))?,
        runtime_user(value)?,
    )?;
    let claim_id = claim_id(
        ProjectionTargetMechanism::Copy,
        KUBECONFIG_PROJECTION_ID,
        None,
    );
    push_claim(
        derived,
        claim_id.clone(),
        TargetKind::Path,
        target,
        TargetAccess::Create,
    );
    push_descriptor(
        derived,
        KUBECONFIG_PROJECTION_ID,
        ProjectionSourceKind::HostPath,
        ProjectionTargetMechanism::Copy,
        vec![claim_id],
    );
    derived
        .declarations
        .push(ProjectionDeclaration::Kubeconfig {
            configuration: configuration.clone(),
            copied,
        });
    Ok(())
}

fn derive_codex_configuration(
    value: &Value,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let Some(configuration) = value.pointer("/codex/configuration") else {
        return Ok(());
    };
    let id = "codex-configuration";
    let target = format!("/home/{}/.codex/config.toml", runtime_user(value)?);
    let claim_id = claim_id(ProjectionTargetMechanism::Context, id, None);
    push_claim(
        derived,
        claim_id.clone(),
        TargetKind::Path,
        target,
        TargetAccess::Create,
    );
    push_descriptor(
        derived,
        id,
        ProjectionSourceKind::Generated,
        ProjectionTargetMechanism::Context,
        vec![claim_id],
    );
    derived
        .declarations
        .push(ProjectionDeclaration::CodexConfiguration(
            configuration.clone(),
        ));
    Ok(())
}

fn collect_declarations(
    configuration: &ConfigurationDocument,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let value = configuration.resolved_value();
    if enabled(value.pointer("/capabilities/hostInputs")) {
        for (pointer, kind) in [
            (
                "/capabilities/hostInputs/copied",
                ProjectionDeclarationKind::Copied,
            ),
            (
                "/capabilities/hostInputs/generated",
                ProjectionDeclarationKind::Generated,
            ),
            (
                "/capabilities/hostInputs/liveReadOnly",
                ProjectionDeclarationKind::ReadOnlyMount,
            ),
            (
                "/capabilities/hostInputs/liveReadWrite",
                ProjectionDeclarationKind::ReadWriteMount,
            ),
            (
                "/capabilities/hostInputs/environment",
                ProjectionDeclarationKind::Environment,
            ),
            (
                "/capabilities/hostInputs/contexts",
                ProjectionDeclarationKind::Context,
            ),
        ] {
            let Some(subtree) = value.pointer(pointer) else {
                continue;
            };
            if !enabled(Some(subtree)) {
                continue;
            }
            for item in items(subtree)? {
                derived.declarations.push(match kind {
                    ProjectionDeclarationKind::Copied => {
                        ProjectionDeclaration::Copied(item.clone())
                    }
                    ProjectionDeclarationKind::Generated => {
                        ProjectionDeclaration::Generated(item.clone())
                    }
                    ProjectionDeclarationKind::ReadOnlyMount => ProjectionDeclaration::Mount {
                        value: item.clone(),
                        writable: false,
                    },
                    ProjectionDeclarationKind::ReadWriteMount => ProjectionDeclaration::Mount {
                        value: item.clone(),
                        writable: true,
                    },
                    ProjectionDeclarationKind::Environment => {
                        ProjectionDeclaration::Environment(item.clone())
                    }
                    ProjectionDeclarationKind::Context => {
                        match configuration.ssh_authentication_host(text(item, "id")?) {
                            Some(host)
                                if item.get("kind").and_then(Value::as_str) == Some("ssh") =>
                            {
                                ProjectionDeclaration::SshContext {
                                    value: item.clone(),
                                    host: host.to_owned(),
                                }
                            }
                            _ => ProjectionDeclaration::Context(item.clone()),
                        }
                    }
                });
            }
        }
    }
    if enabled(value.pointer("/capabilities/credentials"))
        && let Some(subtree) = value.pointer("/capabilities/credentials/secrets")
        && enabled(Some(subtree))
    {
        for item in items(subtree)? {
            derived
                .declarations
                .push(ProjectionDeclaration::Secret(item.clone()));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum ProjectionDeclarationKind {
    Copied,
    Generated,
    ReadOnlyMount,
    ReadWriteMount,
    Environment,
    Context,
}

fn derive_path_inputs(
    value: &Value,
    pointer: &str,
    source: ProjectionSourceKind,
    mechanism: ProjectionTargetMechanism,
    access: TargetAccess,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let Some(subtree) = value.pointer(pointer) else {
        return Ok(());
    };
    if !enabled(Some(subtree)) {
        return Ok(());
    }
    let runtime_user = runtime_user(value)?;
    for item in items(subtree)? {
        let id = text(item, "id")?;
        let target = if let Some(target) = item.get("target") {
            normalize_environment_path(target, runtime_user)?
        } else if item.get("sameRelativePath") == Some(&Value::Bool(true)) {
            same_relative_target(&item["source"], runtime_user)?
        } else {
            return Err(ProjectionError::contract(
                "an enabled file projection has no exact target",
            ));
        };
        let claim_id = claim_id(mechanism, id, None);
        push_claim(derived, claim_id.clone(), TargetKind::Path, target, access);
        push_descriptor(derived, id, source, mechanism, vec![claim_id]);
    }
    Ok(())
}

fn derive_environment_inputs(
    value: &Value,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let Some(subtree) = value.pointer("/capabilities/hostInputs/environment") else {
        return Ok(());
    };
    if !enabled(Some(subtree)) {
        return Ok(());
    }
    for item in items(subtree)? {
        let id = text(item, "id")?;
        let target = text(item, "target")?;
        let source = match item.pointer("/source/kind").and_then(Value::as_str) {
            Some("inline-non-secret") => ProjectionSourceKind::InlineNonSecret,
            Some("host-environment") => ProjectionSourceKind::NamedHostEnvironment,
            _ => {
                return Err(ProjectionError::contract(
                    "an enabled environment projection has an unsupported source",
                ));
            }
        };
        let claim_id = claim_id(ProjectionTargetMechanism::Environment, id, None);
        push_claim(
            derived,
            claim_id.clone(),
            TargetKind::Namespace,
            format!("environment:{target}"),
            TargetAccess::Exclusive,
        );
        push_descriptor(
            derived,
            id,
            source,
            ProjectionTargetMechanism::Environment,
            vec![claim_id],
        );
    }
    Ok(())
}

fn derive_context_inputs(
    value: &Value,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let Some(subtree) = value.pointer("/capabilities/hostInputs/contexts") else {
        return Ok(());
    };
    if !enabled(Some(subtree)) {
        return Ok(());
    }
    let runtime_user = runtime_user(value)?;
    for item in items(subtree)? {
        let id = text(item, "id")?;
        let mut claim_ids = Vec::new();
        if item.get("kind").and_then(Value::as_str) == Some("environment") {
            for variable in item
                .get("variables")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    ProjectionError::contract("an environment context has no variables")
                })?
            {
                let target = text(variable, "target")?;
                let claim_id = claim_id(
                    ProjectionTargetMechanism::Context,
                    id,
                    Some(&format!("environment-{target}")),
                );
                push_claim(
                    derived,
                    claim_id.clone(),
                    TargetKind::Namespace,
                    format!("environment:{target}"),
                    TargetAccess::Exclusive,
                );
                claim_ids.push(claim_id);
            }
        } else {
            let target = normalize_environment_path(&item["target"], runtime_user)?;
            let claim_id = claim_id(ProjectionTargetMechanism::Context, id, None);
            push_claim(
                derived,
                claim_id.clone(),
                TargetKind::Path,
                target,
                TargetAccess::Create,
            );
            claim_ids.push(claim_id);
        }
        push_descriptor(
            derived,
            id,
            ProjectionSourceKind::Context,
            ProjectionTargetMechanism::Context,
            claim_ids,
        );
    }
    Ok(())
}

fn derive_secret_inputs(
    value: &Value,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let Some(subtree) = value.pointer("/capabilities/credentials/secrets") else {
        return Ok(());
    };
    if !enabled(Some(subtree)) {
        return Ok(());
    }
    let runtime_user = runtime_user(value)?;
    for item in items(subtree)? {
        let id = text(item, "id")?;
        let target = &item["target"];
        let channel = text(target, "channel")?;
        let (target_kind, normalized_target) = match channel {
            "runtime-secret-file" => (
                TargetKind::Path,
                normalize_environment_path(&target["path"], runtime_user)?,
            ),
            "runtime-secret-environment" => (
                TargetKind::Namespace,
                format!("environment:{}", text(target, "name")?),
            ),
            "runtime-forward" | "provider-secret-store" => (
                TargetKind::ResourceName,
                format!("secret-channel:{channel}:{}", text(target, "consumer")?),
            ),
            _ => {
                return Err(ProjectionError::contract(
                    "an opaque secret selects an unsupported target channel",
                ));
            }
        };
        let claim_id = claim_id(ProjectionTargetMechanism::OpaqueSecret, id, None);
        push_claim(
            derived,
            claim_id.clone(),
            target_kind,
            normalized_target,
            TargetAccess::Exclusive,
        );
        push_descriptor(
            derived,
            id,
            ProjectionSourceKind::OpaqueSecret,
            ProjectionTargetMechanism::OpaqueSecret,
            vec![claim_id],
        );
    }
    Ok(())
}

fn derive_authentication_input(
    value: &Value,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
    let Some(subtree) = value.pointer("/capabilities/credentials/authentication") else {
        return Ok(());
    };
    if !enabled(Some(subtree)) {
        return Ok(());
    }
    let entries = items(subtree)?;
    let Some(item) = entries.first() else {
        return Ok(());
    };
    if entries.len() != 1 {
        return Err(ProjectionError::contract(
            "Codex authentication must select at most one source",
        ));
    }
    let id = text(item, "id")?;
    let target_path = format!("/home/{}/.codex/auth.json", runtime_user(value)?);
    let delivery = match text(item, "mode")? {
        "live" => AuthenticationDelivery::Live,
        "copy" => AuthenticationDelivery::Copy,
        _ => {
            return Err(ProjectionError::contract(
                "unsupported authentication delivery mode",
            ));
        }
    };
    let writable =
        item.pointer("/target/direction").and_then(Value::as_str) == Some("bidirectional");
    let follow_symlink = item.get("followSymlink").and_then(Value::as_bool) == Some(true);
    if follow_symlink && (writable || delivery != AuthenticationDelivery::Live) {
        return Err(ProjectionError::contract(
            "following the auth filename requires live read-only access",
        ));
    }
    let target_claim_id = claim_id(ProjectionTargetMechanism::CodexAuthentication, id, None);
    push_claim(
        derived,
        target_claim_id.clone(),
        TargetKind::Path,
        target_path.clone(),
        match (delivery, writable) {
            (AuthenticationDelivery::Live, true) => TargetAccess::ReadWrite,
            (AuthenticationDelivery::Live, false) => TargetAccess::ReadOnly,
            (AuthenticationDelivery::Copy, _) => TargetAccess::Create,
        },
    );
    if follow_symlink {
        push_claim(
            derived,
            claim_id(
                ProjectionTargetMechanism::CodexAuthentication,
                id,
                Some("directory"),
            ),
            TargetKind::Path,
            super::materialize::auth_view::DIRECTORY.to_owned(),
            TargetAccess::ReadOnly,
        );
    }
    push_descriptor(
        derived,
        id,
        ProjectionSourceKind::OfficialHostCodexAuthenticationFile,
        ProjectionTargetMechanism::CodexAuthentication,
        vec![target_claim_id.clone()],
    );
    let source = match item.pointer("/source/kind").and_then(Value::as_str) {
        Some("official-codex-home") => AuthenticationSource::OfficialCodexHome,
        Some("official-codex-auth-file") => AuthenticationSource::Explicit {
            base: text(&item["source"]["path"], "base")?.to_owned(),
            path: text(&item["source"]["path"], "path")?.to_owned(),
        },
        _ => {
            return Err(ProjectionError::contract(
                "Codex authentication selects an unsupported source",
            ));
        }
    };
    derived.authentication = Some(AuthenticationDeclaration {
        delivery,
        writable,
        follow_symlink,
        projection_id: id.to_owned(),
        target_claim_id,
        target_path,
        source,
    });
    Ok(())
}

fn resolve_authentication(
    declaration: AuthenticationDeclaration,
    plan_fingerprint: Digest,
) -> Result<AuthenticationIntent, ProjectionError> {
    let source_path = authentication_source_path(&declaration.source)?;
    Ok(AuthenticationIntent {
        delivery: declaration.delivery,
        writable: declaration.writable,
        follow_symlink: declaration.follow_symlink,
        projection_id: Id::new(declaration.projection_id).map_err(|_| {
            ProjectionError::contract("the authentication projection identifier is invalid")
        })?,
        plan_fingerprint,
        target_claim_id_digest: Digest::of_text(&declaration.target_claim_id),
        source_path,
        target_path: declaration.target_path,
    })
}

fn authentication_source_path(source: &AuthenticationSource) -> Result<PathBuf, ProjectionError> {
    Ok(match source {
        AuthenticationSource::OfficialCodexHome => official_codex_home()?.join("auth.json"),
        AuthenticationSource::Explicit { base, path } => match base.as_str() {
            "host-home" => dirs::home_dir()
                .ok_or_else(|| ProjectionError::source("the host home is unavailable"))?
                .join(path),
            "absolute" => {
                let source = PathBuf::from(path);
                if !source.is_absolute() {
                    return Err(ProjectionError::source(
                        "the selected authentication source is not native-host absolute",
                    ));
                }
                source
            }
            _ => {
                return Err(ProjectionError::contract(
                    "the authentication source base is unsupported",
                ));
            }
        },
    })
}

/// Mirrors pinned Codex v0.150.0: a nonempty Unicode CODEX_HOME must exist,
/// be a directory, and canonicalize; otherwise the native home plus `.codex`
/// is used without enumerating that directory.
pub(super) fn official_codex_home() -> Result<PathBuf, ProjectionError> {
    match env::var("CODEX_HOME")
        .ok()
        .filter(|value| !value.is_empty())
    {
        Some(value) => {
            let path = PathBuf::from(value);
            if !fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
                return Err(ProjectionError::source(
                    "CODEX_HOME is unavailable or is not a directory",
                ));
            }
            path.canonicalize()
                .map_err(|_| ProjectionError::source("CODEX_HOME could not be resolved safely"))
        }
        None => dirs::home_dir()
            .map(|home| home.join(".codex"))
            .ok_or_else(|| ProjectionError::source("the host home is unavailable")),
    }
}

fn enabled(value: Option<&Value>) -> bool {
    value
        .and_then(|value| value.get("enabled"))
        .and_then(Value::as_bool)
        == Some(true)
}

fn items(value: &Value) -> Result<&[Value], ProjectionError> {
    value
        .get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| ProjectionError::contract("an enabled projection subtree has no items"))
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str, ProjectionError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| ProjectionError::contract("a validated projection field is absent"))
}

fn runtime_user(value: &Value) -> Result<&str, ProjectionError> {
    value
        .pointer("/environment/runtime/user")
        .and_then(Value::as_str)
        .ok_or_else(|| ProjectionError::contract("the environment runtime user is absent"))
}

fn normalize_environment_path(
    value: &Value,
    runtime_user: &str,
) -> Result<String, ProjectionError> {
    let base = text(value, "base")?;
    let path = text(value, "path")?.replace('\\', "/");
    let prefix = match base {
        "workspace" => "/workspace",
        "environment-home" => return join_path(&format!("/home/{runtime_user}"), &path),
        "absolute" if path.starts_with('/') => "",
        "absolute" => {
            return Err(ProjectionError::contract(
                "a host-native absolute path cannot be an environment target",
            ));
        }
        _ => {
            return Err(ProjectionError::contract(
                "an environment target has an unsupported base",
            ));
        }
    };
    join_path(prefix, &path)
}

fn same_relative_target(source: &Value, runtime_user: &str) -> Result<String, ProjectionError> {
    let base = text(source, "base")?;
    let path = text(source, "path")?.replace('\\', "/");
    match base {
        "project" => join_path("/workspace", &path),
        "host-home" => join_path(&format!("/home/{runtime_user}"), &path),
        "absolute" if path.starts_with('/') => join_path("", &path),
        _ => Err(ProjectionError::contract(
            "same-relative-path cannot map this host path into Linux",
        )),
    }
}

fn join_path(base: &str, path: &str) -> Result<String, ProjectionError> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                return Err(ProjectionError::contract(
                    "an environment target contains parent traversal",
                ));
            }
            value if value.chars().any(char::is_control) => {
                return Err(ProjectionError::contract(
                    "an environment target contains control characters",
                ));
            }
            value => parts.push(value),
        }
    }
    let suffix = parts.join("/");
    let result = if base.is_empty() {
        format!("/{suffix}")
    } else if suffix.is_empty() {
        base.to_owned()
    } else {
        format!("{base}/{suffix}")
    };
    if result == "/" {
        Err(ProjectionError::contract(
            "an environment projection cannot own the filesystem root",
        ))
    } else {
        Ok(result)
    }
}

fn claim_id(mechanism: ProjectionTargetMechanism, id: &str, suffix: Option<&str>) -> String {
    let mechanism = match mechanism {
        ProjectionTargetMechanism::Copy => "copy",
        ProjectionTargetMechanism::Generate => "generate",
        ProjectionTargetMechanism::LiveReadOnly => "live-read-only",
        ProjectionTargetMechanism::LiveReadWrite => "live-read-write",
        ProjectionTargetMechanism::Environment => "environment",
        ProjectionTargetMechanism::Context => "context",
        ProjectionTargetMechanism::OpaqueSecret => "opaque-secret",
        ProjectionTargetMechanism::CodexAuthentication => "codex-authentication",
    };
    suffix.map_or_else(
        || format!("projection:{mechanism}:{id}"),
        |suffix| format!("projection:{mechanism}:{id}:{suffix}"),
    )
}

fn push_claim(
    derived: &mut DerivedConfiguration,
    claim_id: String,
    target_kind: TargetKind,
    normalized_target: String,
    access: TargetAccess,
) {
    derived.target_claims.push(TargetClaim {
        claim_id,
        owner_module: OWNER_MODULE.to_owned(),
        target_kind,
        normalized_target,
        access,
        case_mode: Some(CaseMode::Sensitive),
    });
}

fn push_descriptor(
    derived: &mut DerivedConfiguration,
    id: &str,
    source: ProjectionSourceKind,
    mechanism: ProjectionTargetMechanism,
    claim_ids: Vec<String>,
) {
    derived.descriptors.push(ProjectionDescriptor {
        id: id.to_owned(),
        source,
        mechanism,
        target_claim_id_digests: claim_ids
            .iter()
            .map(|claim_id| Digest::of_text(claim_id))
            .collect(),
    });
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Value, json};

    use super::{compile_projection_manifest, prepare_live_mounts, projection_target_claims};
    use crate::{
        configuration::{
            ConfigurationDocument, Digest, compile_test_plan, compile_test_plan_with_claims,
        },
        host_control::test_support::TestDirectory,
        projections::{
            AuthenticationCapture, ProjectionErrorCode, ProjectionTargetMechanism, RefreshDecision,
            capture_authentication, prepare_projection_set,
        },
    };

    fn source_test_directory() -> TestDirectory {
        TestDirectory::new_in(&std::env::current_dir().unwrap().join("target"))
    }

    #[test]
    fn live_auth_is_read_only_by_default_and_write_access_is_bound_to_the_plan() {
        use crate::configuration::TargetAccess;
        let directory = source_test_directory();
        let path = directory.path().join("auth.json");
        fs::write(&path, b"disposable selected source").unwrap();
        let mut value = json!({
            "schema_version":"1", "project":{"name":"auth-access"},
            "workspace":{"mode":"local-only"}, "agents":{"codex":{"personal_instructions":false}},
            "authentication":{"codex":"host"}
        });
        let direction = "/capabilities/credentials/authentication/items/0/target/direction";
        assert_eq!(
            document(&value).resolved_value().pointer(direction),
            Some(&json!("host-to-environment"))
        );
        for (access, writable) in [
            (None, false),
            (Some("read-only"), false),
            (Some("read-write"), true),
        ] {
            let mut auth = json!({"file":path});
            if let Some(access) = access {
                auth["access"] = json!(access);
            }
            value["authentication"]["codex"] = auth;
            let configuration = document(&value);
            let claims = projection_target_claims(&configuration).unwrap();
            let claim = claims
                .iter()
                .find(|claim| claim.normalized_target.ends_with("/.codex/auth.json"))
                .unwrap();
            assert_eq!(
                claim.access,
                if writable {
                    TargetAccess::ReadWrite
                } else {
                    TargetAccess::ReadOnly
                }
            );
            let mounts = prepare_live_mounts(&configuration, directory.path()).unwrap();
            assert_eq!(mounts.len(), 1);
            assert_eq!(mounts[0].writable(), writable);
            let plan = compile_test_plan_with_claims(&configuration, &claims);
            let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
            let mut prepared = prepare_projection_set(manifest, directory.path()).unwrap();
            super::validate_prepared_projections(
                &configuration,
                &prepared,
                plan.fingerprint(),
                None,
            )
            .unwrap();
            prepared.mounts[0].writable = !writable;
            assert!(
                super::validate_prepared_projections(
                    &configuration,
                    &prepared,
                    plan.fingerprint(),
                    None
                )
                .is_err()
            );
        }
        value["authentication"]["codex"]["mode"] = json!("copy");
        assert!(
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).is_err()
        );
    }

    /// TC-ACC-HOST-CONTROL-001: the grant may select the official host file by default.
    #[test]
    fn read_only_filename_grant_without_a_path_uses_the_host_codex_home() {
        let config = document(&json!({
            "schema_version": "1",
            "project": {"name": "host-auth"},
            "workspace": {"mode": "local-only"},
            "authentication": {"codex": {"access": "read-only", "follow_symlink": true}}
        }));
        let auth = config
            .resolved_value()
            .pointer("/capabilities/credentials/authentication/items/0")
            .unwrap();
        assert_eq!(auth["source"], json!({"kind": "official-codex-home"}));
        assert_eq!(auth["mode"], "live");
        assert_eq!(auth["target"]["direction"], "host-to-environment");
        assert_eq!(auth["followSymlink"], true);
    }

    #[test]
    fn filename_grant_requires_the_declared_read_only_authentication_source() {
        let directory = source_test_directory();
        let path = directory.path().join("auth.json");
        fs::write(&path, b"synthetic").unwrap();
        let mut value = json!({"schema_version":"1", "project":{"name":"auth-view"},
            "workspace":{"mode":"local-only"}, "agents":{"codex":{"personal_instructions":false}},
            "authentication":{"codex":{"file":path, "follow_symlink":true}}});
        let config = document(&value);
        let claims = projection_target_claims(&config).unwrap();
        assert!(claims.iter().any(
            |claim| claim.normalized_target == super::super::materialize::auth_view::DIRECTORY
        ));
        let plan = compile_test_plan_with_claims(&config, &claims);
        let manifest = compile_projection_manifest(&config, &plan).unwrap();
        let mut prepared = prepare_projection_set(manifest, directory.path()).unwrap();
        assert!(prepared.mounts[0].follows_auth_symlink());
        super::validate_prepared_projections(&config, &prepared, plan.fingerprint(), None).unwrap();
        prepared.mounts[0].follow_symlink = false;
        assert!(
            super::validate_prepared_projections(&config, &prepared, plan.fingerprint(), None)
                .is_err()
        );
        for (field, value_) in [("access", "read-write"), ("mode", "copy")] {
            value["authentication"]["codex"][field] = json!(value_);
            assert!(
                ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
                    .is_err()
            );
            value["authentication"]["codex"]
                .as_object_mut()
                .unwrap()
                .remove(field);
        }
    }

    #[test]
    fn configured_ssh_key_is_usable_at_native_paths_with_exact_host_scope() {
        // TC-ACC-PROJECTIONS-001 / FR-PROJECTIONS-002-CONTEXT AC-4.
        let directory = source_test_directory();
        let source = directory.path().join("ssh");
        fs::create_dir_all(&source).unwrap();
        let key_name = "personal key%${HOME}";
        fs::write(source.join(key_name), b"selected-key-canary").unwrap();
        fs::write(source.join("known_hosts"), b"selected-host-canary").unwrap();
        fs::write(source.join("config"), b"ambient configuration").unwrap();
        fs::write(source.join("id_ed25519"), b"unselected-key-canary").unwrap();
        let mut value = json!({
            "schema_version": "1",
            "project": {"name": "ssh-projection"},
            "workspace": {"mode": "local-only"},
            "agents": {"codex": {"personal_instructions": false}},
            "authentication": {"hosts": {"git.example.test": {
                "private_key_file": source.join(key_name).to_string_lossy(),
                "known_hosts_file": source.join("known_hosts").to_string_lossy()
            }}}
        });
        let configuration = document(&value);
        let claims = projection_target_claims(&configuration).unwrap();
        let plan = compile_test_plan_with_claims(&configuration, &claims);
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        let prepared = prepare_projection_set(manifest, directory.path()).unwrap();
        super::validate_prepared_projections(&configuration, &prepared, plan.fingerprint(), None)
            .unwrap();
        let ssh_files = prepared
            .files
            .iter()
            .filter(|file| file.target_path().contains("/.ssh/"))
            .collect::<Vec<_>>();
        assert_eq!(ssh_files.len(), 3);
        for file in &ssh_files {
            assert_eq!(file.permissions, 0o400);
        }
        let file = |name: &str| {
            ssh_files
                .iter()
                .find(|file| file.target_path().ends_with(&format!("/{name}")))
                .unwrap()
        };
        file("id_spacesuit")
            .content
            .expose(|bytes| assert_eq!(bytes, b"selected-key-canary"));
        file("known_hosts")
            .content
            .expose(|bytes| assert_eq!(bytes, b"selected-host-canary"));
        file("config").content.expose(|bytes| {
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(
                text.starts_with("Host git.example.test\n  IdentityFile ~/.ssh/id_spacesuit\n")
            );
            assert!(text.contains(
                "Host *\n  IdentityFile none\n  IdentitiesOnly yes\n  IdentityAgent none\n"
            ));
            assert!(text.contains("StrictHostKeyChecking yes\n"));
        });

        value["authentication"]["hosts"]["*.example.test"] =
            value["authentication"]["hosts"]["git.example.test"].take();
        value["authentication"]["hosts"]
            .as_object_mut()
            .unwrap()
            .remove("git.example.test");
        let configuration = document(&value);
        let plan = compile_test_plan_with_claims(
            &configuration,
            &projection_target_claims(&configuration).unwrap(),
        );
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        assert!(prepare_projection_set(manifest, directory.path()).is_err());

        value.as_object_mut().unwrap().remove("authentication");
        let configuration = document(&value);
        let plan = compile_test_plan_with_claims(
            &configuration,
            &projection_target_claims(&configuration).unwrap(),
        );
        let prepared = prepare_projection_set(
            compile_projection_manifest(&configuration, &plan).unwrap(),
            directory.path(),
        )
        .unwrap();
        assert!(
            prepared
                .files
                .iter()
                .all(|file| !file.target_path().contains("/.ssh/"))
        );
    }

    const MINIMAL: &str =
        include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml");

    fn base_value() -> Value {
        serde_yaml_ng::from_str(MINIMAL).unwrap()
    }

    fn document(value: &Value) -> ConfigurationDocument {
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(value).unwrap()).unwrap()
    }

    fn auth_document(source: Value, enabled: bool) -> ConfigurationDocument {
        let mut value = base_value();
        value["capabilities"]["credentials"] = json!({
            "enabled": true,
            "authentication": {
                "enabled": enabled,
                "items": [{
                    "id": "codex-owner",
                    "mode": "copy",
                    "source": source,
                    "target": {
                        "kind": "codex-authentication-file",
                        "consumer": "official-codex",
                        "permissions": "0600",
                        "direction": "host-to-environment"
                    }
                }]
            }
        });
        document(&value)
    }

    #[test]
    fn disabled_or_absent_projection_trees_produce_no_work() {
        let configuration = document(&base_value());
        assert!(projection_target_claims(&configuration).unwrap().is_empty());
        let plan = compile_test_plan(&configuration);
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        assert!(manifest.descriptors().is_empty());
        assert!(manifest.authentication().is_none());

        let configuration = auth_document(
            json!({
                "kind": "official-codex-auth-file",
                "path": {"base": "absolute", "path": "Z:\\must-not-be-opened\\auth.json"}
            }),
            false,
        );
        let plan = compile_test_plan(&configuration);
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        assert!(manifest.descriptors().is_empty());
    }

    /// FR-BACKEND-KUBERNETES-003-INPUTS / K16: the shared pre-publication boundary.
    #[test]
    fn live_source_preparation_enforces_missing_sources_and_target_boundaries() {
        let directory = source_test_directory();
        let mut value = base_value();
        value["capabilities"]["hostInputs"] = json!({
            "enabled": true,
            "liveReadOnly": {"enabled": true, "items": [{
                "id": "selected", "source": {"base": "project", "path": "selected"},
                "target": {"base": "workspace", "path": "selected"},
                "access": "read-only", "required": true
            }]}
        });
        assert!(prepare_live_mounts(&document(&value), directory.path()).is_err());
        value["capabilities"]["hostInputs"]["liveReadOnly"]["items"][0]["required"] = json!(false);
        assert!(
            prepare_live_mounts(&document(&value), directory.path())
                .unwrap()
                .is_empty()
        );
        value["capabilities"]["hostInputs"]["liveReadOnly"]["items"][0]["required"] = json!(true);
        value["capabilities"]["hostInputs"]["liveReadOnly"]["enabled"] = json!(false);
        assert!(
            prepare_live_mounts(&document(&value), directory.path())
                .unwrap()
                .is_empty()
        );
        value["capabilities"]["hostInputs"]["liveReadOnly"]["enabled"] = json!(true);
        fs::write(directory.path().join("selected"), b"selected source").unwrap();
        let mounts = prepare_live_mounts(&document(&value), directory.path()).unwrap();
        assert_eq!(mounts.len(), 1);
        assert_eq!(mounts[0].target_path(), "/workspace/selected");
        assert!(!mounts[0].writable());

        let mut conflict = value.clone();
        let mut other = conflict["capabilities"]["hostInputs"]["liveReadOnly"]["items"][0].clone();
        other["id"] = json!("other");
        conflict["capabilities"]["hostInputs"]["liveReadOnly"]["items"]
            .as_array_mut()
            .unwrap()
            .push(other);
        assert!(prepare_live_mounts(&document(&conflict), directory.path()).is_err());
        for field in ["source", "target"] {
            let mut unsafe_path = value.clone();
            unsafe_path["capabilities"]["hostInputs"]["liveReadOnly"]["items"][0][field]["path"] =
                json!("../outside");
            assert!(
                ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&unsafe_path).unwrap())
                    .is_err(),
                "{field} traversal must fail before source preparation"
            );
        }
    }

    /// Capture must recheck the selected object before any archive is published.
    #[test]
    fn live_source_capture_refuses_disappeared_changed_or_linked_sources() {
        use crate::projections::{ProjectionEntryType, materialize::live};
        #[cfg(unix)]
        use std::os::unix::fs::{symlink as symlink_directory, symlink as symlink_file};
        #[cfg(windows)]
        use std::os::windows::fs::{symlink_dir as symlink_directory, symlink_file};
        let directory = source_test_directory();
        let path = directory.path().join("selected");
        let mut value = base_value();
        value["capabilities"]["hostInputs"] = json!({
            "enabled": true,
            "liveReadWrite": {"enabled": true, "items": [{
                "id": "selected", "source": {"base": "project", "path": "selected"},
                "target": {"base": "workspace", "path": "selected"}, "access": "read-write"
            }]}
        });
        let configuration = document(&value);
        fs::write(&path, b"selected source").unwrap();
        let file = prepare_live_mounts(&configuration, directory.path())
            .unwrap()
            .remove(0);
        assert_eq!(file.entry_type(), Some(ProjectionEntryType::File));
        assert!(live::capture(&file).is_ok());
        fs::remove_file(&path).unwrap();
        assert!(live::capture(&file).is_err());
        fs::create_dir(&path).unwrap();
        assert!(live::capture(&file).is_err());
        let tree = prepare_live_mounts(&configuration, directory.path())
            .unwrap()
            .remove(0);
        assert_eq!(tree.entry_type(), Some(ProjectionEntryType::Directory));
        assert!(live::capture(&tree).is_ok());
        fs::remove_dir(&path).unwrap();
        fs::write(&path, b"replacement file").unwrap();
        assert!(live::capture(&tree).is_err());

        let mut authentication = auth_document(
            json!({"kind": "official-codex-auth-file", "path": {
                "base": "absolute", "path": path
            }}),
            true,
        )
        .resolved_value()
        .clone();
        authentication["capabilities"]["credentials"]["authentication"]["items"][0]["mode"] =
            json!("live");
        authentication["capabilities"]["credentials"]["authentication"]["items"][0]["target"]["direction"] =
            json!("bidirectional");
        let authentication = document(&authentication);
        assert_eq!(
            prepare_live_mounts(&authentication, directory.path())
                .unwrap()
                .len(),
            1
        );
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(prepare_live_mounts(&authentication, directory.path()).is_err());

        let outside = source_test_directory();
        let unselected = outside.path().join("private");
        fs::write(&unselected, b"unselected canary").unwrap();
        let child_link = path.join("linked-child");
        symlink_file(&unselected, &child_link).unwrap();
        assert_eq!(fs::read(&child_link).unwrap(), b"unselected canary");
        assert!(live::capture(&tree).is_err());
        fs::remove_file(&child_link).unwrap();
        assert!(live::capture(&tree).is_ok());

        fs::remove_dir(&path).unwrap();
        symlink_directory(outside.path(), &path).unwrap();
        assert!(prepare_live_mounts(&configuration, directory.path()).is_err());
        value["capabilities"]["hostInputs"]["liveReadWrite"]["items"][0]["source"]["path"] =
            json!("selected/private");
        assert_eq!(
            fs::read(path.join("private")).unwrap(),
            b"unselected canary"
        );
        assert!(prepare_live_mounts(&document(&value), directory.path()).is_err());
        #[cfg(windows)]
        fs::remove_dir(&path).unwrap();
        #[cfg(unix)]
        fs::remove_file(&path).unwrap();

        symlink_file(&unselected, &path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"unselected canary");
        assert!(prepare_live_mounts(&configuration, directory.path()).is_err());
        assert!(prepare_live_mounts(&authentication, directory.path()).is_err());
        assert!(live::capture(&file).is_err());
        fs::remove_file(&path).unwrap();
        assert_eq!(fs::read(&unselected).unwrap(), b"unselected canary");
    }

    #[test]
    fn spacesuit_context_is_ordered_and_has_no_caller_selected_target() {
        let directory = source_test_directory();
        fs::create_dir_all(directory.path().join(".devcontainer")).unwrap();
        fs::write(
            directory.path().join(".devcontainer/PROJECT.md"),
            b"project context",
        )
        .unwrap();
        fs::write(
            directory.path().join(".devcontainer/SECURITY.md"),
            b"security context",
        )
        .unwrap();
        let mut value = base_value();
        value["spacesuitContext"] = json!({
            "injection": {
                "enabled": true,
                "sources": [
                    {"id": "spacesuit-context-0", "source": {"base": "project", "path": ".devcontainer/PROJECT.md"}},
                    {"id": "spacesuit-context-1", "source": {"base": "project", "path": ".devcontainer/SECURITY.md"}}
                ]
            }
        });
        let configuration = document(&value);
        assert!(projection_target_claims(&configuration).unwrap().is_empty());
        let plan = compile_test_plan(&configuration);
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        assert_eq!(manifest.descriptors().len(), 2);
        assert!(
            manifest
                .descriptors()
                .iter()
                .all(|descriptor| descriptor.target_claim_id_digests().is_empty())
        );
        let prepared = prepare_projection_set(manifest, directory.path()).unwrap();
        assert_eq!(prepared.context_injection.len(), 2);
        assert_eq!(prepared.context_injection[0].preferred_name(), "PROJECT.md");
        assert_eq!(
            prepared.context_injection[1].preferred_name(),
            "SECURITY.md"
        );
        prepared.context_injection[0]
            .try_clone_content()
            .unwrap()
            .expose(|bytes| assert_eq!(bytes, b"project context"));
    }

    #[test]
    fn kubeconfig_is_seeded_and_rewritten_through_the_normal_projection_path() {
        let directory = source_test_directory();
        let source = directory.path().join("kubeconfig");
        fs::write(
            &source,
            b"apiVersion: v1\nkind: Config\ncurrent-context: old\ncontexts:\n  - name: old\n    context: {cluster: local, user: developer}\n  - name: selected\n    context: {cluster: local, user: developer}\nclusters:\n  - name: local\n    cluster:\n      server: https://127.0.0.1:6443\n  - name: remote\n    cluster:\n      server: https://cluster.example.test:6443\nusers:\n  - name: developer\n    user:\n      token: opaque-test-token\n",
        )
        .unwrap();
        let mut value = base_value();
        value["kubeconfig"] = json!({
            "context": "selected",
            "seed": {
                "enabled": true,
                "mode": "config",
                "source": {"base": "absolute", "path": source.to_string_lossy()},
                "target": {"base": "environment-home", "path": ".kube/config"}
            },
            "rewriteLoopback": {
                "enabled": true,
                "host": "host.docker.internal",
                "tlsServerName": "127.0.0.1"
            }
        });
        let configuration = document(&value);
        let claims = projection_target_claims(&configuration).unwrap();
        assert_eq!(claims.len(), 1);
        let plan = compile_test_plan_with_claims(&configuration, &claims);
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        assert_eq!(manifest.descriptors().len(), 1);
        let prepared = prepare_projection_set(manifest, directory.path()).unwrap();
        assert_eq!(prepared.files.len(), 1);
        let file = &prepared.files[0];
        assert_eq!(file.target_path(), "/home/developer/.kube/config");
        assert_eq!(file.permissions(), 0o600);
        file.try_clone_content().unwrap().expose(|bytes| {
            let rendered = std::str::from_utf8(bytes).unwrap();
            assert!(rendered.contains("current-context: selected"));
            assert!(rendered.contains("https://host.docker.internal:6443"));
            assert!(rendered.contains("tls-server-name: 127.0.0.1"));
            assert!(rendered.contains("https://cluster.example.test:6443"));
            assert!(rendered.contains("opaque-test-token"));
        });
    }

    #[test]
    fn kubeconfig_directory_preserves_companion_files_and_transforms_only_config() {
        let directory = source_test_directory();
        let source = directory.path().join("kube");
        fs::create_dir(&source).unwrap();
        fs::write(
            source.join("config"),
            b"apiVersion: v1\nkind: Config\ncurrent-context: old\ncontexts:\n  - name: old\n    context: {cluster: local, user: developer}\n  - name: selected\n    context: {cluster: local, user: developer}\nclusters:\n  - name: local\n    cluster:\n      server: https://localhost:7443\n      certificate-authority: ca.crt\nusers:\n  - name: developer\n    user:\n      client-certificate: client.crt\n      client-key: client.key\n",
        )
        .unwrap();
        fs::write(source.join("ca.crt"), b"opaque-ca-bytes").unwrap();
        fs::write(source.join("client.crt"), b"opaque-client-certificate").unwrap();
        fs::write(source.join("client.key"), b"opaque-client-key").unwrap();

        let mut value = base_value();
        value["kubeconfig"] = json!({
            "context": "selected",
            "seed": {
                "enabled": true,
                "mode": "dir",
                "source": {"base": "absolute", "path": source.to_string_lossy()},
                "target": {"base": "environment-home", "path": ".kube"}
            },
            "rewriteLoopback": {
                "enabled": true,
                "host": "host.docker.internal"
            }
        });
        let configuration = document(&value);
        let claims = projection_target_claims(&configuration).unwrap();
        let plan = compile_test_plan_with_claims(&configuration, &claims);
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        let prepared = prepare_projection_set(manifest, directory.path()).unwrap();

        assert_eq!(prepared.files.len(), 4);
        assert!(
            prepared
                .files
                .iter()
                .all(|file| file.permissions() == 0o600)
        );
        let config = prepared
            .files
            .iter()
            .find(|file| file.target_path() == "/home/developer/.kube/config")
            .unwrap();
        config.try_clone_content().unwrap().expose(|bytes| {
            let rendered = std::str::from_utf8(bytes).unwrap();
            assert!(rendered.contains("current-context: selected"));
            assert!(rendered.contains("https://host.docker.internal:7443"));
            assert!(rendered.contains("certificate-authority: ca.crt"));
            assert!(rendered.contains("client-certificate: client.crt"));
            assert!(rendered.contains("client-key: client.key"));
        });
        for (name, expected) in [
            ("ca.crt", b"opaque-ca-bytes".as_slice()),
            ("client.crt", b"opaque-client-certificate".as_slice()),
            ("client.key", b"opaque-client-key".as_slice()),
        ] {
            let file = prepared
                .files
                .iter()
                .find(|file| file.target_path() == format!("/home/developer/.kube/{name}"))
                .unwrap();
            file.try_clone_content()
                .unwrap()
                .expose(|bytes| assert_eq!(bytes, expected));
        }
    }

    #[test]
    fn accepted_claim_is_required_before_auth_source_capture() {
        let directory = source_test_directory();
        let source = directory.path().join("auth.json");
        fs::write(&source, b"opaque-auth-canary").unwrap();
        let configuration = auth_document(
            json!({
                "kind": "official-codex-auth-file",
                "path": {"base": "absolute", "path": source.to_string_lossy()}
            }),
            true,
        );
        let missing_claim_plan = compile_test_plan(&configuration);
        let error = compile_projection_manifest(&configuration, &missing_claim_plan).unwrap_err();
        assert_eq!(error.code, ProjectionErrorCode::TargetCollision);

        let claims = projection_target_claims(&configuration).unwrap();
        let plan = compile_test_plan_with_claims(&configuration, &claims);
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        assert_eq!(manifest.descriptors().len(), 1);
        assert_eq!(
            manifest.descriptors()[0].mechanism(),
            ProjectionTargetMechanism::CodexAuthentication
        );
        let rendered = format!("{manifest:?}");
        assert!(!rendered.contains(source.to_string_lossy().as_ref()));
        assert!(rendered.contains("[REDACTED]"));

        let intent = manifest.into_authentication().unwrap();
        let snapshot = match capture_authentication(intent, None) {
            AuthenticationCapture::Available(snapshot) => snapshot,
            AuthenticationCapture::Unavailable(decision) => {
                panic!("stable source was unavailable: {decision:?}")
            }
        };
        assert!(!format!("{snapshot:?}").contains("opaque-auth-canary"));
        let version = serde_json::to_string(snapshot.source_version()).unwrap();
        assert!(version.contains("auth-source-"));
        assert!(!version.contains(Digest::of_bytes(b"opaque-auth-canary").as_str()));
    }

    #[test]
    fn missing_refresh_uses_only_prior_or_none_decisions() {
        let directory = source_test_directory();
        let source = directory.path().join("auth.json");
        fs::write(&source, b"opaque-auth-canary").unwrap();
        let configuration = auth_document(
            json!({
                "kind": "official-codex-auth-file",
                "path": {"base": "absolute", "path": source.to_string_lossy()}
            }),
            true,
        );
        let claims = projection_target_claims(&configuration).unwrap();
        let plan = compile_test_plan_with_claims(&configuration, &claims);
        let first = compile_projection_manifest(&configuration, &plan).unwrap();
        let version = match capture_authentication(first.into_authentication().unwrap(), None) {
            AuthenticationCapture::Available(snapshot) => snapshot.source_version().clone(),
            AuthenticationCapture::Unavailable(_) => panic!("initial source unavailable"),
        };
        fs::remove_file(&source).unwrap();

        let retained = compile_projection_manifest(&configuration, &plan).unwrap();
        let retained =
            match capture_authentication(retained.into_authentication().unwrap(), Some(version)) {
                AuthenticationCapture::Unavailable(decision) => decision,
                AuthenticationCapture::Available(_) => panic!("missing source was published"),
            };
        assert!(matches!(
            &retained,
            RefreshDecision::UnavailableWithPrior { .. }
        ));
        let retained = serde_json::to_value(retained).unwrap();
        assert_eq!(retained["outcome"], json!("unavailable-with-prior"));
        assert_eq!(retained["sourceState"], json!("missing"));
        assert_eq!(retained["action"], json!("retain-prior"));
        assert_eq!(retained["warning"]["code"], json!("PRJ_AUTH_UNAVAILABLE"));
        assert!(retained.get("sourceVersion").is_none());

        let none = compile_projection_manifest(&configuration, &plan).unwrap();
        let none = match capture_authentication(none.into_authentication().unwrap(), None) {
            AuthenticationCapture::Unavailable(decision) => decision,
            AuthenticationCapture::Available(_) => panic!("missing source was published"),
        };
        assert!(matches!(
            &none,
            RefreshDecision::UnavailableWithoutPrior { .. }
        ));
        let none = serde_json::to_value(none).unwrap();
        assert_eq!(none["outcome"], json!("unavailable-without-prior"));
        assert_eq!(none["action"], json!("continue-with-none"));
        assert!(none.get("previousVersion").is_none());
    }

    #[test]
    fn current_local_mechanisms_have_typed_descriptors_and_claims() {
        let mut value = base_value();
        value["capabilities"]["hostInputs"] = json!({
            "enabled": true,
            "copied": {"enabled": true, "items": [{
                "id": "copy", "source": {"base": "project", "path": "input.txt"},
                "target": {"base": "workspace", "path": "copy.txt"},
                "permissions": "0644"
            }]},
            "generated": {"enabled": true, "items": [{
                "id": "generated", "content": "non-secret",
                "target": {"base": "workspace", "path": "generated.txt"},
                "permissions": "0644", "substitutions": []
            }]},
            "liveReadOnly": {"enabled": true, "items": [{
                "id": "live", "source": {"base": "host-home", "path": "input.txt"},
                "target": {"base": "environment-home", "path": "live.txt"},
                "access": "read-only"
            }]},
            "environment": {"enabled": true, "items": [{
                "id": "environment", "source": {"kind": "inline-non-secret", "value": "value"},
                "target": "SPACESUIT_TEST"
            }]},
            "contexts": {"enabled": true, "items": [{
                "id": "context", "kind": "files",
                "source": {"base": "project", "path": "context"},
                "target": {"base": "workspace", "path": ".context"},
                "includes": ["**/*"], "excludes": [], "precedence": 1,
                "permissions": "0644", "refresh": "create"
            }]}
        });
        value["capabilities"]["credentials"] = json!({
            "enabled": true,
            "secrets": {"enabled": true, "items": [{
                "id": "secret",
                "source": {"kind": "host-file", "path": {"base": "host-home", "path": "secret"}},
                "target": {"channel": "runtime-secret-file", "path": {"base": "environment-home", "path": ".secret"}, "permissions": "0600"},
                "lifetime": "session", "refresh": "create"
            }]}
        });
        let configuration = document(&value);
        let claims = projection_target_claims(&configuration).unwrap();
        assert_eq!(claims.len(), 6);
        let plan = compile_test_plan_with_claims(&configuration, &claims);
        let manifest = compile_projection_manifest(&configuration, &plan).unwrap();
        assert_eq!(manifest.descriptors().len(), 6);
        assert!(manifest.authentication().is_none());
    }
}
