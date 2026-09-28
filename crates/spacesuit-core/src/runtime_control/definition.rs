//! Private prepared definition. Policy remains the existing configuration;
//! delivery metadata binds captured bytes to its existing projection claims.

use std::{collections::BTreeSet, fmt, path::PathBuf};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{
    configuration::{
        Digest, GitContextResolution, ResolvedPlan, RuntimeConfiguration, TargetAccess, TargetKind,
        compile_target_claims,
    },
    environment::Platform,
    host_control::{HostControlError, Id},
    projections::{
        AuthenticationSnapshot, ContextInjectionFile, ForwardedSecret, PreparedProjectionSet,
        ProjectionEnvironment, ProjectionFile, ProjectionMount, ProjectionSourceKind,
        ProjectionTargetMechanism, RuntimeInputKind, RuntimeInputReference, RuntimeLiveBinding,
        SecretBytes, SourceVersion, runtime_host_fetch_only_credentials,
        runtime_projection_contract, runtime_projection_omissions,
    },
};

use super::{PublicationObject, PublicationObjectKind, RuntimeControllerQuota, RuntimeMaintenance};

/// Execution placement depends on the selected definition, not the project's
/// latest advertised capability or the native client's presence.
pub fn runtime_inputs_require_native_owner(
    configuration: &crate::configuration::ConfigurationDocument,
    bindings: &[RuntimeLiveBinding],
) -> bool {
    configuration.network_control_enabled()
        || bindings
            .iter()
            .any(|binding| !binding.source().starts_with('/'))
}

/// Only the private publication object carries this data. Neither Hub requests
/// nor public status responses may contain the configuration or engine paths.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedProjectDefinition {
    pub runtime_id: Id,
    pub project_id: Id,
    pub configuration: RuntimeConfiguration,
    pub image_identity: Digest,
    pub platform: Platform,
    pub project_quota: RuntimeControllerQuota,
    /// Operation-scoped inputs cannot become a project launch template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maintenance: Option<RuntimeMaintenance>,
    pub projections: Vec<PreparedRuntimeProjection>,
    pub live_bindings: Vec<RuntimeLiveBinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub git_context_resolutions: Vec<GitContextResolution>,
    /// Zero-byte inputs live entirely in this private definition. No upload,
    /// file allocation or synthetic nonempty payload is needed for them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub empty_inputs: Vec<PreparedEmptyInput>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedEmptyInput {
    pub object_id: Id,
    pub consumer: Id,
    pub kind: RuntimeInputKind,
}

/// Private captured inputs ready for the existing provider materializer. It
/// has no host-source resolver and carries auth separately from ordinary files.
pub struct PreparedProjectInputs {
    pub projections: PreparedProjectionSet,
    pub authentication: Option<AuthenticationSnapshot>,
}

impl fmt::Debug for PreparedProjectInputs {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PreparedProjectInputs([PRIVATE])")
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedRuntimeProjection {
    pub projection_id: Id,
    pub mechanism: ProjectionTargetMechanism,
    pub outputs: Vec<PreparedRuntimeOutput>,
    /// A successful native tree capture selected no files. It creates no
    /// directory, preserving the existing materializer's behavior.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub empty_tree: bool,
}

/// Files preserve the concrete descendant selected by directory capture.
/// Context injection deliberately has no caller-selected target: the existing
/// workspace materializer chooses its collision-safe destination at launch.
#[derive(Clone, Deserialize, Serialize)]
#[serde(
    tag = "delivery",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PreparedRuntimeOutput {
    File {
        reference: RuntimeInputReference,
        target: String,
        permissions: u32,
        source_version: String,
    },
    Environment {
        reference: RuntimeInputReference,
        name: String,
    },
    Forward {
        reference: RuntimeInputReference,
    },
    Context {
        object_id: Id,
        source_identity: Digest,
        preferred_name: String,
        source_version: String,
    },
    Live {
        reference: RuntimeInputReference,
    },
}

impl fmt::Debug for PreparedProjectDefinition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PreparedProjectDefinition([PRIVATE])")
    }
}

