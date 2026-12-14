//! Comparison capture shares source selection/readers with preparation, but
//! never resolves a new Git context, generates a secret, or publishes a target.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::{
    AuthenticationDelivery, AuthenticationSnapshot, ConfiguredSecretManager,
    CurrentProjectionInputs, PreparedProjectionSet, ProjectionError, SecretBytes,
    compile::{DerivedConfiguration, derive},
    contract::ProjectionDeclaration,
};
use crate::configuration::{
    ConfigurationDocument, Digest, canonical_json_bytes, compile_target_claims,
};

/// Stable keys name the declared consumer, never a credential-derived ID.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum ProjectionInputTarget {
    File {
        path: String,
    },
    Environment {
        name: String,
    },
    Forwarded {
        consumer: String,
    },
    Context {
        source_identity: Digest,
        name: String,
    },
    Authentication {
        path: String,
    },
}

enum PrivateInputValue<'a> {
    Secret(&'a SecretBytes),
    Text(&'a str),
}

impl PrivateInputValue<'_> {
    fn expose<T>(&self, consumer: impl FnOnce(&[u8]) -> T) -> T {
        match self {
            Self::Secret(value) => value.expose(consumer),
            Self::Text(value) => consumer(value.as_bytes()),
        }
    }
}

struct PrivateProjectionInput<'a> {
    target: ProjectionInputTarget,
    value: PrivateInputValue<'a>,
}

#[derive(Clone, Copy)]
enum Visibility {
    Nonsecret,
    Private,
}

struct Selection {
    derived: DerivedConfiguration,
    files: BTreeMap<String, Visibility>,
    environment: BTreeMap<String, Visibility>,
    forwarded: BTreeSet<String>,
    context: BTreeSet<String>,
    mounts: BTreeSet<String>,
    sources: Vec<Value>,
}

