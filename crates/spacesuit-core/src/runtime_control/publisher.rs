//! Convert the native projection capture into a private, bounded publication.
//! This module performs no host reads, engine effects or secret acquisition.

use std::collections::BTreeMap;

use zeroize::Zeroizing;

use crate::{
    configuration::{ConfigurationDocument, Digest, TargetAccess},
    environment::Platform,
    host_control::{HostControlError, Id},
    projections::{
        AuthenticationSnapshot, PreparedManagedCodexRequirements, PreparedProjectionSet,
        RuntimeInputKind, RuntimeInputReference, RuntimeLiveBinding, SecretBytes,
        runtime_managed_codex_requirements, runtime_projection_contract,
    },
};

use super::{
    BeginPublicationOperation, BeginPublicationRequest, CommitPublicationOperation,
    CommitPublicationRequest, PreparedEmptyInput, PreparedProjectDefinition, PreparedRuntimeOutput,
    PreparedRuntimeProjection, PublicationChunk, PublicationMode, PublicationObject,
    PublicationObjectKind, PublicationOutcome, PublicationReceipt, RuntimeControllerQuota,
    RuntimeMaintenance, WritePublicationOperation,
};

/// Retained only for the duration of native publication. Payloads are private,
/// zeroed on drop and streamed through the existing administration transport.
#[derive(Debug)]
pub struct PreparedProjectPublication {
    definition: PreparedProjectDefinition,
    objects: BTreeMap<Id, (PublicationObject, SecretBytes)>,
}

impl PreparedProjectPublication {
    pub fn capture(
        runtime_id: Id,
        configuration: &ConfigurationDocument,
        image_identity: Digest,
        platform: Platform,
        project_quota: RuntimeControllerQuota,
        projections: &PreparedProjectionSet,
        authentication: Option<&AuthenticationSnapshot>,
    ) -> Result<Self, HostControlError> {
        Self::capture_inputs(
            runtime_id,
            configuration,
            image_identity,
            platform,
            project_quota,
            projections,
            authentication,
            None,
        )
    }

