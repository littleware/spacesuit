//! Private prepared definition. Policy remains the existing configuration;
//! delivery metadata binds captured bytes to its existing projection claims.

use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};

use crate::{
    configuration::{Digest, RuntimeConfiguration, TargetKind, compile_target_claims},
    environment::Platform,
    host_control::{HostControlError, Id},
    projections::{
        ProjectionSourceKind, ProjectionTargetMechanism, RuntimeInputKind, RuntimeInputReference,
        RuntimeLiveBinding, SourceVersion, runtime_projection_contract,
        runtime_projection_omissions,
    },
};

use super::{PublicationObject, PublicationObjectKind, RuntimeControllerQuota};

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
    pub projections: Vec<PreparedRuntimeProjection>,
    pub live_bindings: Vec<RuntimeLiveBinding>,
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
    pub(super) fn validate(
        &self,
        runtime: &Id,
        project: &Id,
        objects: &[PublicationObject],
    ) -> Result<(), HostControlError> {
        self.project_quota.validate()?;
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
        let (descriptors, claims) = runtime_projection_contract(&document)
            .map_err(|_| invalid("prepared projection contract is invalid"))?;
        compile_target_claims(&claims, &[])
            .map_err(|_| invalid("prepared projection targets conflict"))?;
        let (optional, trees) = runtime_projection_omissions(&document)
            .map_err(|_| invalid("prepared projection omissions are invalid"))?;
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
                );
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