impl Selection {
    fn new(configuration: &ConfigurationDocument) -> Result<Self, ProjectionError> {
        let mut derived = derive(configuration)?;
        compile_target_claims(&derived.target_claims, &[])
            .map_err(|_| ProjectionError::target("comparison input targets collide"))?;
        let workspace_credential = configuration
            .resolved_value()
            .pointer("/workspace/repository/credential/id")
            .and_then(Value::as_str);
        let git_credentials = derived
            .declarations
            .iter()
            .filter_map(|declaration| {
                let ProjectionDeclaration::Context(value) = declaration else {
                    return None;
                };
                value
                    .pointer("/hostFetchAuthentication/credential/id")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .collect::<BTreeSet<_>>();
        derived
            .declarations
            .retain(|declaration| match declaration {
                // These outputs are already bound to authored configuration or to
                // their declared capture boundary, not a new comparison read.
                ProjectionDeclaration::Generated(_)
                | ProjectionDeclaration::CodexConfiguration(_) => false,
                ProjectionDeclaration::Context(value) => !value
                    .get("kind")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind.starts_with("git-")),
                ProjectionDeclaration::Secret(value) => {
                    !(matches!(
                        value.pointer("/source/kind").and_then(Value::as_str),
                        Some("generated" | "command" | "stdin" | "credential-store")
                    ) || value.pointer("/target/channel").and_then(Value::as_str)
                        == Some("runtime-forward")
                        && value.get("id").and_then(Value::as_str).is_some_and(|id| {
                            git_credentials.contains(id) && workspace_credential != Some(id)
                        }))
                }
                _ => true,
            });
        let mut selection = Self {
            derived,
            files: BTreeMap::new(),
            environment: BTreeMap::new(),
            forwarded: BTreeSet::new(),
            context: BTreeSet::new(),
            mounts: BTreeSet::new(),
            sources: Vec::new(),
        };
        for declaration in &selection.derived.declarations {
            match declaration {
                ProjectionDeclaration::Copied(value) => {
                    selection
                        .files
                        .insert(text(value, "id")?.to_owned(), Visibility::Private);
                }
                ProjectionDeclaration::Kubeconfig { copied, .. } => {
                    selection
                        .files
                        .insert(text(copied, "id")?.to_owned(), Visibility::Private);
                }
                ProjectionDeclaration::Environment(value) => {
                    let visibility = if value.pointer("/source/kind").and_then(Value::as_str)
                        == Some("inline-non-secret")
                    {
                        Visibility::Nonsecret
                    } else {
                        Visibility::Private
                    };
                    selection
                        .environment
                        .insert(text(value, "target")?.to_owned(), visibility);
                    selection.sources.push(
                        json!({"environment": value.get("target"), "source": value.get("source")}),
                    );
                }
                ProjectionDeclaration::Context(value)
                    if value.get("kind").and_then(Value::as_str) == Some("environment") =>
                {
                    for variable in value
                        .get("variables")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        selection
                            .environment
                            .insert(text(variable, "target")?.to_owned(), Visibility::Private);
                        selection.sources.push(json!({"environment": variable.get("target"), "source": variable.get("source")}));
                    }
                }
                ProjectionDeclaration::Context(value)
                | ProjectionDeclaration::SshContext { value, .. } => {
                    let visibility = if matches!(
                        value.get("kind").and_then(Value::as_str),
                        Some("instructions" | "skills")
                    ) {
                        Visibility::Nonsecret
                    } else {
                        Visibility::Private
                    };
                    selection
                        .files
                        .insert(text(value, "id")?.to_owned(), visibility);
                }
                ProjectionDeclaration::Secret(value) => {
                    let target = value
                        .get("target")
                        .ok_or_else(|| ProjectionError::contract("a secret target is absent"))?;
                    match text(target, "channel")? {
                        "runtime-secret-file" => {
                            selection
                                .files
                                .insert(text(value, "id")?.to_owned(), Visibility::Private);
                        }
                        "runtime-secret-environment" => {
                            selection
                                .environment
                                .insert(text(target, "name")?.to_owned(), Visibility::Private);
                        }
                        "runtime-forward" => {
                            selection
                                .forwarded
                                .insert(text(target, "consumer")?.to_owned());
                        }
                        _ => {
                            return Err(ProjectionError::contract(
                                "the selected secret channel is unavailable",
                            ));
                        }
                    }
                    let mut source = value
                        .get("source")
                        .cloned()
                        .ok_or_else(|| ProjectionError::contract("a secret source is absent"))?;
                    // Literal/dotenv entry IDs currently derive from secret bytes.
                    // They may correlate private preparation, never a public identity.
                    if source.get("managerId").and_then(Value::as_str)
                        == Some("spacesuit-configuration")
                    {
                        source
                            .as_object_mut()
                            .expect("validated source object")
                            .remove("entryId");
                    }
                    selection
                        .sources
                        .push(json!({"target": target, "source": source}));
                }
                ProjectionDeclaration::PersonalCodexInstructions => {
                    for (id, _) in super::PERSONAL_CODEX_INSTRUCTION_FILES {
                        selection.files.insert(id.to_owned(), Visibility::Nonsecret);
                    }
                }
                ProjectionDeclaration::SpacesuitContext(value) => {
                    selection.context.insert(text(value, "id")?.to_owned());
                }
                ProjectionDeclaration::Mount { value, .. } => {
                    selection.mounts.insert(text(value, "id")?.to_owned());
                }
                ProjectionDeclaration::Generated(_)
                | ProjectionDeclaration::CodexConfiguration(_) => {
                    unreachable!("excluded comparison output")
                }
            }
        }
        selection
            .sources
            .sort_by_cached_key(|value| value.to_string());
        Ok(selection)
    }
}