    pub fn capture_maintenance(
        applied: &PreparedProjectDefinition,
        configuration: &ConfigurationDocument,
        projections: &PreparedProjectionSet,
        authentication: Option<&AuthenticationSnapshot>,
        maintenance: RuntimeMaintenance,
    ) -> Result<Self, HostControlError> {
        let recorded = applied
            .configuration
            .clone()
            .into_document()
            .map_err(|_| invalid("applied configuration is invalid"))?;
        if configuration.configuration_digest() != recorded.configuration_digest() {
            return Err(invalid(
                "maintenance configuration differs from the applied environment",
            ));
        }
        Self::capture_inputs(
            applied.runtime_id.clone(),
            configuration,
            applied.image_identity.clone(),
            applied.platform,
            applied.project_quota,
            projections,
            authentication,
            Some(maintenance),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn capture_inputs(
        runtime_id: Id,
        configuration: &ConfigurationDocument,
        image_identity: Digest,
        platform: Platform,
        project_quota: RuntimeControllerQuota,
        projections: &PreparedProjectionSet,
        authentication: Option<&AuthenticationSnapshot>,
        maintenance: Option<RuntimeMaintenance>,
    ) -> Result<Self, HostControlError> {
        // Strong native policy may inspect live auth in memory. Publication
        // retains only its live binding, never that inspection snapshot.
        let authentication = authentication.filter(|_| {
            !projections.authentication.as_ref().is_some_and(|intent| {
                intent.delivery() == crate::projections::AuthenticationDelivery::Live
            })
        });
        let host_fetch_only =
            crate::projections::runtime_host_fetch_only_credentials(configuration);
        // Native activation still owns these captured inputs. Bound the
        // temporary publication copy before duplicating any private bytes.
        let bytes = projections
            .files
            .iter()
            .map(|file| file.content.len())
            .chain(
                projections
                    .context_injection
                    .iter()
                    .map(|file| file.content.len()),
            )
            .chain(
                projections
                    .forwarded_secrets
                    .iter()
                    .filter(|secret| !host_fetch_only.contains(secret.projection_id.as_str()))
                    .map(|secret| secret.value.len()),
            )
            .chain(
                projections
                    .environment
                    .iter()
                    .map(|value| value.value.len()),
            )
            .chain(authentication.map(|snapshot| snapshot.secret.len()))
            .try_fold(0_usize, usize::checked_add)
            .ok_or_else(|| invalid("captured publication byte count overflow"))?;
        if bytes as u64 > super::publication::MAX_PUBLICATION_BYTES {
            return Err(invalid("captured publication exceeds its byte bound"));
        }
        let (descriptors, claims) = runtime_projection_contract(configuration)
            .map_err(|_| invalid("captured projection contract is invalid"))?;
        let mut captured = Self {
            definition: PreparedProjectDefinition {
                runtime_id,
                project_id: Id::new(configuration.project_id())?,
                configuration: configuration
                    .runtime_configuration()
                    .map_err(|_| invalid("captured configuration is invalid"))?,
                image_identity,
                platform,
                project_quota,
                maintenance,
                projections: descriptors
                    .iter()
                    .map(|descriptor| {
                        Ok(PreparedRuntimeProjection {
                            projection_id: Id::new(descriptor.id())?,
                            mechanism: descriptor.mechanism(),
                            outputs: Vec::new(),
                            empty_tree: false,
                        })
                    })
                    .collect::<Result<_, HostControlError>>()?,
                live_bindings: Vec::new(),
                git_context_resolutions: projections.git_context_resolutions.clone(),
                empty_inputs: Vec::new(),
            },
            objects: BTreeMap::new(),
        };
        let claim_id = |digest: &Digest| -> Result<Id, HostControlError> {
            claims
                .iter()
                .find(|claim| &Digest::of_text(&claim.claim_id) == digest)
                .ok_or_else(|| invalid("captured target is not declared"))
                .and_then(|claim| Id::new(&claim.claim_id))
        };
        let PreparedProjectionSet {
            git_context_resolutions: _,
            empty_trees,
            mounts,
            environment,
            files,
            context_injection,
            forwarded_secrets,
            authentication: intent,
            managed_codex_requirements,
        } = projections;
        for tree in empty_trees {
            captured
                .definition
                .projections
                .iter_mut()
                .find(|projection| &projection.projection_id == tree)
                .ok_or_else(|| invalid("captured empty tree is not configured"))?
                .empty_tree = true;
        }
        if let Some(intent) = intent
            .as_ref()
            .filter(|intent| intent.delivery() == crate::projections::AuthenticationDelivery::Copy)
        {
            let snapshot = authentication
                .as_ref()
                .ok_or_else(|| invalid("selected authentication has not been captured"))?;
            if snapshot.projection_id != intent.projection_id
                || snapshot.plan_fingerprint != intent.plan_fingerprint
                || snapshot.target_claim_id_digest != intent.target_claim_id_digest
                || snapshot.target_path != intent.target_path
            {
                return Err(invalid(
                    "captured authentication differs from selected intent",
                ));
            }
        }
        let expected_requirements = captured.definition.managed_codex_requirements()?;
        match (managed_codex_requirements, expected_requirements) {
            (None, None) => {}
            (Some(actual), Some(expected))
                if actual
                    .content
                    .expose(|a| expected.content.expose(|b| a == b)) => {}
            _ => {
                return Err(invalid(
                    "captured managed requirements differ from configuration",
                ));
            }
        }
        for mount in mounts {
            let claim = claim_id(&mount.target_claim_id_digest)?;
            let consumer = if descriptors.iter().any(|descriptor| {
                descriptor.id() == mount.projection_id.as_str()
                    && descriptor.mechanism()
                        == crate::projections::ProjectionTargetMechanism::CodexAuthentication
            }) {
                "codex"
            } else {
                "workspace"
            };
            let object_id = object_id(&mount.projection_id, &mount.target_path)?;
            let source = mount
                .source_path
                .to_str()
                .ok_or_else(|| invalid("captured engine source cannot be represented"))?;
            captured.definition.live_bindings.push(
                RuntimeLiveBinding::new(
                    captured.definition.runtime_id.clone(),
                    captured.definition.project_id.clone(),
                    object_id.clone(),
                    source.to_owned(),
                    mount.target_path.clone(),
                    if mount.writable {
                        TargetAccess::ReadWrite
                    } else {
                        TargetAccess::ReadOnly
                    },
                )
                .map_err(|_| invalid("captured live binding is invalid"))?,
            );
            let reference =
                captured.reference(object_id, claim, consumer, RuntimeInputKind::LiveBinding)?;
            captured.output(
                &mount.projection_id,
                PreparedRuntimeOutput::Live { reference },
            )?;
        }
        for file in files {
            let reference = captured.credential(
                &file.projection_id,
                claim_id(&file.target_claim_id_digest)?,
                &file.target_path,
                "workspace",
                copy_captured_bytes(&file.content)?,
            )?;
            captured.output(
                &file.projection_id,
                PreparedRuntimeOutput::File {
                    reference,
                    target: file.target_path.clone(),
                    permissions: file.permissions,
                    source_version: file.source_version.as_str().to_owned(),
                },
            )?;
        }
        for value in environment {
            let descriptor = descriptors
                .iter()
                .find(|descriptor| {
                    descriptor
                        .target_claim_id_digests()
                        .contains(&value.target_claim_id_digest)
                })
                .ok_or_else(|| invalid("captured environment claim is not configured"))?;
            let owner = Id::new(descriptor.id())?;
            let expected_id = if descriptor.mechanism()
                == crate::projections::ProjectionTargetMechanism::Context
            {
                format!("{}-{}", owner, value.name)
            } else {
                owner.as_str().to_owned()
            };
            if value.projection_id.as_str() != expected_id {
                return Err(invalid(
                    "captured environment identity differs from its claim",
                ));
            }
            let bytes =
                SecretBytes::from_zeroizing(Zeroizing::new(value.value.as_bytes().to_vec()));
            let reference = captured.credential(
                &value.projection_id,
                claim_id(&value.target_claim_id_digest)?,
                &value.name,
                "workspace",
                bytes,
            )?;
            captured.output(
                &owner,
                PreparedRuntimeOutput::Environment {
                    reference,
                    name: value.name.clone(),
                },
            )?;
        }
        for secret in forwarded_secrets {
            if host_fetch_only.contains(secret.projection_id.as_str()) {
                continue;
            }
            let reference = captured.credential(
                &secret.projection_id,
                claim_id(&secret.target_claim_id_digest)?,
                &secret.consumer,
                &secret.consumer,
                copy_captured_bytes(&secret.value)?,
            )?;
            captured.output(
                &secret.projection_id,
                PreparedRuntimeOutput::Forward { reference },
            )?;
        }
        for context in context_injection {
            let object_id = object_id(&context.projection_id, context.source_identity.as_str())?;
            captured.object(
                object_id.clone(),
                PublicationObjectKind::Input,
                "workspace",
                copy_captured_bytes(&context.content)?,
            )?;
            captured.output(
                &context.projection_id,
                PreparedRuntimeOutput::Context {
                    object_id,
                    source_identity: context.source_identity.clone(),
                    preferred_name: context.preferred_name.clone(),
                    source_version: context.source_version.as_str().to_owned(),
                },
            )?;
        }
        if let Some(snapshot) = authentication {
            let reference = captured.credential(
                &snapshot.projection_id,
                claim_id(&snapshot.target_claim_id_digest)?,
                &snapshot.target_path,
                "codex",
                copy_captured_bytes(&snapshot.secret)?,
            )?;
            captured.output(
                &snapshot.projection_id,
                PreparedRuntimeOutput::File {
                    reference,
                    target: snapshot.target_path.clone(),
                    permissions: 0o600,
                    source_version: snapshot.source_version.as_str().to_owned(),
                },
            )?;
        }
        captured
            .definition
            .git_context_resolutions
            .sort_by(|left, right| left.projection_id().cmp(right.projection_id()));
        let bytes = Zeroizing::new(
            serde_json::to_vec(&captured.definition)
                .map_err(|_| invalid("captured definition cannot serialize"))?,
        );
        captured.object(
            Id::new("definition")?,
            PublicationObjectKind::Definition,
            "controller",
            SecretBytes::from_zeroizing(bytes),
        )?;
        // Validate the same closure and limits before any upload side effect.
        let request = captured.begin_request(Id::new("capture-validation")?, None)?;
        captured
            .definition
            .validate(&request.runtime_id, &request.project_id, &request.objects)?;
        Ok(captured)
    }

    pub fn definition(&self) -> &PreparedProjectDefinition {
        &self.definition
    }

    /// Resolve publisher paths into the selected provider's engine bindings.
    /// Only source representation changes; scope, targets and access stay fixed.
    /// Resolve and validate the complete replacement before changing this capture.
    pub fn resolve_live_sources(
        &mut self,
        mut resolve: impl FnMut(&str) -> Result<String, HostControlError>,
    ) -> Result<(), HostControlError> {
        if self.definition.live_bindings.is_empty() {
            return Ok(());
        }
        let mut definition = self.definition.clone();
        for binding in &mut definition.live_bindings {
            *binding = RuntimeLiveBinding::new(
                definition.runtime_id.clone(),
                definition.project_id.clone(),
                binding.binding_id().clone(),
                resolve(binding.source())?,
                binding.target().to_owned(),
                binding.access(),
            )
            .map_err(|_| invalid("engine live binding is invalid"))?;
        }
        let bytes = SecretBytes::from_zeroizing(Zeroizing::new(
            serde_json::to_vec(&definition)
                .map_err(|_| invalid("engine definition cannot serialize"))?,
        ));
        let mut request = self.begin_request(Id::new("engine-binding-validation")?, None)?;
        let object = request
            .objects
            .iter_mut()
            .find(|object| object.kind == PublicationObjectKind::Definition)
            .ok_or_else(|| invalid("captured definition is absent"))?;
        request.declared_bytes = request.declared_bytes - object.byte_length + bytes.len() as u64;
        object.byte_length = bytes.len() as u64;
        object.digest = Some(bytes.expose(Digest::of_bytes));
        let object = object.clone();
        request.validate()?;
        definition.validate(&request.runtime_id, &request.project_id, &request.objects)?;
        self.objects
            .insert(object.object_id.clone(), (object, bytes));
        self.definition = definition;
        Ok(())
    }

    pub fn begin_request(
        &self,
        idempotency_key: Id,
        expected_revision: Option<u64>,
    ) -> Result<BeginPublicationRequest, HostControlError> {
        let objects: Vec<_> = self
            .objects
            .values()
            .map(|(object, _)| object.clone())
            .collect();
        let request = BeginPublicationRequest {
            contract_version: "5.0.0".into(),
            operation: BeginPublicationOperation::Begin,
            runtime_id: self.definition.runtime_id.clone(),
            project_id: self.definition.project_id.clone(),
            idempotency_key,
            expected_revision,
            declared_bytes: objects.iter().map(|object| object.byte_length).sum(),
            objects,
        };
        request.validate()?;
        Ok(request)
    }

    /// Repeating this after a lost reply is safe: uploads compare each repeated
    /// chunk. A failed write is returned immediately, without implicit commit.
    pub fn write_chunks(
        &self,
        staged: &PublicationReceipt,
        mut write: impl FnMut(PublicationChunk) -> Result<PublicationReceipt, HostControlError>,
    ) -> Result<(), HostControlError> {
        self.validate_receipt(staged)?;
        for (id, (_, bytes)) in &self.objects {
            bytes.expose(|bytes| -> Result<(), HostControlError> {
                for (index, part) in bytes.chunks(64 * 1024).enumerate() {
                    let receipt = write(PublicationChunk {
                        contract_version: "5.0.0".into(),
                        operation: WritePublicationOperation::Write,
                        runtime_id: staged.runtime_id.clone(),
                        project_id: staged.project_id.clone(),
                        publication_id: staged.publication_id.clone(),
                        object_id: id.clone(),
                        offset: (index * 64 * 1024) as u64,
                        bytes: SecretBytes::from_zeroizing(Zeroizing::new(part.to_vec())),
                    })?;
                    if receipt.contract_version != "5.0.0"
                        || receipt.runtime_id != staged.runtime_id
                        || receipt.project_id != staged.project_id
                        || receipt.publication_id != staged.publication_id
                        || receipt.idempotency_key != staged.idempotency_key
                        || receipt.outcome != PublicationOutcome::Written
                        || receipt.definition_revision.is_some()
                    {
                        return Err(invalid("publication write receipt differs"));
                    }
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    pub fn commit_request(
        &self,
        staged: &PublicationReceipt,
        idempotency_key: Id,
        expected_revision: Option<u64>,
        mode: PublicationMode,
    ) -> Result<CommitPublicationRequest, HostControlError> {
        self.validate_receipt(staged)?;
        let request = CommitPublicationRequest {
            contract_version: "5.0.0".into(),
            operation: CommitPublicationOperation::Commit,
            runtime_id: staged.runtime_id.clone(),
            project_id: staged.project_id.clone(),
            publication_id: staged.publication_id.clone(),
            idempotency_key,
            expected_revision,
            mode,
            definition_object_id: Id::new("definition")?,
        };
        request.validate()?;
        Ok(request)
    }

    fn validate_receipt(&self, receipt: &PublicationReceipt) -> Result<(), HostControlError> {
        Id::new(receipt.publication_id.as_str())?;
        Id::new(receipt.idempotency_key.as_str())?;
        if receipt.contract_version != "5.0.0"
            || receipt.runtime_id != self.definition.runtime_id
            || receipt.project_id != self.definition.project_id
            || receipt.outcome != PublicationOutcome::Staged
            || receipt.definition_revision.is_some()
        {
            return Err(invalid("publication staging receipt differs"));
        }
        Ok(())
    }

    fn reference(
        &self,
        object_id: Id,
        target_claim_id: Id,
        consumer: &str,
        kind: RuntimeInputKind,
    ) -> Result<RuntimeInputReference, HostControlError> {
        Ok(RuntimeInputReference {
            runtime_id: self.definition.runtime_id.clone(),
            project_id: self.definition.project_id.clone(),
            object_id,
            consumer: Id::new(consumer)?,
            target_claim_id,
            kind,
        })
    }

    fn credential(
        &mut self,
        projection: &Id,
        claim: Id,
        target: &str,
        consumer: &str,
        content: SecretBytes,
    ) -> Result<RuntimeInputReference, HostControlError> {
        let id = object_id(projection, target)?;
        // Copied files and generated substitutions may contain credentials.
        // Preserve their bytes without exporting a content-derived identifier.
        self.object(
            id.clone(),
            PublicationObjectKind::Credential,
            consumer,
            content,
        )?;
        self.reference(id, claim, consumer, RuntimeInputKind::Credential)
    }

    fn object(
        &mut self,
        id: Id,
        kind: PublicationObjectKind,
        consumer: &str,
        content: SecretBytes,
    ) -> Result<(), HostControlError> {
        if self
            .definition
            .empty_inputs
            .iter()
            .any(|empty| empty.object_id == id)
            || self.objects.contains_key(&id)
        {
            return Err(invalid("captured publication repeats an object identity"));
        }
        if content.is_empty() && kind != PublicationObjectKind::Definition {
            self.definition.empty_inputs.push(PreparedEmptyInput {
                object_id: id,
                consumer: Id::new(consumer)?,
                kind: if kind == PublicationObjectKind::Credential {
                    RuntimeInputKind::Credential
                } else {
                    RuntimeInputKind::Copied
                },
            });
            return Ok(());
        }
        let object = PublicationObject {
            object_id: id.clone(),
            kind,
            byte_length: content.len() as u64,
            consumer: Id::new(consumer)?,
            digest: (kind != PublicationObjectKind::Credential)
                .then(|| content.expose(Digest::of_bytes)),
        };
        self.objects.insert(id, (object, content));
        Ok(())
    }

    fn output(
        &mut self,
        projection: &Id,
        output: PreparedRuntimeOutput,
    ) -> Result<(), HostControlError> {
        self.definition
            .projections
            .iter_mut()
            .find(|group| &group.projection_id == projection)
            .ok_or_else(|| invalid("captured output has no configured projection"))?
            .outputs
            .push(output);
        Ok(())
    }
}

fn copy_captured_bytes(bytes: &SecretBytes) -> Result<SecretBytes, HostControlError> {
    bytes
        .try_clone()
        .map_err(|_| invalid("captured publication input exceeds its bound"))
}

impl PreparedProjectDefinition {
    /// Deterministic policy is regenerated from the retained configuration,
    /// through the same renderer as native preparation, with no host reads.
    pub fn managed_codex_requirements(
        &self,
    ) -> Result<Option<PreparedManagedCodexRequirements>, HostControlError> {
        if self.maintenance.is_some() {
            return Ok(None);
        }
        let configuration = self
            .configuration
            .clone()
            .into_document()
            .map_err(|_| invalid("prepared configuration is invalid"))?;
        runtime_managed_codex_requirements(&configuration)
            .map_err(|_| invalid("prepared managed requirements are invalid"))
    }
}

fn object_id(projection: &Id, target: &str) -> Result<Id, HostControlError> {
    let digest = Digest::of_json(&serde_json::json!([projection, target]))
        .map_err(|_| invalid("captured object identity is invalid"))?;
    Id::new(format!("input-{}", &digest.as_str()[7..]))
}

fn invalid(message: &str) -> HostControlError {
    HostControlError::invalid(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        configuration::compile_test_plan_with_claims,
        host_control::test_support::TestDirectory,
        projections::{
            compile_projection_manifest, prepare_projection_set, projection_target_claims,
        },
        runtime_control::RuntimeController,
    };
    use serde_json::json;
    use std::{fs, path::Path};

    fn quota() -> RuntimeControllerQuota {
        RuntimeControllerQuota {
            max_environments: 4,
            max_running_environments: 4,
        }
    }

    // TC-CON-HOST-CONTROL-003 C07: the engine binding changes only delivery;
    // publisher policy and exact target/access survive publication and restore.
    #[test]
    fn c07_engine_source_resolution_is_atomic_and_survives_publication() {
        let directory = TestDirectory::new();
        fs::write(directory.path().join("canary"), b"copied-canary").unwrap();
        fs::create_dir(directory.path().join("live")).unwrap();
        let configuration = configuration();
        let prepared = prepare(&configuration, directory.path());
        let original = prepared.mounts[0].clone();
        let mut captured = capture(&configuration, prepared);
        let before = serde_json::to_vec(captured.definition()).unwrap();
        assert!(
            captured
                .resolve_live_sources(|_| Err(invalid("unavailable engine binding")))
                .is_err()
        );
        assert_eq!(serde_json::to_vec(captured.definition()).unwrap(), before);
        assert!(
            captured
                .resolve_live_sources(|_| Ok("relative".into()))
                .is_err()
        );
        assert_eq!(serde_json::to_vec(captured.definition()).unwrap(), before);
        captured
            .resolve_live_sources(|_| Ok("/engine/shared/live".into()))
            .unwrap();
        assert_eq!(
            captured.definition.live_bindings[0].source(),
            "/engine/shared/live"
        );
        assert_eq!(
            serde_json::to_value(&captured.definition.configuration).unwrap(),
            serde_json::to_value(configuration.runtime_configuration().unwrap()).unwrap()
        );
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            Id::new("runtime").unwrap(),
            quota(),
        )
        .unwrap();
        let receipt = publish(&captured, &mut controller, "engine-source");
        let restored = controller
            .load_prepared_project_inputs(
                &receipt.runtime_id,
                &receipt.project_id,
                &receipt.publication_id,
                &runtime_plan(captured.definition()),
            )
            .unwrap();
        let binding = &restored.projections.mounts[0];
        assert_eq!(binding.source_path(), Path::new("/engine/shared/live"));
        assert_eq!(binding.target_path(), original.target_path());
        assert_eq!(binding.writable(), original.writable());
        assert_eq!(
            binding.target_claim_id_digest(),
            original.target_claim_id_digest()
        );
        assert!(directory.path().join("live").is_dir());
    }

    fn runtime_plan(definition: &PreparedProjectDefinition) -> crate::configuration::ResolvedPlan {
        let configuration = definition.configuration.clone().into_document().unwrap();
        let claims = projection_target_claims(&configuration).unwrap();
        crate::configuration::compile_test_plan_with_git_contexts(
            &configuration,
            &claims,
            &definition.git_context_resolutions,
        )
    }

    // TC-CON-HOST-CONTROL-003 C07; TC-INT-HOST-CONTROL-001 I01:
    // captured Git context provenance and bytes survive publication without the
    // original checkout. This is input reconstruction, not runtime readiness.
    #[test]
    fn c07_git_context_rebuilds_its_plan_and_files_without_the_host_checkout() {
        use crate::projections::{
            ConfiguredSecretManager, ProjectionError, configured_git_context_declarations,
            prepare_git_context_checkout, prepare_projection_set_with_git_contexts_and_manager,
        };
        struct NoSecrets;
        impl ConfiguredSecretManager for NoSecrets {
            fn resolve(&mut self, _: &str, _: &str) -> Result<SecretBytes, ProjectionError> {
                panic!("this fixture has no credential source")
            }
        }
        for empty in [false, true] {
            let directory = TestDirectory::new();
            let native = directory.path().join("native");
            let checkout = native.join("checkout");
            fs::create_dir_all(&checkout).unwrap();
            if !empty {
                fs::write(checkout.join("SKILL.md"), b"captured-skill-canary").unwrap();
            }
            let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
                "schema_version":"1", "project":{"name":"git-context-publication"}, "workspace":{"mode":"local-only"},
                "skills":{"sources":[{"url":"https://example.test/selected-skills.git", "ref":"branch:main"}]}
            })).unwrap()).unwrap();
            let declaration = configured_git_context_declarations(&configuration).remove(0);
            let context =
                prepare_git_context_checkout(&declaration, &checkout, &native, &"a".repeat(40))
                    .unwrap();
            let claims = projection_target_claims(&configuration).unwrap();
            let plan = crate::configuration::compile_test_plan_with_git_contexts(
                &configuration,
                &claims,
                &[context.resolution()],
            );
            let projections = prepare_projection_set_with_git_contexts_and_manager(
                compile_projection_manifest(&configuration, &plan).unwrap(),
                &native,
                vec![context.bind(plan.fingerprint().clone())],
                &mut NoSecrets,
            )
            .unwrap();
            assert_eq!(projections.git_context_resolutions.len(), 1);
            let captured = capture(&configuration, projections);
            fs::remove_dir_all(&native).unwrap();
            let state_root = directory.path().join("runtime");
            let mut controller =
                RuntimeController::open(&state_root, Id::new("runtime").unwrap(), quota()).unwrap();
            let receipt = publish(&captured, &mut controller, "git-context");
            drop(controller);
            let controller =
                RuntimeController::open(&state_root, Id::new("runtime").unwrap(), quota()).unwrap();
            let retained = controller
                .load_committed_project_definition(
                    &receipt.runtime_id,
                    &receipt.project_id,
                    &receipt.publication_id,
                )
                .unwrap();
            let plan = runtime_plan(&retained);
            let restored = controller
                .load_prepared_project_inputs(
                    &receipt.runtime_id,
                    &receipt.project_id,
                    &receipt.publication_id,
                    &plan,
                )
                .unwrap();
            let skills = restored
                .projections
                .files
                .iter()
                .filter(|file| file.projection_id().as_str() == "git-skills-0")
                .collect::<Vec<_>>();
            assert_eq!(skills.len(), usize::from(!empty));
            if !empty {
                skills[0]
                    .try_clone_content()
                    .unwrap()
                    .expose(|bytes| assert_eq!(bytes, b"captured-skill-canary"));
            }
            let definition_value = serde_json::to_value(&retained).unwrap();
            assert_eq!(
                definition_value["gitContextResolutions"][0]["resolvedCommit"],
                "a".repeat(40)
            );
            assert!(!format!("{:?}", retained.git_context_resolutions).contains("example.test"));
            let manifest = captured
                .begin_request(Id::new("verify-context").unwrap(), None)
                .unwrap();
            for mutation in 0..5 {
                let mut changed = definition_value.clone();
                match mutation {
                    0 => {
                        changed["gitContextResolutions"][0]["resolvedCommit"] =
                            json!("not-a-commit")
                    }
                    1 => {
                        changed["gitContextResolutions"][0]["exactRefValue"] = json!("other-branch")
                    }
                    2 => {
                        changed["gitContextResolutions"][0]["remoteUrl"] =
                            json!("https://other.example.test/skills.git")
                    }
                    3 => {
                        changed["gitContextResolutions"]
                            .as_array_mut()
                            .unwrap()
                            .clear();
                    }
                    _ => {
                        let duplicate = changed["gitContextResolutions"][0].clone();
                        changed["gitContextResolutions"]
                            .as_array_mut()
                            .unwrap()
                            .push(duplicate);
                    }
                }
                let changed: PreparedProjectDefinition = serde_json::from_value(changed).unwrap();
                assert!(
                    changed
                        .validate(&receipt.runtime_id, &receipt.project_id, &manifest.objects)
                        .is_err()
                );
            }
            assert!(!native.exists());
        }
    }

    // TC-CON-HOST-CONTROL-003 C01/C07 and TC-SEC-HOST-CONTROL-001 S06:
    // live auth retains only its exact writable binding, never a copied token.
    #[test]
    fn c07_live_auth_publication_restores_only_the_selected_binding() {
        let directory = TestDirectory::new();
        let source = directory.path().join("auth.json");
        fs::write(&source, b"synthetic-live-auth-canary").unwrap();
        let configuration = ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&json!({
                "schema_version": "1", "project": {"name": "live-auth-test"},
                "workspace": {"mode": "local-only"},
                "authentication": {"codex": {"file": source}}
            }))
            .unwrap(),
        )
        .unwrap();
        let prepared = prepare(&configuration, directory.path());
        let binding = prepared.mounts[0].clone();
        assert!(binding.writable());
        assert_eq!(binding.target_path(), "/home/developer/.codex/auth.json");
        let crate::projections::AuthenticationCapture::Available(snapshot) =
            crate::projections::capture_authentication(
                prepared.authentication.clone().unwrap(),
                None,
            )
        else {
            panic!("the synthetic live source is readable");
        };
        let captured = PreparedProjectPublication::capture(
            Id::new("runtime").unwrap(),
            &configuration,
            Digest::of_text("fixture-image"),
            Platform::LinuxAmd64,
            quota(),
            &prepared,
            Some(&snapshot),
        )
        .unwrap();
        assert!(captured.objects.values().all(|(object, bytes)| {
            object.consumer.as_str() != "codex"
                && bytes.expose(|bytes| {
                    !bytes
                        .windows(b"synthetic-live-auth-canary".len())
                        .any(|value| value == b"synthetic-live-auth-canary")
                })
        }));
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            Id::new("runtime").unwrap(),
            quota(),
        )
        .unwrap();
        let receipt = publish(&captured, &mut controller, "live-auth");
        let restored = controller
            .load_prepared_project_inputs(
                &receipt.runtime_id,
                &receipt.project_id,
                &receipt.publication_id,
                &runtime_plan(&captured.definition),
            )
            .unwrap();
        assert!(restored.authentication.is_none());
        assert_eq!(restored.projections.mounts, vec![binding]);
        assert!(
            !restored
                .projections
                .files
                .iter()
                .any(|file| file.target_path().ends_with("/auth.json"))
        );
        fs::remove_file(&source).unwrap();
        let plan = compile_test_plan_with_claims(
            &configuration,
            &projection_target_claims(&configuration).unwrap(),
        );
        assert!(
            prepare_projection_set(
                compile_projection_manifest(&configuration, &plan).unwrap(),
                directory.path()
            )
            .is_err()
        );
        assert!(!source.exists());
    }

    // C07/S04: captured Git skills need their bytes, not a credential that was
    // selected solely for the completed host fetch. A shared workspace token
    // still has an explicit runtime consumer and must remain available.
    #[test]
    fn host_fetch_only_token_is_omitted_but_shared_workspace_token_is_retained() {
        use crate::projections::{ForwardedSecret, runtime_host_fetch_only_credentials};
        let directory = TestDirectory::new();
        for shared in [false, true] {
            let base = json!({"schema_version":"1", "project":{"name":"skill-publication"},
                "workspace":{"mode":"local-only"}});
            let base_configuration =
                ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&base).unwrap())
                    .unwrap();
            let mut prepared = prepare(&base_configuration, directory.path());
            let mut value = base;
            if shared {
                value["workspace"] =
                    json!({"mode":"remote","repository":{"url":"https://example.test/work.git"}});
            }
            value["skills"] = json!({"sources":[{"url":"https://example.test/skills.git", "ref":"branch:main", "authentication_host":"example.test"}]});
            value["authentication"] =
                json!({"hosts":{"example.test":{"token":"host-fetch-token-canary"}}});
            let configuration =
                ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
                    .unwrap();
            // The public host shorthand also selects GH_TOKEN. This fixture
            // selects only the normalized forward grant so no other runtime
            // consumer needs these bytes in the host-only case.
            let mut normalized =
                serde_json::to_value(configuration.runtime_configuration().unwrap()).unwrap();
            normalized["capabilities"]["credentials"]["secrets"]["items"]
                .as_array_mut()
                .unwrap()
                .retain(|secret| secret["target"]["channel"] == "runtime-forward");
            let configuration =
                serde_json::from_value::<crate::configuration::RuntimeConfiguration>(normalized)
                    .unwrap()
                    .into_document()
                    .unwrap();
            let (descriptors, claims) = runtime_projection_contract(&configuration).unwrap();
            let credential = descriptors
                .iter()
                .find(|descriptor| {
                    descriptor.mechanism()
                        == crate::projections::ProjectionTargetMechanism::OpaqueSecret
                })
                .unwrap();
            assert_eq!(
                runtime_host_fetch_only_credentials(&configuration).contains(credential.id()),
                !shared
            );
            let skill = descriptors
                .iter()
                .find(|descriptor| descriptor.id() == "git-skills-0")
                .unwrap();
            // Synthetic completed native capture of an empty selected skill tree.
            prepared.empty_trees.insert(Id::new(skill.id()).unwrap());
            let declaration =
                crate::projections::configured_git_context_declarations(&configuration).remove(0);
            prepared.git_context_resolutions.push(
                crate::configuration::GitContextResolution::new(
                    skill.id(),
                    declaration["remoteUrl"].as_str().unwrap(),
                    "branch",
                    "main",
                    "a".repeat(40),
                    Digest::of_text("empty-selected-tree"),
                    vec![],
                )
                .unwrap(),
            );
            prepared.forwarded_secrets.push(ForwardedSecret {
                projection_id: Id::new(credential.id()).unwrap(),
                target_claim_id_digest: credential.target_claim_id_digests()[0].clone(),
                consumer: "example.test".into(),
                value: SecretBytes::new(b"host-fetch-token-canary".to_vec()).unwrap(),
            });
            let captured = capture(&configuration, prepared);
            let has_token = captured
                .objects
                .values()
                .any(|(_, bytes)| bytes.expose(|bytes| bytes == b"host-fetch-token-canary"));
            assert_eq!(has_token, shared);
            let projection = captured
                .definition
                .projections
                .iter()
                .find(|projection| projection.projection_id.as_str() == credential.id())
                .unwrap();
            assert_eq!(projection.outputs.is_empty(), !shared);
            let mut controller = RuntimeController::open(
                directory
                    .path()
                    .join(if shared { "shared" } else { "host-only" }),
                Id::new("runtime").unwrap(),
                quota(),
            )
            .unwrap();
            publish(&captured, &mut controller, "skills");
            if !shared {
                let mut forged = captured.definition.clone();
                let claim = claims
                    .iter()
                    .find(|claim| {
                        Digest::of_text(&claim.claim_id) == credential.target_claim_id_digests()[0]
                    })
                    .unwrap();
                forged
                    .projections
                    .iter_mut()
                    .find(|projection| projection.projection_id.as_str() == credential.id())
                    .unwrap()
                    .outputs
                    .push(PreparedRuntimeOutput::Forward {
                        reference: captured
                            .reference(
                                Id::new("forged").unwrap(),
                                Id::new(&claim.claim_id).unwrap(),
                                "example.test",
                                RuntimeInputKind::Credential,
                            )
                            .unwrap(),
                    });
                assert!(
                    forged
                        .validate(
                            &Id::new("runtime").unwrap(),
                            &captured.definition.project_id,
                            &captured
                                .begin_request(Id::new("validate").unwrap(), None)
                                .unwrap()
                                .objects
                        )
                        .is_err()
                );
            }
        }
    }

    fn configuration() -> ConfigurationDocument {
        ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&json!({
                "schema_version": "1", "project": { "name": "capture-test" },
                "workspace": { "mode": "local-only" },
                "seed": { "files": [{ "source": "canary", "target": "/workspace/canary" }] },
                "environment": { "values": { "CAPTURE_CANARY": "captured-value" } },
                "mounts": { "read_write": [{ "source": "live", "target": "/workspace/live" }] },
                "agents": { "codex": { "commit_attribution": "Fixture <fixture@example.test>" } }
            }))
            .unwrap(),
        )
        .unwrap()
    }

    fn prepare(configuration: &ConfigurationDocument, root: &Path) -> PreparedProjectionSet {
        let claims = projection_target_claims(configuration).unwrap();
        let plan = compile_test_plan_with_claims(configuration, &claims);
        prepare_projection_set(
            compile_projection_manifest(configuration, &plan).unwrap(),
            root,
        )
        .unwrap()
    }

    fn capture(
        configuration: &ConfigurationDocument,
        prepared: PreparedProjectionSet,
    ) -> PreparedProjectPublication {
        PreparedProjectPublication::capture(
            Id::new("runtime").unwrap(),
            configuration,
            Digest::of_text("fixture-image"),
            Platform::LinuxAmd64,
            quota(),
            &prepared,
            None,
        )
        .unwrap()
    }

    fn publish(
        captured: &PreparedProjectPublication,
        controller: &mut RuntimeController,
        key: &str,
    ) -> PublicationReceipt {
        let staged = controller
            .begin_project_publication(captured.begin_request(Id::new(key).unwrap(), None).unwrap())
            .unwrap();
        captured
            .write_chunks(&staged, |chunk| {
                controller.write_project_publication(&chunk)
            })
            .unwrap();
        controller
            .commit_project_publication(
                &captured
                    .commit_request(
                        &staged,
                        Id::new(format!("commit-{key}")).unwrap(),
                        None,
                        PublicationMode::PublishLatest,
                    )
                    .unwrap(),
            )
            .unwrap()
    }

    // TC-CON-HOST-CONTROL-003 C02/C07: real native preparation, private upload
    // and reopened committed storage, with copied source absent before capture.
    #[test]
    fn c02_native_capture_publishes_exact_bytes_without_rereading_sources() {
        let directory = TestDirectory::new_in(&std::env::temp_dir());
        let source = directory.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::create_dir(source.join("live")).unwrap();
        let content = vec![b'x'; 140_000];
        fs::write(source.join("canary"), &content).unwrap();
        let configuration = configuration();
        let first = prepare(&configuration, &source);
        let repeated = prepare(&configuration, &source);
        let live_source = first.mounts[0].source_path().to_str().unwrap().to_owned();
        fs::remove_file(source.join("canary")).unwrap();
        let captured = capture(&configuration, first);
        let begin = captured
            .begin_request(Id::new("begin").unwrap(), None)
            .unwrap();
        let debug = format!("{captured:?}");
        assert!(!debug.contains("captured-value"));
        assert!(!debug.contains(&live_source));
        assert!(!debug.contains(Digest::of_bytes(&content).as_str()));
        assert!(
            begin
                .objects
                .iter()
                .filter(|object| object.kind == PublicationObjectKind::Credential)
                .all(|object| object.digest.is_none())
        );
        let schema: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
        ))
        .unwrap();
        assert!(
            jsonschema::validator_for(&schema)
                .unwrap()
                .is_valid(&serde_json::to_value(&begin).unwrap())
        );
        let store = directory.path().join("controller");
        let mut controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let receipt = publish(&captured, &mut controller, "first");
        assert_eq!(receipt.definition_revision, Some(1));
        // Recapture timestamps do not turn identical prepared bytes into a new revision.
        let repeated = capture(&configuration, repeated);
        let receipt = publish(&repeated, &mut controller, "second");
        assert_eq!(receipt.definition_revision, Some(1));
        drop(controller);
        let controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let definition = controller
            .load_published_project_definition(
                &Id::new("runtime").unwrap(),
                &Id::new("capture-test").unwrap(),
            )
            .unwrap();
        assert_eq!(definition.live_bindings[0].source(), live_source);
        assert_eq!(
            definition.live_bindings[0].access(),
            TargetAccess::ReadWrite
        );
        let requirements = definition.managed_codex_requirements().unwrap().unwrap();
        requirements
            .content
            .expose(|bytes| assert!(std::str::from_utf8(bytes).unwrap().contains("Fixture")));
        let input_directory = store
            .join("publication-inputs")
            .join(&Digest::of_text(receipt.publication_id.as_str()).as_str()[7..]);
        for (id, (manifest, expected)) in &repeated.objects {
            let path = input_directory.join(format!(
                "{}.object",
                &Digest::of_text(id.as_str()).as_str()[7..]
            ));
            let stored = fs::read(path).unwrap();
            expected.expose(|bytes| assert!(stored == bytes, "captured object differs"));
            assert_eq!(stored.len() as u64, manifest.byte_length);
        }
        let state = fs::read_to_string(store.join("controller-state.json")).unwrap();
        assert!(!state.contains("captured-value"));
        assert!(!state.contains(&live_source));
        assert!(source.join("live").is_dir());
    }

    // TC-CON-HOST-CONTROL-003 C05/C09: stop on a failed transport and resume
    // the same upload; reject a crossed receipt before handing bytes to it.
    #[test]
    fn c05_capture_retry_preserves_bytes_and_rejects_crossed_receipt_before_upload() {
        let directory = TestDirectory::new_in(&std::env::temp_dir());
        fs::write(directory.path().join("canary"), vec![b'y'; 140_000]).unwrap();
        fs::create_dir(directory.path().join("live")).unwrap();
        let configuration = configuration();
        let captured = capture(&configuration, prepare(&configuration, directory.path()));
        let store = directory.path().join("controller");
        let mut controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let staged = controller
            .begin_project_publication(
                captured
                    .begin_request(Id::new("begin").unwrap(), None)
                    .unwrap(),
            )
            .unwrap();
        let mut crossed = staged.clone();
        crossed.project_id = Id::new("other-project").unwrap();
        assert!(
            captured
                .write_chunks(&crossed, |_| panic!("no bytes may cross project scope"))
                .is_err()
        );
        let mut writes = 0;
        assert!(
            captured
                .write_chunks(&staged, |chunk| {
                    writes += 1;
                    let _ = controller.write_project_publication(&chunk)?;
                    Err(invalid("synthetic lost acknowledgement"))
                })
                .is_err()
        );
        assert_eq!(writes, 1);
        assert_eq!(
            controller.published_project_revision(&Id::new("capture-test").unwrap()),
            None
        );
        captured
            .write_chunks(&staged, |chunk| {
                controller.write_project_publication(&chunk)
            })
            .unwrap();
        let committed = controller
            .commit_project_publication(
                &captured
                    .commit_request(
                        &staged,
                        Id::new("commit").unwrap(),
                        None,
                        PublicationMode::PublishLatest,
                    )
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(committed.definition_revision, Some(1));
    }

    // TC-CON-HOST-CONTROL-003 C07: do not silently drop required capture or
    // replace managed policy with caller-provided material.
    #[test]
    fn c07_incomplete_native_capture_cannot_become_a_publication() {
        let directory = TestDirectory::new_in(&std::env::temp_dir());
        fs::write(directory.path().join("canary"), b"canary").unwrap();
        fs::create_dir(directory.path().join("live")).unwrap();
        let configuration = configuration();
        for omit_policy in [false, true] {
            let mut prepared = prepare(&configuration, directory.path());
            if omit_policy {
                prepared.managed_codex_requirements = None;
            } else {
                prepared
                    .files
                    .retain(|file| file.target_path() != "/workspace/canary");
            }
            assert!(
                PreparedProjectPublication::capture(
                    Id::new("runtime").unwrap(),
                    &configuration,
                    Digest::of_text("image"),
                    Platform::LinuxAmd64,
                    quota(),
                    &prepared,
                    None
                )
                .is_err()
            );
        }
    }

    // TC-CON-HOST-CONTROL-003 C02/C07 and TC-SEC-HOST-CONTROL-001 S04/S05:
    // selected opaque credentials remain distinct from definition metadata;
    // context delivery keeps its existing deferred target selection.
    #[test]
    fn c07_captured_auth_forwarding_and_context_keep_their_exact_consumers() {
        use crate::{
            configuration::ConfiguredSecretValue,
            projections::{
                AuthenticationCapture, ConfiguredSecretManager, ProjectionError,
                capture_authentication, prepare_projection_set_with_manager,
            },
        };
        struct Manager<'a>(&'a ConfigurationDocument);
        impl ConfiguredSecretManager for Manager<'_> {
            fn resolve(
                &mut self,
                manager: &str,
                entry: &str,
            ) -> Result<SecretBytes, ProjectionError> {
                assert_eq!(manager, "spacesuit-configuration");
                let Some(ConfiguredSecretValue::Literal(value)) = self.0.configured_secret(entry)
                else {
                    panic!("fixture credential must be explicitly selected");
                };
                SecretBytes::new(value.as_bytes().to_vec())
            }
        }
        let directory = TestDirectory::new();
        let auth = directory.path().join("auth.json");
        fs::write(
            &auth,
            b"{\"auth_mode\":\"apikey\",\"OPENAI_API_KEY\":\"synthetic-auth-canary\"}",
        )
        .unwrap();
        fs::write(directory.path().join("CONTEXT.md"), b"captured context").unwrap();
        let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version": "1", "project": { "name": "capture-test" },
            "workspace": { "mode": "remote", "repository": { "url": "https://example.test/project.git" } },
            "authentication": { "codex": { "file": auth, "mode": "copy" },
                "hosts": { "example.test": { "token": "synthetic-forward-canary" } } },
            "spacesuit_context": { "injection": { "files": ["CONTEXT.md"] } }
        })).unwrap()).unwrap();
        let claims = projection_target_claims(&configuration).unwrap();
        let plan = compile_test_plan_with_claims(&configuration, &claims);
        let mut prepared = prepare_projection_set_with_manager(
            compile_projection_manifest(&configuration, &plan).unwrap(),
            directory.path(),
            &mut Manager(&configuration),
        )
        .unwrap();
        assert_eq!(prepared.forwarded_secrets.len(), 1);
        let AuthenticationCapture::Available(authentication) =
            capture_authentication(prepared.authentication.take().unwrap(), None)
        else {
            panic!("synthetic auth source must be captured");
        };
        fs::remove_file(&auth).unwrap();
        fs::remove_file(directory.path().join("CONTEXT.md")).unwrap();
        let captured = PreparedProjectPublication::capture(
            Id::new("runtime").unwrap(),
            &configuration,
            Digest::of_text("fixture-image"),
            Platform::LinuxAmd64,
            quota(),
            &prepared,
            Some(&authentication),
        )
        .unwrap();
        let definition = serde_json::to_string(captured.definition()).unwrap();
        for canary in [
            "synthetic-auth-canary",
            "synthetic-forward-canary",
            "captured context",
        ] {
            assert!(!definition.contains(canary));
            assert!(!format!("{captured:?}").contains(canary));
        }
        assert!(captured.definition.projections.iter().flat_map(|group| &group.outputs).any(|output|
            matches!(output, PreparedRuntimeOutput::Forward { reference } if reference.consumer.as_str() == "example.test")));
        assert!(
            captured
                .objects
                .values()
                .any(|(object, bytes)| object.consumer.as_str() == "codex"
                    && object.kind == PublicationObjectKind::Credential
                    && object.digest.is_none()
                    && bytes.expose(|bytes| std::str::from_utf8(bytes)
                        .unwrap()
                        .contains("synthetic-auth-canary")))
        );
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            Id::new("runtime").unwrap(),
            quota(),
        )
        .unwrap();
        let receipt = publish(&captured, &mut controller, "captured");
        assert_eq!(receipt.definition_revision, Some(1));
        let restored = controller
            .load_prepared_project_inputs(
                &receipt.runtime_id,
                &receipt.project_id,
                &receipt.publication_id,
                &runtime_plan(&captured.definition),
            )
            .unwrap();
        assert!(restored.projections.authentication.is_none());
        assert!(
            restored
                .projections
                .files
                .iter()
                .all(|file| !file.target_path().ends_with("/.codex/auth.json"))
        );
        let authentication = restored.authentication.unwrap();
        authentication.try_clone_content().unwrap().expose(|bytes| {
            assert!(
                std::str::from_utf8(bytes)
                    .unwrap()
                    .contains("synthetic-auth-canary")
            )
        });
        assert_eq!(
            restored.projections.forwarded_secrets[0].consumer(),
            "example.test"
        );
        restored.projections.context_injection[0]
            .try_clone_content()
            .unwrap()
            .expose(|bytes| assert_eq!(bytes, b"captured context"));
    }

    fn empty_fixture() -> (TestDirectory, ConfigurationDocument, PreparedProjectionSet) {
        let directory = TestDirectory::new();
        fs::write(directory.path().join("empty-file"), b"").unwrap();
        fs::write(directory.path().join("EMPTY.md"), b"").unwrap();
        fs::create_dir(directory.path().join("empty-tree")).unwrap();
        let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version": "1", "project": { "name": "capture-test" },
            "workspace": { "mode": "local-only" },
            "seed": {
                "files": [
                    {"source": "empty-file", "target": "/workspace/empty-file"},
                    {"source": "empty-tree", "target": "/workspace/empty-tree"},
                    {"source": "missing", "target": "/workspace/optional", "required": false}
                ],
                "generate": [{"target": "/workspace/empty-generated", "content": ""}]
            },
            "environment": {"values": {"EMPTY": ""}},
            "mounts": {
                "read_only": [{"source": "missing-ro", "target": "/workspace/optional-ro", "required": false}],
                "read_write": [{"source": "missing-rw", "target": "/workspace/optional-rw", "required": false}]
            },
            "spacesuit_context": {"injection": {"files": ["EMPTY.md"]}}
        })).unwrap()).unwrap();
        let prepared = prepare(&configuration, directory.path());
        (directory, configuration, prepared)
    }

    // TC-CON-HOST-CONTROL-003 C02/C06/C07: empty content and optional absence
    // survive native capture/publication without inventing bytes or host reads.
    #[test]
    fn c02_empty_files_values_context_and_trees_publish_without_payload_objects() {
        let (directory, configuration, prepared) = empty_fixture();
        assert_eq!(prepared.empty_trees.len(), 1);
        for file in prepared.files.iter().filter(|file| file.content_len() == 0) {
            assert!(file.try_clone_content().unwrap().is_empty());
        }
        assert!(
            prepared.context_injection[0]
                .try_clone_content()
                .unwrap()
                .is_empty()
        );
        fs::remove_file(directory.path().join("empty-file")).unwrap();
        fs::remove_file(directory.path().join("EMPTY.md")).unwrap();
        fs::remove_dir(directory.path().join("empty-tree")).unwrap();
        let mut captured = capture(&configuration, prepared);
        assert_eq!(captured.definition.empty_inputs.len(), 4);
        assert!(captured.definition.live_bindings.is_empty());
        assert!(
            captured
                .objects
                .values()
                .all(|(object, bytes)| object.byte_length > 0 && !bytes.is_empty())
        );
        assert!(
            captured
                .definition
                .empty_inputs
                .iter()
                .all(|empty| !captured.objects.contains_key(&empty.object_id))
        );
        let store = directory.path().join("controller");
        let mut controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let receipt = publish(&captured, &mut controller, "empty-first");
        assert_eq!(receipt.definition_revision, Some(1));
        let input_directory = store
            .join("publication-inputs")
            .join(&Digest::of_text(receipt.publication_id.as_str()).as_str()[7..]);
        assert_eq!(
            fs::read_dir(input_directory).unwrap().count(),
            captured.objects.len()
        );
        // Empty input order has no meaning; preserve identical-publication semantics.
        captured.definition.empty_inputs.reverse();
        let definition = serde_json::to_vec(&captured.definition).unwrap();
        captured.objects.remove(&Id::new("definition").unwrap());
        captured
            .object(
                Id::new("definition").unwrap(),
                PublicationObjectKind::Definition,
                "controller",
                SecretBytes::new(definition).unwrap(),
            )
            .unwrap();
        let receipt = publish(&captured, &mut controller, "empty-reordered");
        assert_eq!(receipt.definition_revision, Some(1));
        drop(controller);
        let controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let retained = controller
            .load_published_project_definition(
                &Id::new("runtime").unwrap(),
                &Id::new("capture-test").unwrap(),
            )
            .unwrap();
        assert_eq!(retained.empty_inputs.len(), 4);
        let restored = controller
            .load_prepared_project_inputs(
                &receipt.runtime_id,
                &receipt.project_id,
                &receipt.publication_id,
                &runtime_plan(&retained),
            )
            .unwrap();
        assert_eq!(restored.projections.empty_trees.len(), 1);
        assert_eq!(
            restored
                .projections
                .files
                .iter()
                .filter(|file| file.content_len() == 0)
                .count(),
            2
        );
        assert!(restored.projections.environment[0].expose(str::is_empty));
        assert_eq!(restored.projections.context_injection[0].content_len(), 0);
        assert!(restored.projections.mounts.is_empty());
        assert_eq!(
            retained
                .projections
                .iter()
                .filter(|projection| projection.empty_tree)
                .count(),
            1
        );
    }

    // TC-CON-HOST-CONTROL-003 C07 and TC-SEC-HOST-CONTROL-001 S03/S05:
    // optional absence cannot remove a required declaration, and inline empty
    // objects obey the same exact closure, kind and consumer scope as uploads.
    #[test]
    fn c07_empty_inputs_do_not_weaken_required_capture_or_object_scope() {
        let (_directory, configuration, prepared) = empty_fixture();
        let captured = capture(&configuration, prepared);
        let manifest = captured
            .begin_request(Id::new("begin").unwrap(), None)
            .unwrap();
        let validate = |definition: &PreparedProjectDefinition| {
            definition.validate(
                &manifest.runtime_id,
                &manifest.project_id,
                &manifest.objects,
            )
        };
        for mutation in 0..6 {
            let mut definition = captured.definition.clone();
            match mutation {
                0 => definition.empty_inputs[0].consumer = Id::new("another-consumer").unwrap(),
                1 => definition.empty_inputs[0].kind = RuntimeInputKind::LiveBinding,
                2 => definition.empty_inputs[0].object_id = Id::new("definition").unwrap(),
                3 => definition.empty_inputs.push(PreparedEmptyInput {
                    object_id: Id::new("unused").unwrap(),
                    consumer: Id::new("workspace").unwrap(),
                    kind: RuntimeInputKind::Copied,
                }),
                4 => {
                    let group = definition
                        .projections
                        .iter_mut()
                        .find(|p| p.projection_id.as_str() == "codex-configuration")
                        .unwrap();
                    group.outputs.clear();
                    group.empty_tree = true;
                }
                5 => {
                    let mut value = serde_json::to_value(&definition.configuration).unwrap();
                    value["capabilities"]["hostInputs"]["copied"]["items"][2]["required"] =
                        json!(true);
                    definition.configuration = serde_json::from_value(value).unwrap();
                }
                _ => unreachable!(),
            }
            assert!(
                validate(&definition).is_err(),
                "mutation {mutation} must fail"
            );
        }
    }

    // TC-CON-HOST-CONTROL-003 C06/C07: publication retains stricter native
    // delivery limits and exact targets for generated files.
    #[test]
    fn c06_publication_enforces_native_delivery_sizes_and_generated_targets() {
        let directory = TestDirectory::new();
        fs::write(directory.path().join("canary"), b"canary").unwrap();
        fs::create_dir(directory.path().join("live")).unwrap();
        let configuration = configuration();
        let captured = capture(&configuration, prepare(&configuration, directory.path()));
        for environment in [false, true] {
            let mut definition = captured.definition.clone();
            let output = definition
                .projections
                .iter_mut()
                .flat_map(|group| &mut group.outputs)
                .find(|output| {
                    if environment {
                        matches!(output, PreparedRuntimeOutput::Environment { .. })
                    } else {
                        matches!(output, PreparedRuntimeOutput::File { .. })
                    }
                })
                .unwrap();
            let (PreparedRuntimeOutput::Environment { reference, .. }
            | PreparedRuntimeOutput::File { reference, .. }) = output
            else {
                unreachable!()
            };
            reference.kind = RuntimeInputKind::Copied;
            let mut manifest = captured
                .begin_request(Id::new("bounds").unwrap(), None)
                .unwrap();
            let object = manifest
                .objects
                .iter_mut()
                .find(|object| object.object_id == reference.object_id)
                .unwrap();
            object.kind = PublicationObjectKind::Input;
            object.digest = Some(Digest::of_text("bounded-fixture"));
            object.byte_length = if environment {
                1024 * 1024 + 1
            } else {
                16 * 1024 * 1024 + 1
            };
            manifest.declared_bytes = manifest
                .objects
                .iter()
                .map(|object| object.byte_length)
                .sum();
            assert!(manifest.validate().is_ok());
            assert!(
                definition
                    .validate(
                        &manifest.runtime_id,
                        &manifest.project_id,
                        &manifest.objects
                    )
                    .is_err()
            );
        }
        let mut definition = captured.definition.clone();
        let group = definition
            .projections
            .iter_mut()
            .find(|group| group.projection_id.as_str() == "codex-configuration")
            .unwrap();
        let PreparedRuntimeOutput::File { target, .. } = &mut group.outputs[0] else {
            unreachable!()
        };
        target.push_str("/not-the-config-file");
        let manifest = captured
            .begin_request(Id::new("target").unwrap(), None)
            .unwrap();
        assert!(
            definition
                .validate(
                    &manifest.runtime_id,
                    &manifest.project_id,
                    &manifest.objects
                )
                .is_err()
        );
    }

    // TC-CON-HOST-CONTROL-003 C07: private uploaded bytes must also satisfy
    // the native UTF-8/no-NUL environment boundary before publication commits.
    #[test]
    fn c07_invalid_environment_bytes_cannot_commit_a_definition() {
        let directory = TestDirectory::new();
        fs::write(directory.path().join("canary"), b"canary").unwrap();
        fs::create_dir(directory.path().join("live")).unwrap();
        let configuration = configuration();
        let mut controller = RuntimeController::open(
            directory.path().join("controller"),
            Id::new("runtime").unwrap(),
            quota(),
        )
        .unwrap();
        for (index, byte) in [0, 0xff].into_iter().enumerate() {
            let mut captured = capture(&configuration, prepare(&configuration, directory.path()));
            let reference = captured
                .definition
                .projections
                .iter()
                .flat_map(|group| &group.outputs)
                .find_map(|output| match output {
                    PreparedRuntimeOutput::Environment { reference, .. } => Some(reference),
                    _ => None,
                })
                .unwrap();
            let (object, bytes) = captured.objects.get_mut(&reference.object_id).unwrap();
            object.byte_length = 1;
            *bytes = SecretBytes::new(vec![byte]).unwrap();
            let staged = controller
                .begin_project_publication(
                    captured
                        .begin_request(Id::new(format!("begin-{index}")).unwrap(), None)
                        .unwrap(),
                )
                .unwrap();
            captured
                .write_chunks(&staged, |chunk| {
                    controller.write_project_publication(&chunk)
                })
                .unwrap();
            let request = captured
                .commit_request(
                    &staged,
                    Id::new(format!("commit-{index}")).unwrap(),
                    None,
                    PublicationMode::PublishLatest,
                )
                .unwrap();
            assert!(controller.commit_project_publication(&request).is_err());
            assert_eq!(
                controller.published_project_revision(&Id::new("capture-test").unwrap()),
                None
            );
        }
    }

    // TC-CON-HOST-CONTROL-003 C03/C07: exact applied publication survives a
    // newer latest pointer, source removal and Controller restart.
    #[test]
    fn c03_runtime_delivery_uses_committed_inputs_after_sources_and_latest_change() {
        let directory = TestDirectory::new();
        fs::write(directory.path().join("canary"), b"first-capture").unwrap();
        fs::create_dir(directory.path().join("live")).unwrap();
        let configuration = configuration();
        let native = prepare(&configuration, directory.path());
        let expected_mount = native.mounts[0].clone();
        let first = capture(&configuration, native);
        let store = directory.path().join("controller");
        let mut controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let receipt = publish(&first, &mut controller, "first");
        controller
            .retain_project_publication(
                &receipt.runtime_id,
                &receipt.project_id,
                &receipt.publication_id,
                crate::runtime_control::AppliedDefinitionOwner::Environment(
                    Id::new("retained-environment").unwrap(),
                ),
            )
            .unwrap();
        fs::write(directory.path().join("canary"), b"second-capture").unwrap();
        let second = capture(&configuration, prepare(&configuration, directory.path()));
        fs::remove_file(directory.path().join("canary")).unwrap();
        let staged = controller
            .begin_project_publication(
                second
                    .begin_request(Id::new("second").unwrap(), Some(1))
                    .unwrap(),
            )
            .unwrap();
        second
            .write_chunks(&staged, |chunk| {
                controller.write_project_publication(&chunk)
            })
            .unwrap();
        let newer = controller
            .commit_project_publication(
                &second
                    .commit_request(
                        &staged,
                        Id::new("second-commit").unwrap(),
                        Some(1),
                        PublicationMode::PublishLatest,
                    )
                    .unwrap(),
            )
            .unwrap();
        drop(controller);
        let controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        assert_eq!(
            controller.published_project_revision(&receipt.project_id),
            Some(2)
        );
        for (selected, expected) in [
            (&receipt, b"first-capture".as_slice()),
            (&newer, b"second-capture".as_slice()),
        ] {
            let definition = controller
                .load_committed_project_definition(
                    &selected.runtime_id,
                    &selected.project_id,
                    &selected.publication_id,
                )
                .unwrap();
            let restored = controller
                .load_prepared_project_inputs(
                    &selected.runtime_id,
                    &selected.project_id,
                    &selected.publication_id,
                    &runtime_plan(&definition),
                )
                .unwrap();
            restored
                .projections
                .files
                .iter()
                .find(|file| file.target_path() == "/workspace/canary")
                .unwrap()
                .try_clone_content()
                .unwrap()
                .expose(|bytes| assert_eq!(bytes, expected));
            assert_eq!(restored.projections.mounts[0], expected_mount);
            assert!(restored.projections.environment[0].expose(|value| value == "captured-value"));
            assert!(restored.projections.managed_codex_requirements.is_some());
            assert!(restored.authentication.is_none());
            assert_eq!(format!("{restored:?}"), "PreparedProjectInputs([PRIVATE])");
        }
        assert!(directory.path().join("live").is_dir());
    }

    // TC-CON-HOST-CONTROL-003 C07 and TC-SEC-HOST-CONTROL-001 S05:
    // staged/crossed/missing inputs and an unrelated plan never yield delivery.
    #[test]
    fn c07_runtime_delivery_rejects_uncommitted_crossed_or_unavailable_inputs() {
        let (directory, configuration, prepared) = empty_fixture();
        let captured = capture(&configuration, prepared);
        let plan = runtime_plan(&captured.definition);
        let store = directory.path().join("controller");
        let mut controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let staged = controller
            .begin_project_publication(
                captured
                    .begin_request(Id::new("stage").unwrap(), None)
                    .unwrap(),
            )
            .unwrap();
        captured
            .write_chunks(&staged, |chunk| {
                controller.write_project_publication(&chunk)
            })
            .unwrap();
        assert!(
            controller
                .load_prepared_project_inputs(
                    &staged.runtime_id,
                    &staged.project_id,
                    &staged.publication_id,
                    &plan
                )
                .is_err()
        );
        controller
            .commit_project_publication(
                &captured
                    .commit_request(
                        &staged,
                        Id::new("commit").unwrap(),
                        None,
                        PublicationMode::PublishLatest,
                    )
                    .unwrap(),
            )
            .unwrap();
        assert!(
            controller
                .load_prepared_project_inputs(
                    &Id::new("other-runtime").unwrap(),
                    &staged.project_id,
                    &staged.publication_id,
                    &plan
                )
                .is_err()
        );
        assert!(
            controller
                .load_prepared_project_inputs(
                    &staged.runtime_id,
                    &Id::new("other-project").unwrap(),
                    &staged.publication_id,
                    &plan
                )
                .is_err()
        );
        let other_configuration = self::configuration();
        let claims = projection_target_claims(&other_configuration).unwrap();
        let wrong_plan = compile_test_plan_with_claims(&other_configuration, &claims);
        assert!(
            controller
                .load_prepared_project_inputs(
                    &staged.runtime_id,
                    &staged.project_id,
                    &staged.publication_id,
                    &wrong_plan
                )
                .is_err()
        );
        let input = captured
            .objects
            .iter()
            .find(|(_, (object, _))| object.kind != PublicationObjectKind::Definition)
            .unwrap()
            .0;
        let path = store
            .join("publication-inputs")
            .join(&Digest::of_text(staged.publication_id.as_str()).as_str()[7..])
            .join(format!(
                "{}.object",
                &Digest::of_text(input.as_str()).as_str()[7..]
            ));
        fs::remove_file(&path).unwrap();
        assert!(
            controller
                .load_prepared_project_inputs(
                    &staged.runtime_id,
                    &staged.project_id,
                    &staged.publication_id,
                    &plan
                )
                .is_err()
        );
        assert!(!path.exists());
    }

    // TC-CON-HOST-CONTROL-003 C02/C07: each selected context variable keeps
    // its native identity and claim when the committed inputs are restored.
    #[test]
    fn c07_environment_context_restores_each_captured_variable() {
        let directory = TestDirectory::new();
        let base = ConfigurationDocument::from_yaml_bytes(
            br#"{"schema_version":"1","project":{"name":"context-test"},"workspace":{"mode":"local-only"}}"#,
        )
        .unwrap();
        let mut value = serde_json::to_value(base.runtime_configuration().unwrap()).unwrap();
        value["capabilities"]["hostInputs"] = json!({
            "enabled": true,
            "contexts": {"enabled": true, "items": [{
                "id": "selected-environment", "kind": "environment",
                "precedence": 1, "refresh": "create",
                "variables": [
                    {"source": "PATH", "target": "CONTEXT_FIRST"},
                    {"source": "PATH", "target": "CONTEXT_SECOND"}
                ]
            }]}
        });
        let configuration =
            serde_json::from_value::<crate::configuration::RuntimeConfiguration>(value)
                .unwrap()
                .into_document()
                .unwrap();
        let prepared = prepare(&configuration, directory.path());
        let expected: Vec<_> = prepared
            .environment
            .iter()
            .map(|value| {
                (
                    value.projection_id.clone(),
                    value.target_claim_id_digest.clone(),
                    value.name.clone(),
                    value.value_digest.clone(),
                )
            })
            .collect();
        assert_eq!(expected.len(), 2);
        let captured = capture(&configuration, prepared);
        let store = directory.path().join("controller");
        let mut controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let receipt = publish(&captured, &mut controller, "context");
        drop(controller);
        let controller =
            RuntimeController::open(&store, Id::new("runtime").unwrap(), quota()).unwrap();
        let restored = controller
            .load_prepared_project_inputs(
                &receipt.runtime_id,
                &receipt.project_id,
                &receipt.publication_id,
                &runtime_plan(&captured.definition),
            )
            .unwrap();
        assert_eq!(restored.projections.environment.len(), expected.len());
        for (actual, (id, claim, name, digest)) in
            restored.projections.environment.iter().zip(expected)
        {
            assert_eq!(actual.projection_id, id);
            assert_eq!(actual.target_claim_id_digest, claim);
            assert_eq!(actual.name, name);
            // Do not disclose the selected host value in failure diagnostics.
            assert!(actual.value_digest == digest);
            assert!(actual.expose(|value| Digest::of_text(value) == digest));
        }
    }
}