impl PreparedProjectDefinition {
    fn captures(&self, mechanism: ProjectionTargetMechanism) -> bool {
        match self.maintenance {
            None => true,
            Some(RuntimeMaintenance::SyncGenerated) => {
                mechanism == ProjectionTargetMechanism::Generate
            }
            Some(RuntimeMaintenance::RefreshAuthentication) => {
                mechanism == ProjectionTargetMechanism::CodexAuthentication
            }
            Some(RuntimeMaintenance::UpdateCodex) => false,
        }
    }

    pub(super) fn validate(
        &self,
        runtime: &Id,
        project: &Id,
        objects: &[PublicationObject],
    ) -> Result<(), HostControlError> {
        self.project_quota.validate()?;
        if self.maintenance == Some(RuntimeMaintenance::UpdateCodex) {
            return Err(invalid(
                "Codex update uses the applied definition without capturing inputs",
            ));
        }
        if &self.runtime_id != runtime || &self.project_id != project {
            return Err(invalid("prepared definition scope differs"));
        }
        let document = self
            .configuration
            .clone()
            .into_document()
            .map_err(|_| invalid("prepared configuration is invalid"))?;
        if document.project_id() != project.as_str() {
            return Err(invalid("prepared configuration project differs"));
        }
        let declarations = crate::projections::configured_git_context_declarations(&document);
        if declarations.len() != self.git_context_resolutions.len() {
            return Err(invalid("prepared Git context resolutions are incomplete"));
        }
        let mut context_ids = BTreeSet::new();
        for resolution in &self.git_context_resolutions {
            let declaration = declarations
                .iter()
                .find(|declaration| declaration["id"].as_str() == Some(resolution.projection_id()))
                .ok_or_else(|| {
                    invalid("prepared Git context resolution is outside its declaration")
                })?;
            if !context_ids.insert(resolution.projection_id()) {
                return Err(invalid("prepared Git context resolution is repeated"));
            }
            resolution
                .validate_for_declaration(declaration)
                .map_err(|_| {
                    invalid("prepared Git context resolution does not match its declaration")
                })?;
        }
        let (descriptors, claims) = runtime_projection_contract(&document)
            .map_err(|_| invalid("prepared projection contract is invalid"))?;
        compile_target_claims(&claims, &[])
            .map_err(|_| invalid("prepared projection targets conflict"))?;
        let (optional, trees) = runtime_projection_omissions(&document)
            .map_err(|_| invalid("prepared projection omissions are invalid"))?;
        let host_fetch_only = runtime_host_fetch_only_credentials(&document);
        if self.projections.len() != descriptors.len()
            || self.live_bindings.len() > 4096
            || self.empty_inputs.len() > 4096
        {
            return Err(invalid(
                "prepared projections are incomplete or exceed their bounds",
            ));
        }
        let mut all_objects = objects.to_vec();
        let mut object_ids: BTreeSet<_> = objects.iter().map(|object| &object.object_id).collect();
        for empty in &self.empty_inputs {
            Id::new(empty.object_id.as_str())?;
            Id::new(empty.consumer.as_str())?;
            if !object_ids.insert(&empty.object_id) || empty.kind == RuntimeInputKind::LiveBinding {
                return Err(invalid("prepared empty input identity or kind is invalid"));
            }
            all_objects.push(PublicationObject {
                object_id: empty.object_id.clone(),
                consumer: empty.consumer.clone(),
                kind: if empty.kind == RuntimeInputKind::Credential {
                    PublicationObjectKind::Credential
                } else {
                    PublicationObjectKind::Input
                },
                byte_length: 0,
                digest: (empty.kind == RuntimeInputKind::Copied).then(|| Digest::of_bytes(&[])),
            });
        }
        let objects = all_objects.as_slice();
        let mut seen_projections = BTreeSet::new();
        let mut used_objects = BTreeSet::new();
        let mut used_bindings = BTreeSet::new();
        let mut targets = Vec::new();
        let mut output_count = 0_usize;
        for projection in &self.projections {
            Id::new(projection.projection_id.as_str())?;
            let index = descriptors
                .iter()
                .position(|descriptor| {
                    descriptor.id() == projection.projection_id.as_str()
                        && descriptor.mechanism() == projection.mechanism
                })
                .ok_or_else(|| invalid("prepared projection is not configured"))?;
            if !seen_projections.insert(index) {
                return Err(invalid("prepared projection is repeated"));
            }
            if !self.captures(projection.mechanism) {
                if !projection.outputs.is_empty() || projection.empty_tree {
                    return Err(invalid(
                        "prepared input is outside the selected maintenance operation",
                    ));
                }
                continue;
            }
            if host_fetch_only.contains(projection.projection_id.as_str()) {
                if !projection.outputs.is_empty() || projection.empty_tree {
                    return Err(invalid(
                        "host-fetch-only credential has no runtime delivery",
                    ));
                }
                continue;
            }
            if projection.empty_tree {
                if !projection.outputs.is_empty()
                    || !trees.contains(projection.projection_id.as_str())
                {
                    return Err(invalid(
                        "prepared empty tree differs from configured capture",
                    ));
                }
                continue;
            }
            if projection.outputs.is_empty() {
                if !optional.contains(projection.projection_id.as_str()) {
                    return Err(invalid("required projection has no captured output"));
                }
                continue;
            }
            let descriptor = &descriptors[index];
            let mut covered_claims = BTreeSet::new();
            for output in &projection.outputs {
                output_count += 1;
                if output_count > 4096 {
                    return Err(invalid("prepared projection output bound exceeded"));
                }
                let reference = match output {
                    PreparedRuntimeOutput::Context {
                        object_id,
                        preferred_name,
                        source_version,
                        ..
                    } => {
                        if projection.mechanism != ProjectionTargetMechanism::Context
                            || !descriptor.target_claim_id_digests().is_empty()
                            || preferred_name.is_empty()
                            || preferred_name.len() > 255
                            || preferred_name
                                .chars()
                                .any(|c| c.is_control() || matches!(c, '/' | '\\'))
                            || matches!(preferred_name.as_str(), "." | "..")
                            || SourceVersion::parse(source_version).is_err()
                        {
                            return Err(invalid("prepared context metadata is invalid"));
                        }
                        require_object(
                            objects,
                            object_id,
                            "workspace",
                            RuntimeInputKind::Copied,
                            16 * 1024 * 1024,
                        )?;
                        if !used_objects.insert(object_id) {
                            return Err(invalid("prepared object has multiple deliveries"));
                        }
                        continue;
                    }
                    PreparedRuntimeOutput::File { reference, .. }
                    | PreparedRuntimeOutput::Environment { reference, .. }
                    | PreparedRuntimeOutput::Forward { reference }
                    | PreparedRuntimeOutput::Live { reference } => reference,
                };
                let claim = claims
                    .iter()
                    .find(|claim| claim.claim_id == reference.target_claim_id.as_str())
                    .filter(|claim| {
                        descriptor
                            .target_claim_id_digests()
                            .contains(&Digest::of_text(&claim.claim_id))
                    })
                    .ok_or_else(|| invalid("prepared output is outside its projection claim"))?;
                covered_claims.insert(Digest::of_text(&claim.claim_id));
                let consumer =
                    if projection.mechanism == ProjectionTargetMechanism::CodexAuthentication {
                        "codex"
                    } else if matches!(output, PreparedRuntimeOutput::Forward { .. }) {
                        claim
                            .normalized_target
                            .strip_prefix("secret-channel:runtime-forward:")
                            .or_else(|| {
                                claim
                                    .normalized_target
                                    .strip_prefix("secret-channel:provider-secret-store:")
                            })
                            .ok_or_else(|| invalid("prepared secret consumer is not configured"))?
                    } else {
                        "workspace"
                    };
                reference
                    .validate_scope(runtime, project, &Id::new(consumer)?)
                    .map_err(|_| invalid("prepared input reference scope differs"))?;
                let secret = matches!(
                    projection.mechanism,
                    ProjectionTargetMechanism::OpaqueSecret
                        | ProjectionTargetMechanism::CodexAuthentication
                );
                let live = matches!(
                    projection.mechanism,
                    ProjectionTargetMechanism::LiveReadOnly
                        | ProjectionTargetMechanism::LiveReadWrite
                ) || (projection.mechanism
                    == ProjectionTargetMechanism::CodexAuthentication
                    && claim.access == TargetAccess::ReadWrite);
                match output {
                    PreparedRuntimeOutput::Live { .. } => {
                        if !live || reference.kind != RuntimeInputKind::LiveBinding {
                            return Err(invalid(
                                "prepared live delivery differs from configured mechanism",
                            ));
                        }
                        let binding = self
                            .live_bindings
                            .iter()
                            .find(|binding| binding.binding_id() == &reference.object_id)
                            .ok_or_else(|| invalid("prepared live binding is missing"))?;
                        binding
                            .validate_reference(reference, claim, &Id::new(consumer)?)
                            .map_err(|_| invalid("prepared live binding differs from its claim"))?;
                        if !used_bindings.insert(&reference.object_id) {
                            return Err(invalid("prepared live binding has multiple deliveries"));
                        }
                        targets.push(claim.clone());
                        continue;
                    }
                    PreparedRuntimeOutput::File {
                        target,
                        permissions,
                        source_version,
                        ..
                    } => {
                        if live
                            || (projection.mechanism
                                == ProjectionTargetMechanism::CodexAuthentication
                                && *permissions != 0o600)
                            || claim.target_kind != TargetKind::Path
                            || *permissions > 0o777
                            || SourceVersion::parse(source_version).is_err()
                            || !safe_target(target)
                            || !(target == &claim.normalized_target
                                || (!secret
                                    && (projection.mechanism == ProjectionTargetMechanism::Copy
                                        || descriptor.source() == ProjectionSourceKind::Context)
                                    && target
                                        .strip_prefix(&claim.normalized_target)
                                        .is_some_and(|tail| tail.starts_with('/'))))
                        {
                            return Err(invalid(
                                "prepared file target or metadata differs from its claim",
                            ));
                        }
                        let mut exact = claim.clone();
                        exact.claim_id = format!("prepared-output-{output_count}");
                        exact.normalized_target.clone_from(target);
                        targets.push(exact);
                    }
                    PreparedRuntimeOutput::Environment { name, .. } => {
                        if live
                            || claim.target_kind != TargetKind::Namespace
                            || claim.normalized_target != format!("environment:{name}")
                        {
                            return Err(invalid(
                                "prepared environment target differs from its claim",
                            ));
                        }
                        targets.push(claim.clone());
                    }
                    PreparedRuntimeOutput::Forward { .. } => {
                        if !secret || claim.target_kind != TargetKind::ResourceName {
                            return Err(invalid(
                                "prepared forwarding target differs from its claim",
                            ));
                        }
                        targets.push(claim.clone());
                    }
                    PreparedRuntimeOutput::Context { .. } => unreachable!(),
                }
                if secret
                    && (reference.kind != RuntimeInputKind::Credential
                        || self
                            .empty_inputs
                            .iter()
                            .any(|empty| empty.object_id == reference.object_id))
                {
                    return Err(invalid("prepared secret is not a credential object"));
                }
                let maximum = if matches!(output, PreparedRuntimeOutput::Environment { .. }) {
                    1024 * 1024
                } else {
                    16 * 1024 * 1024
                };
                require_object(
                    objects,
                    &reference.object_id,
                    consumer,
                    reference.kind,
                    maximum,
                )?;
                if !used_objects.insert(&reference.object_id) {
                    return Err(invalid("prepared object has multiple deliveries"));
                }
            }
            if covered_claims.len() != descriptor.target_claim_id_digests().len() {
                return Err(invalid("prepared projection has an unbound target"));
            }
        }
        compile_target_claims(&targets, &[])
            .map_err(|_| invalid("prepared output targets conflict"))?;
        let declared: BTreeSet<_> = objects
            .iter()
            .filter(|object| object.kind != PublicationObjectKind::Definition)
            .map(|object| &object.object_id)
            .collect();
        if used_objects != declared
            || used_bindings.len() != self.live_bindings.len()
            || self.live_bindings.iter().any(|binding| {
                objects
                    .iter()
                    .any(|object| &object.object_id == binding.binding_id())
            })
        {
            return Err(invalid(
                "prepared definition input closure differs from its manifest",
            ));
        }
        Ok(())
    }