/// Capture only currently eligible selected sources. No provider, plan, image,
/// Git resolution, generated-secret rotation, or target publication is involved.
pub fn capture_current_projection_inputs(
    configuration: &ConfigurationDocument,
    project_root: &Path,
    manager: &mut dyn ConfiguredSecretManager,
) -> Result<CurrentProjectionInputs, ProjectionError> {
    let selection = Selection::new(configuration)?;
    let mut prepared = super::prepare::prepare_selected_sources(
        configuration.runtime_user(),
        &selection.derived.descriptors,
        &selection.derived.declarations,
        project_root,
        &mut BTreeMap::new(),
        manager,
    )?;
    let mut authentication = None;
    if let Some(intent) = &selection.derived.authentication {
        let source = intent.source_path()?;
        match intent.delivery {
            AuthenticationDelivery::Copy => {
                // Unavailable copy sources retain prior-or-none behavior. Their
                // absence cannot compare equal to stored credential bytes.
                authentication = super::source::read_stable(&source).ok();
            }
            AuthenticationDelivery::Live => {
                prepared.mounts.push(super::source::authentication_mount(
                    crate::host_control::Id::new(&intent.projection_id).map_err(|_| {
                        ProjectionError::contract("invalid authentication source identity")
                    })?,
                    Digest::of_text(&intent.target_claim_id),
                    &source,
                    intent.target_path.clone(),
                    intent.writable,
                    intent.follow_symlink,
                )?)
            }
        }
    }
    classify(
        configuration,
        &selection,
        &prepared,
        authentication.as_ref(),
    )
}

/// Derive comparison metadata from the exact bytes already accepted for this
/// definition. This never reopens the original host source.
pub fn current_projection_inputs_from_prepared(
    configuration: &ConfigurationDocument,
    prepared: &PreparedProjectionSet,
    authentication: Option<&AuthenticationSnapshot>,
) -> Result<CurrentProjectionInputs, ProjectionError> {
    let selection = Selection::new(configuration)?;
    if authentication.is_some_and(|snapshot| {
        selection
            .derived
            .authentication
            .as_ref()
            .is_none_or(|intent| {
                intent.delivery != AuthenticationDelivery::Copy
                    || intent.target_path != snapshot.target_path
            })
    }) {
        return Err(ProjectionError::authentication_unavailable());
    }
    classify(
        configuration,
        &selection,
        prepared,
        authentication.map(|snapshot| &snapshot.secret),
    )
}

fn classify(
    configuration: &ConfigurationDocument,
    selection: &Selection,
    prepared: &PreparedProjectionSet,
    authentication: Option<&SecretBytes>,
) -> Result<CurrentProjectionInputs, ProjectionError> {
    let mut capture = Capture::default();
    for file in &prepared.files {
        if let Some(visibility) = selection.files.get(file.projection_id.as_str()) {
            capture.bytes(
                ProjectionInputTarget::File {
                    path: file.target_path.clone(),
                },
                json!({"permissions": file.permissions}),
                *visibility,
                PrivateInputValue::Secret(&file.content),
            )?;
        }
    }
    for binding in &prepared.environment {
        if let Some(visibility) = selection.environment.get(&binding.name) {
            capture.bytes(
                ProjectionInputTarget::Environment {
                    name: binding.name.clone(),
                },
                json!({}),
                *visibility,
                PrivateInputValue::Text(&binding.value),
            )?;
        }
    }
    for secret in &prepared.forwarded_secrets {
        if selection.forwarded.contains(&secret.consumer) {
            capture.bytes(
                ProjectionInputTarget::Forwarded {
                    consumer: secret.consumer.clone(),
                },
                json!({}),
                Visibility::Private,
                PrivateInputValue::Secret(&secret.value),
            )?;
        }
    }
    for file in &prepared.context_injection {
        if selection.context.contains(file.projection_id.as_str()) {
            capture.bytes(
                ProjectionInputTarget::Context {
                    source_identity: file.source_identity.clone(),
                    name: file.preferred_name.clone(),
                },
                json!({}),
                Visibility::Nonsecret,
                PrivateInputValue::Secret(&file.content),
            )?;
        }
    }
    for mount in &prepared.mounts {
        if selection.mounts.contains(mount.projection_id.as_str())
            || selection
                .derived
                .authentication
                .as_ref()
                .is_some_and(|intent| {
                    intent.delivery == AuthenticationDelivery::Live
                        && intent.projection_id == mount.projection_id.as_str()
                })
        {
            capture.metadata(ProjectionInputTarget::File { path: mount.target_path.clone() }, json!({
                "sourcePath": mount.source_path_digest, "entryType": mount.entry_type, "writable": mount.writable,
            }))?;
        }
    }
    if let Some(intent) = &selection.derived.authentication
        && intent.delivery == AuthenticationDelivery::Copy
    {
        let target = ProjectionInputTarget::Authentication {
            path: intent.target_path.clone(),
        };
        if let Some(value) = authentication {
            capture.bytes(
                target,
                json!({"available": true}),
                Visibility::Private,
                PrivateInputValue::Secret(value),
            )?;
        } else {
            capture.metadata(target, json!({"available": false}))?;
        }
    }
    let nonsecret_input_fingerprint = Digest::of_json(&json!({
        "configuration": configuration.configuration_digest(),
        "githubConnector": configuration.github_connector_enabled(),
        "sources": selection.sources,
        "inputs": capture.metadata.into_iter().collect::<Vec<_>>(),
    }))
    .map_err(|_| ProjectionError::contract("comparison inputs are not canonical"))?;
    let private_input_digest =
        private_input_digest(&nonsecret_input_fingerprint, &capture.private_inputs)?;
    Ok(CurrentProjectionInputs {
        nonsecret_input_fingerprint,
        private_input_digest,
    })
}

#[derive(Default)]
struct Capture<'a> {
    metadata: BTreeMap<ProjectionInputTarget, Value>,
    private_inputs: Vec<PrivateProjectionInput<'a>>,
    bytes: usize,
}

impl<'a> Capture<'a> {
    fn metadata(
        &mut self,
        target: ProjectionInputTarget,
        metadata: Value,
    ) -> Result<(), ProjectionError> {
        if self.metadata.insert(target, metadata).is_some() || self.metadata.len() > 10_000 {
            return Err(ProjectionError::target(
                "comparison input targets are repeated or exceed their bound",
            ));
        }
        Ok(())
    }

    fn bytes(
        &mut self,
        target: ProjectionInputTarget,
        mut metadata: Value,
        visibility: Visibility,
        value: PrivateInputValue<'a>,
    ) -> Result<(), ProjectionError> {
        self.bytes = self
            .bytes
            .checked_add(value.expose(<[u8]>::len))
            .filter(|total| *total <= 256 * 1024 * 1024)
            .ok_or_else(|| ProjectionError::source("comparison inputs exceed their byte bound"))?;
        match visibility {
            Visibility::Nonsecret => {
                metadata["contentDigest"] = json!(value.expose(Digest::of_bytes));
            }
            Visibility::Private => {
                metadata["private"] = json!(true);
                self.private_inputs.push(PrivateProjectionInput {
                    target: target.clone(),
                    value,
                });
            }
        }
        self.metadata(target, metadata)
    }
}

impl CurrentProjectionInputs {
    /// Reject malformed private input material before selecting any comparison.
    pub fn validate(&self) -> Result<(), ProjectionError> {
        if self.private_input_digest.len() != 32 {
            return Err(ProjectionError::contract(
                "private input comparison digest must contain exactly 32 bytes",
            ));
        }
        Ok(())
    }

    /// Compare with a previously accepted transient capture owned by the caller.
    pub fn matches(&self, current: &Self) -> Result<bool, ProjectionError> {
        self.validate()?;
        current.validate()?;
        if self.nonsecret_input_fingerprint != current.nonsecret_input_fingerprint {
            return Ok(false);
        }
        Ok(self.private_input_digest.expose(|left| {
            current.private_input_digest.expose(|right| {
                left.iter()
                    .zip(right)
                    .fold(0u8, |difference, (left, right)| difference | (left ^ right))
                    == 0
            })
        }))
    }
}