    /// Called only after the committed definition and its full object closure
    /// have been validated. The reader is scoped to that immutable publication.
    pub(super) fn restore_inputs(
        &self,
        plan: &ResolvedPlan,
        mut read: impl FnMut(&Id) -> Result<SecretBytes, HostControlError>,
    ) -> Result<PreparedProjectInputs, HostControlError> {
        let configuration = self
            .configuration
            .clone()
            .into_document()
            .map_err(|_| invalid("prepared configuration is invalid"))?;
        let (descriptors, claims) = runtime_projection_contract(&configuration)
            .map_err(|_| invalid("prepared projection contract is invalid"))?;
        let expected = compile_target_claims(&claims, &[])
            .map_err(|_| invalid("prepared projection targets conflict"))?;
        if !plan.binds_configuration(&configuration)
            || expected
                .iter()
                .any(|claim| !plan.target_claims().contains(claim))
        {
            return Err(invalid(
                "accepted plan does not bind the prepared configuration and targets",
            ));
        }
        let mut inputs = PreparedProjectInputs {
            projections: PreparedProjectionSet {
                git_context_resolutions: self.git_context_resolutions.clone(),
                empty_trees: BTreeSet::new(),
                mounts: Vec::new(),
                environment: Vec::new(),
                files: Vec::new(),
                context_injection: Vec::new(),
                forwarded_secrets: Vec::new(),
                authentication: None,
                managed_codex_requirements: self.managed_codex_requirements()?,
            },
            authentication: None,
        };
        // Projection/context order comes from the approved configuration, not
        // the order in which a private publisher serialized its groups.
        for descriptor in &descriptors {
            let group = self
                .projections
                .iter()
                .find(|group| group.projection_id.as_str() == descriptor.id())
                .ok_or_else(|| invalid("prepared projection is missing"))?;
            if group.empty_tree {
                inputs
                    .projections
                    .empty_trees
                    .insert(group.projection_id.clone());
            }
            for output in &group.outputs {
                match output {
                    PreparedRuntimeOutput::File {
                        reference,
                        target,
                        permissions,
                        source_version,
                    } => {
                        let content = read(&reference.object_id)?;
                        let source_version = SourceVersion::parse(source_version)
                            .map_err(|_| invalid("prepared source version is invalid"))?;
                        let integrity_digest = content.expose(Digest::of_bytes);
                        let claim = Digest::of_text(reference.target_claim_id.as_str());
                        if group.mechanism == ProjectionTargetMechanism::CodexAuthentication {
                            if inputs.authentication.is_some() {
                                return Err(invalid("prepared authentication is repeated"));
                            }
                            inputs.authentication = Some(AuthenticationSnapshot {
                                projection_id: group.projection_id.clone(),
                                plan_fingerprint: plan.fingerprint().clone(),
                                target_claim_id_digest: claim,
                                target_path: target.clone(),
                                source_version,
                                prior_source_version: None,
                                integrity_digest,
                                secret: content,
                            });
                        } else {
                            inputs.projections.files.push(ProjectionFile {
                                projection_id: group.projection_id.clone(),
                                target_claim_id_digest: claim,
                                target_path: target.clone(),
                                permissions: *permissions,
                                source_version,
                                integrity_digest,
                                content,
                            });
                        }
                    }
                    PreparedRuntimeOutput::Environment { reference, name } => {
                        let content = read(&reference.object_id)?;
                        let value = content
                            .expose(|bytes| {
                                std::str::from_utf8(bytes)
                                    .ok()
                                    .filter(|value| {
                                        value.len() <= 1024 * 1024 && !value.contains('\0')
                                    })
                                    .map(|value| Zeroizing::new(value.to_owned()))
                            })
                            .ok_or_else(|| {
                                invalid("prepared environment input is not valid text")
                            })?;
                        inputs.projections.environment.push(ProjectionEnvironment {
                            projection_id: if group.mechanism == ProjectionTargetMechanism::Context
                            {
                                Id::new(format!("{}-{name}", group.projection_id))?
                            } else {
                                group.projection_id.clone()
                            },
                            target_claim_id_digest: Digest::of_text(
                                reference.target_claim_id.as_str(),
                            ),
                            name: name.clone(),
                            value_digest: content.expose(Digest::of_bytes),
                            value,
                        });
                    }
                    PreparedRuntimeOutput::Forward { reference } => {
                        inputs.projections.forwarded_secrets.push(ForwardedSecret {
                            projection_id: group.projection_id.clone(),
                            target_claim_id_digest: Digest::of_text(
                                reference.target_claim_id.as_str(),
                            ),
                            consumer: reference.consumer.as_str().to_owned(),
                            value: read(&reference.object_id)?,
                        });
                    }
                    PreparedRuntimeOutput::Context {
                        object_id,
                        source_identity,
                        preferred_name,
                        source_version,
                    } => {
                        let content = read(object_id)?;
                        inputs
                            .projections
                            .context_injection
                            .push(ContextInjectionFile {
                                projection_id: group.projection_id.clone(),
                                source_identity: source_identity.clone(),
                                preferred_name: preferred_name.clone(),
                                source_version: SourceVersion::parse(source_version)
                                    .map_err(|_| invalid("prepared context version is invalid"))?,
                                integrity_digest: content.expose(Digest::of_bytes),
                                content,
                            });
                    }
                    PreparedRuntimeOutput::Live { reference } => {
                        let binding = self
                            .live_bindings
                            .iter()
                            .find(|binding| binding.binding_id() == &reference.object_id)
                            .ok_or_else(|| invalid("prepared live binding is missing"))?;
                        inputs.projections.mounts.push(ProjectionMount {
                            projection_id: group.projection_id.clone(),
                            target_claim_id_digest: Digest::of_text(
                                reference.target_claim_id.as_str(),
                            ),
                            source_path: PathBuf::from(binding.source()),
                            source_path_digest: binding.source_path_digest(),
                            target_path: binding.target().to_owned(),
                            writable: binding.access() == TargetAccess::ReadWrite,
                        });
                    }
                }
            }
        }
        inputs
            .projections
            .mounts
            .sort_by(|left, right| left.target_path.cmp(&right.target_path));
        inputs
            .projections
            .environment
            .sort_by(|left, right| left.name.cmp(&right.name));
        inputs
            .projections
            .files
            .sort_by(|left, right| left.target_path.cmp(&right.target_path));
        Ok(inputs)
    }
}

fn require_object(
    objects: &[PublicationObject],
    id: &Id,
    consumer: &str,
    kind: RuntimeInputKind,
    maximum: u64,
) -> Result<(), HostControlError> {
    Id::new(id.as_str())?;
    let expected = match kind {
        RuntimeInputKind::Copied => PublicationObjectKind::Input,
        RuntimeInputKind::Credential => PublicationObjectKind::Credential,
        RuntimeInputKind::LiveBinding => {
            return Err(invalid("live binding cannot consume copied bytes"));
        }
    };
    if objects.iter().any(|object| {
        &object.object_id == id
            && object.consumer.as_str() == consumer
            && object.kind == expected
            && object.byte_length <= maximum
    }) {
        Ok(())
    } else {
        Err(invalid(
            "prepared object is missing, oversized or its scope differs",
        ))
    }
}

fn safe_target(target: &str) -> bool {
    target.starts_with('/')
        && target.len() <= 4096
        && !target.chars().any(|c| c.is_control() || c == '\\')
        && !target[1..]
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
}

fn invalid(message: &str) -> HostControlError {
    HostControlError::invalid(message)
}