fn private_input_digest(
    nonsecret_input_fingerprint: &Digest,
    inputs: &[PrivateProjectionInput<'_>],
) -> Result<SecretBytes, ProjectionError> {
    let mut ordered = Vec::with_capacity(inputs.len());
    for input in inputs {
        let identity = serde_json::to_value(&input.target)
            .map_err(|_| ProjectionError::contract("comparison input target is not canonical"))?;
        let identity = canonical_json_bytes(&identity)
            .map_err(|_| ProjectionError::contract("comparison input target is not canonical"))?;
        ordered.push((identity, &input.value));
    }
    ordered.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    let mut digest = Sha256::new();
    digest.update(b"spacesuit.private-input-comparison/v1\0");
    digest.update(nonsecret_input_fingerprint.as_str().as_bytes());
    digest.update((ordered.len() as u64).to_be_bytes());
    for (identity, value) in ordered {
        digest.update((identity.len() as u64).to_be_bytes());
        digest.update(identity);
        value.expose(|bytes| {
            digest.update((bytes.len() as u64).to_be_bytes());
            digest.update(bytes);
        });
    }
    SecretBytes::new(digest.finalize().to_vec())
}

/// Compare all accepted outputs, including values deliberately not recaptured
/// for ordinary source comparison. Random source versions and plan claim IDs
/// describe capture/authority, not a change to the accepted payload.
pub fn prepared_projection_inputs_equal(
    left: &PreparedProjectionSet,
    left_authentication: Option<&AuthenticationSnapshot>,
    right: &PreparedProjectionSet,
    right_authentication: Option<&AuthenticationSnapshot>,
) -> bool {
    same_entries(
        &left.mounts,
        &right.mounts,
        |mount| mount.target_path.clone(),
        |a, b| {
            a.source_path == b.source_path
                && a.entry_type == b.entry_type
                && a.writable == b.writable
        },
    ) && same_entries(
        &left.files,
        &right.files,
        |file| file.target_path.clone(),
        |a, b| a.permissions == b.permissions && same_bytes(&a.content, &b.content),
    ) && same_entries(
        &left.environment,
        &right.environment,
        |value| value.name.clone(),
        |a, b| a.value.as_str() == b.value.as_str(),
    ) && same_entries(
        &left.context_injection,
        &right.context_injection,
        |file| (file.source_identity.clone(), file.preferred_name.clone()),
        |a, b| same_bytes(&a.content, &b.content),
    ) && same_entries(
        &left.forwarded_secrets,
        &right.forwarded_secrets,
        |value| value.consumer.clone(),
        |a, b| same_bytes(&a.value, &b.value),
    ) && match (
        &left.managed_codex_requirements,
        &right.managed_codex_requirements,
    ) {
        (None, None) => true,
        (Some(a), Some(b)) => same_bytes(&a.content, &b.content),
        _ => false,
    } && match (left_authentication, right_authentication) {
        (None, None) => true,
        (Some(a), Some(b)) => a.target_path == b.target_path && same_bytes(&a.secret, &b.secret),
        _ => false,
    }
}

fn same_entries<T, K: Ord>(
    left: &[T],
    right: &[T],
    key: impl Fn(&T) -> K,
    equal: impl Fn(&T, &T) -> bool,
) -> bool {
    let a = left
        .iter()
        .map(|value| (key(value), value))
        .collect::<BTreeMap<_, _>>();
    let b = right
        .iter()
        .map(|value| (key(value), value))
        .collect::<BTreeMap<_, _>>();
    a.len() == left.len()
        && b.len() == right.len()
        && a.len() == b.len()
        && a.iter()
            .all(|(key, value)| b.get(key).is_some_and(|other| equal(value, other)))
}

fn same_bytes(left: &SecretBytes, right: &SecretBytes) -> bool {
    left.expose(|left| right.expose(|right| left == right))
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, ProjectionError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| ProjectionError::contract("a comparison declaration is incomplete"))
}

#[cfg(test)]
#[path = "current_inputs_tests.rs"]
mod tests;
