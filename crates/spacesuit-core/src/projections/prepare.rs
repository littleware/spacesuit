use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env, fs,
    path::{Component, Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::{
    AuthenticationWarning, BoundGitContext, ContextInjectionFile, ForwardedSecret,
    PERSONAL_CODEX_INSTRUCTION_FILES, PreparedGitContext, PreparedManagedCodexRequirements,
    PreparedProjectionSet, ProjectionDescriptor, ProjectionEnvironment, ProjectionError,
    ProjectionFile, ProjectionManifest, ProjectionMount, ProjectionTargetMechanism, SecretBytes,
    SourceVersion,
    contract::{ManagedCodexRequirementsIntent, PreparedGitContextFile, ProjectionDeclaration},
    kubeconfig::{KUBECONFIG_PROJECTION_ID, transform as transform_kubeconfig},
    source::{read_stable, read_stable_allow_empty},
};
use crate::{
    configuration::{ConfigurationDocument, Digest, GitContextResolution},
    host_control::Id,
};

const MAX_CONTEXT_FILES: usize = 10_000;
const MAX_CONTEXT_BYTES: usize = 256 * 1024 * 1024;
const MAX_ENVIRONMENT_BYTES: usize = 1024 * 1024;
const MAX_CONTEXT_INJECTION_FILES: usize = 64;
const CODEX_COMMIT_ATTRIBUTION_HOOK: &str =
    "/usr/local/bin/spacesuit-codex-commit-attribution-hook";

/// Host-owned adapter for an explicitly configured secret manager. The
/// projection layer supplies only opaque manager and entry identifiers.
pub trait ConfiguredSecretManager {
    fn resolve(&mut self, manager_id: &str, entry_id: &str)
    -> Result<SecretBytes, ProjectionError>;
}

#[must_use]
pub fn configured_git_context_declarations(configuration: &ConfigurationDocument) -> Vec<Value> {
    let value = configuration.resolved_value();
    if value
        .pointer("/capabilities/hostInputs")
        .and_then(|value| value.get("enabled"))
        .and_then(Value::as_bool)
        != Some(true)
        || value
            .pointer("/capabilities/hostInputs/contexts")
            .and_then(|value| value.get("enabled"))
            .and_then(Value::as_bool)
            != Some(true)
    {
        return Vec::new();
    }
    value
        .pointer("/capabilities/hostInputs/contexts/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|value| {
            value
                .get("kind")
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.starts_with("git-"))
        })
        .cloned()
        .collect()
}

/// Resolve one explicitly configured runtime-forward value for a host-only
/// discovery consumer before the accepted plan can be compiled. No adjacent
/// credential or ambient source is searched.
pub fn resolve_declared_forward_secret(
    configuration: &ConfigurationDocument,
    projection_id: &str,
    project_root: &Path,
    manager: &mut dyn ConfiguredSecretManager,
) -> Result<(String, SecretBytes), ProjectionError> {
    let credentials = configuration
        .resolved_value()
        .pointer("/capabilities/credentials")
        .filter(|value| value.get("enabled").and_then(Value::as_bool) == Some(true))
        .ok_or_else(|| ProjectionError::source("the selected credential set is unavailable"))?;
    let secrets = credentials
        .get("secrets")
        .filter(|value| value.get("enabled").and_then(Value::as_bool) == Some(true))
        .and_then(|value| value.get("items"))
        .and_then(Value::as_array)
        .ok_or_else(|| ProjectionError::source("the selected credential set is unavailable"))?;
    let mut matches = secrets
        .iter()
        .filter(|value| value.get("id").and_then(Value::as_str) == Some(projection_id));
    let declaration = matches
        .next()
        .ok_or_else(|| ProjectionError::source("the selected credential is unavailable"))?;
    if matches.next().is_some() {
        return Err(ProjectionError::contract(
            "the selected credential identifier is ambiguous",
        ));
    }
    let target = declaration
        .get("target")
        .ok_or_else(|| ProjectionError::contract("a secret target is absent"))?;
    if text(target, "channel")? != "runtime-forward" {
        return Err(ProjectionError::contract(
            "a host discovery credential must use runtime-forward",
        ));
    }
    let source = declaration
        .get("source")
        .ok_or_else(|| ProjectionError::contract("a secret source is absent"))?;
    if text(source, "kind")? == "generated" {
        return Err(ProjectionError::contract(
            "a generated secret cannot authenticate host discovery",
        ));
    }
    Ok((
        text(target, "consumer")?.to_owned(),
        resolve_secret_source(source, project_root, manager)?,
    ))
}

/// Resolve one explicitly selected read-only SSH context for a host-side Git
/// fetch. Only the named context and its selected key/known-hosts files are
/// read; no ambient SSH configuration or agent is consulted.
pub fn resolve_declared_ssh_material(
    configuration: &ConfigurationDocument,
    projection_id: &str,
    project_root: &Path,
) -> Result<(SecretBytes, SecretBytes), ProjectionError> {
    let contexts = configuration
        .resolved_value()
        .pointer("/capabilities/hostInputs")
        .filter(|value| value.get("enabled").and_then(Value::as_bool) == Some(true))
        .and_then(|value| value.get("contexts"))
        .filter(|value| value.get("enabled").and_then(Value::as_bool) == Some(true))
        .and_then(|value| value.get("items"))
        .and_then(Value::as_array)
        .ok_or_else(|| ProjectionError::source("the selected SSH context is unavailable"))?;
    let mut matches = contexts
        .iter()
        .filter(|value| value.get("id").and_then(Value::as_str) == Some(projection_id));
    let declaration = matches
        .next()
        .ok_or_else(|| ProjectionError::source("the selected SSH context is unavailable"))?;
    if matches.next().is_some() {
        return Err(ProjectionError::contract(
            "the selected SSH context identifier is ambiguous",
        ));
    }
    resolve_ssh_material_from_declaration(declaration, project_root)
}

fn resolve_ssh_material_from_declaration(
    declaration: &Value,
    project_root: &Path,
) -> Result<(SecretBytes, SecretBytes), ProjectionError> {
    if text(declaration, "kind")? != "ssh"
        || declaration.pointer("/target/base").and_then(Value::as_str) != Some("environment-home")
        || declaration.pointer("/target/path").and_then(Value::as_str) != Some(".ssh")
        || permissions(declaration)? != 0o400
    {
        return Err(ProjectionError::contract(
            "a Git SSH credential must name one read-only .ssh context",
        ));
    }
    let source = resolve_host_path(
        declaration
            .get("source")
            .ok_or_else(|| ProjectionError::contract("an SSH context source is absent"))?,
        project_root,
        true,
    )?
    .expect("a required SSH context source is present");
    let mut selected = read_selected_context_tree(
        &source,
        &string_array(declaration, "includes")?,
        &string_array(declaration, "excludes")?,
        false,
    )?;
    let known_hosts = selected
        .remove("known_hosts")
        .ok_or_else(|| ProjectionError::context("the selected SSH context has no known_hosts"))?;
    let private_key_names = selected
        .keys()
        .filter(|name| {
            !name.contains('/')
                && name.as_str() != "config"
                && !name.ends_with(".pub")
                && !name.starts_with("known_hosts")
        })
        .cloned()
        .collect::<Vec<_>>();
    if private_key_names.len() != 1 {
        return Err(ProjectionError::context(
            "the selected SSH context must contain exactly one private key",
        ));
    }
    let private_key = selected
        .remove(&private_key_names[0])
        .expect("the selected private key is present");
    if private_key.is_empty() || known_hosts.is_empty() {
        return Err(ProjectionError::source(
            "the selected SSH context contains an empty required file",
        ));
    }
    Ok((private_key, known_hosts))
}

struct UnavailableConfiguredSecretManager;

impl ConfiguredSecretManager for UnavailableConfiguredSecretManager {
    fn resolve(
        &mut self,
        _manager_id: &str,
        _entry_id: &str,
    ) -> Result<SecretBytes, ProjectionError> {
        Err(ProjectionError::source(
            "the selected configured secret manager is unavailable",
        ))
    }
}

/// Resolve the already accepted projection declarations against one explicit
/// native project root. No ambient directory or environment enumeration is
/// performed.
pub fn prepare_projection_set(
    manifest: ProjectionManifest,
    project_root: &Path,
) -> Result<PreparedProjectionSet, ProjectionError> {
    prepare_projection_set_with_manager(
        manifest,
        project_root,
        &mut UnavailableConfiguredSecretManager,
    )
}

pub fn prepare_projection_set_with_manager(
    manifest: ProjectionManifest,
    project_root: &Path,
    manager: &mut dyn ConfiguredSecretManager,
) -> Result<PreparedProjectionSet, ProjectionError> {
    prepare_projection_set_with_git_contexts_and_manager(
        manifest,
        project_root,
        Vec::new(),
        manager,
    )
}

pub fn prepare_projection_set_with_git_contexts_and_manager(
    manifest: ProjectionManifest,
    project_root: &Path,
    git_contexts: Vec<BoundGitContext>,
    manager: &mut dyn ConfiguredSecretManager,
) -> Result<PreparedProjectionSet, ProjectionError> {
    let project_root = fs::canonicalize(project_root)
        .map_err(|_| ProjectionError::source("the selected project root is unavailable"))?;
    if !project_root.is_dir() {
        return Err(ProjectionError::source(
            "the selected project root is not a directory",
        ));
    }
    let ProjectionManifest {
        plan_fingerprint,
        runtime_user,
        descriptors,
        declarations,
        authentication,
        managed_codex_requirements,
    } = manifest;
    let managed_codex_requirements = managed_codex_requirements
        .map(prepare_managed_codex_requirements)
        .transpose()?;
    let mut bound_git_contexts = BTreeMap::new();
    for context in git_contexts {
        if context.plan_fingerprint != plan_fingerprint {
            return Err(ProjectionError::contract(
                "a prepared Git context is not bound to the accepted plan",
            ));
        }
        let id = context.projection_id.as_str().to_owned();
        if bound_git_contexts.insert(id, context).is_some() {
            return Err(ProjectionError::contract(
                "prepared Git context identifiers are not unique",
            ));
        }
    }
    let mut git_contexts = bound_git_contexts;
    let mut mounts = Vec::new();
    let mut environment = Vec::new();
    let mut files = Vec::new();
    let mut context_injection = Vec::new();
    let mut forwarded_secrets = Vec::new();
    let mut substitution_values = BTreeMap::<String, Zeroizing<String>>::new();

    // Values and opaque secrets are resolved first so a generated file can
    // explicitly reference them without searching ambient state.
    for declaration in &declarations {
        match declaration {
            ProjectionDeclaration::Environment(value) => prepare_environment_value(
                value,
                &descriptors,
                &mut environment,
                &mut substitution_values,
            )?,
            ProjectionDeclaration::Context(value)
                if value.get("kind").and_then(Value::as_str) == Some("environment") =>
            {
                prepare_environment_context(
                    value,
                    &descriptors,
                    &mut environment,
                    &mut substitution_values,
                )?;
            }
            ProjectionDeclaration::Secret(value) => prepare_secret(
                value,
                &project_root,
                &runtime_user,
                &descriptors,
                &mut environment,
                &mut files,
                &mut forwarded_secrets,
                &mut substitution_values,
                manager,
            )?,
            _ => {}
        }
    }

    for declaration in declarations {
        match declaration {
            ProjectionDeclaration::Copied(value) => prepare_copied(
                &value,
                &project_root,
                &runtime_user,
                &descriptors,
                &mut files,
            )?,
            ProjectionDeclaration::Kubeconfig {
                configuration,
                copied,
            } => prepare_kubeconfig(
                &configuration,
                &copied,
                &project_root,
                &runtime_user,
                &descriptors,
                &mut files,
            )?,
            ProjectionDeclaration::Generated(value) => prepare_generated(
                &value,
                &runtime_user,
                &descriptors,
                &substitution_values,
                &mut files,
            )?,
            ProjectionDeclaration::Mount { value, writable } => prepare_mount(
                &value,
                writable,
                &project_root,
                &runtime_user,
                &descriptors,
                &mut mounts,
            )?,
            ProjectionDeclaration::Context(value)
                if value.get("kind").and_then(Value::as_str) != Some("environment") =>
            {
                prepare_file_context(
                    &value,
                    &project_root,
                    &runtime_user,
                    &descriptors,
                    &mut git_contexts,
                    &mut files,
                )?;
            }
            ProjectionDeclaration::CodexConfiguration(value) => {
                prepare_codex_configuration(&value, &runtime_user, &descriptors, &mut files)?
            }
            ProjectionDeclaration::PersonalCodexInstructions => {
                prepare_personal_codex_instructions(
                    &super::compile::official_codex_home()?,
                    &runtime_user,
                    &descriptors,
                    &mut files,
                )?;
            }
            ProjectionDeclaration::SpacesuitContext(value) => {
                prepare_spacesuit_context(&value, &project_root, &mut context_injection)?
            }
            ProjectionDeclaration::Environment(_)
            | ProjectionDeclaration::Context(_)
            | ProjectionDeclaration::Secret(_) => {}
        }
    }

    if !git_contexts.is_empty() {
        return Err(ProjectionError::contract(
            "a prepared Git context has no enabled declaration",
        ));
    }

    if let Some(intent) = authentication.as_ref()
        && let Some(mount) = super::prepare_authentication_mount(intent)?
    {
        mounts.push(mount);
    }
    mounts.sort_by(|left, right| left.target_path.cmp(&right.target_path));
    environment.sort_by(|left, right| left.name.cmp(&right.name));
    files.sort_by(|left, right| left.target_path.cmp(&right.target_path));
    Ok(PreparedProjectionSet {
        mounts,
        environment,
        files,
        context_injection,
        forwarded_secrets,
        authentication,
        managed_codex_requirements,
    })
}

fn prepare_personal_codex_instructions(
    codex_home: &Path,
    runtime_user: &str,
    descriptors: &[ProjectionDescriptor],
    files: &mut Vec<ProjectionFile>,
) -> Result<(), ProjectionError> {
    for (id, filename) in PERSONAL_CODEX_INSTRUCTION_FILES {
        let content = match read_stable_allow_empty(&codex_home.join(filename)) {
            Ok(content) => content,
            Err(AuthenticationWarning::Missing) => continue,
            Err(warning) => return Err(map_source_warning(warning)),
        };
        push_file(
            id,
            descriptor_claim(descriptors, id, ProjectionTargetMechanism::Copy, 0)?,
            format!("/home/{runtime_user}/.codex/{filename}"),
            0o600,
            content,
            files,
        )?;
    }
    Ok(())
}

fn prepare_kubeconfig(
    configuration: &Value,
    copied: &Value,
    project_root: &Path,
    runtime_user: &str,
    descriptors: &[ProjectionDescriptor],
    files: &mut Vec<ProjectionFile>,
) -> Result<(), ProjectionError> {
    let first = files.len();
    prepare_copied(copied, project_root, runtime_user, descriptors, files)?;
    let target = normalize_environment_path(
        copied
            .get("target")
            .ok_or_else(|| ProjectionError::contract("kubeconfig target is absent"))?,
        runtime_user,
    )?;
    let directory = matches!(
        configuration
            .pointer("/seed/mode")
            .and_then(Value::as_str)
            .unwrap_or("config"),
        "dir" | "directory"
    );
    let config_target = if directory {
        join_environment_target(&target, "config")?
    } else {
        target
    };
    let file = files[first..]
        .iter_mut()
        .find(|file| {
            file.projection_id.as_str() == KUBECONFIG_PROJECTION_ID
                && file.target_path == config_target
        })
        .ok_or_else(|| ProjectionError::source("seeded kubeconfig file is unavailable"))?;
    transform_kubeconfig(configuration, file)
}

/// Prepare only generated project projections for an explicit sync. Copied
/// inputs, mounts, context trees, credentials, and runtime environment
/// bindings are deliberately not read or republished by this path.
pub fn prepare_generated_projection_files(
    manifest: ProjectionManifest,
) -> Result<Vec<ProjectionFile>, ProjectionError> {
    let ProjectionManifest {
        plan_fingerprint: _,
        runtime_user,
        descriptors,
        declarations,
        authentication: _,
        managed_codex_requirements: _,
    } = manifest;
    let mut ignored_environment = Vec::new();
    let mut substitutions = BTreeMap::<String, Zeroizing<String>>::new();
    for declaration in &declarations {
        match declaration {
            ProjectionDeclaration::Environment(value) => prepare_environment_value(
                value,
                &descriptors,
                &mut ignored_environment,
                &mut substitutions,
            )?,
            ProjectionDeclaration::Context(value)
                if value.get("kind").and_then(Value::as_str) == Some("environment") =>
            {
                prepare_environment_context(
                    value,
                    &descriptors,
                    &mut ignored_environment,
                    &mut substitutions,
                )?;
            }
            _ => {}
        }
    }
    let mut files = Vec::new();
    for declaration in declarations {
        if let ProjectionDeclaration::Generated(value) = declaration {
            prepare_generated(
                &value,
                &runtime_user,
                &descriptors,
                &substitutions,
                &mut files,
            )?;
        }
    }
    files.sort_by(|left, right| left.target_path.cmp(&right.target_path));
    Ok(files)
}

/// Select one exact controller-fetched Git checkout and its owner-declared
/// local overlays. The result is immutable in memory and must later be bound
/// to the plan compiled from its returned resolution.
pub fn prepare_git_context_checkout(
    declaration: &Value,
    checkout: &Path,
    project_root: &Path,
    resolved_commit: &str,
) -> Result<PreparedGitContext, ProjectionError> {
    let id = text(declaration, "id")?;
    if !text(declaration, "kind")?.starts_with("git-") {
        return Err(ProjectionError::contract(
            "a non-Git declaration cannot consume a Git checkout",
        ));
    }
    let valid_commit = matches!(resolved_commit.len(), 40 | 64)
        && resolved_commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !valid_commit {
        return Err(ProjectionError::context(
            "the fetched Git context did not resolve to a canonical commit",
        ));
    }
    let exact_ref = declaration
        .get("exactRef")
        .ok_or_else(|| ProjectionError::contract("a Git context exact ref is absent"))?;
    let exact_ref_kind = text(exact_ref, "kind")?;
    let exact_ref_value = text(exact_ref, "value")?;
    if exact_ref_kind == "commit" && exact_ref_value != resolved_commit {
        return Err(ProjectionError::context(
            "the fetched Git context commit does not match its exact ref",
        ));
    }

    let checkout = fs::canonicalize(checkout)
        .map_err(|_| ProjectionError::source("the fetched Git context is unavailable"))?;
    if !checkout.is_dir() || inspect_selected_path(&checkout).is_err() {
        return Err(ProjectionError::context(
            "the fetched Git context root is unsafe",
        ));
    }
    let project_root = fs::canonicalize(project_root)
        .map_err(|_| ProjectionError::source("the selected project root is unavailable"))?;
    let includes = string_array(declaration, "includes")?;
    let excludes = string_array(declaration, "excludes")?;
    let mut selected = read_selected_context_tree(&checkout, &includes, &excludes, true)?;
    let base_precedence = declaration
        .get("precedence")
        .and_then(Value::as_i64)
        .ok_or_else(|| ProjectionError::contract("a Git context precedence is absent"))?;
    let mut overlays = declaration
        .get("localOverlays")
        .and_then(Value::as_array)
        .ok_or_else(|| ProjectionError::contract("Git context overlays are absent"))?
        .iter()
        .map(|overlay| {
            let precedence = overlay
                .get("precedence")
                .and_then(Value::as_i64)
                .ok_or_else(|| ProjectionError::contract("overlay precedence is absent"))?;
            Ok((precedence, text(overlay, "id")?.to_owned(), overlay))
        })
        .collect::<Result<Vec<_>, ProjectionError>>()?;
    overlays.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));
    let mut seen_overlay_ids = BTreeSet::new();
    let mut overlay_order = Vec::with_capacity(overlays.len());
    for (precedence, overlay_id, overlay) in overlays {
        if precedence <= base_precedence || !seen_overlay_ids.insert(overlay_id.clone()) {
            return Err(ProjectionError::context(
                "Git context overlay precedence or identity is invalid",
            ));
        }
        let source = resolve_host_path(
            overlay
                .get("source")
                .ok_or_else(|| ProjectionError::contract("an overlay source is absent"))?,
            &project_root,
            true,
        )?
        .expect("a required overlay source is present");
        let overlay_files = read_selected_context_tree(
            &source,
            &string_array(overlay, "includes")?,
            &string_array(overlay, "excludes")?,
            false,
        )?;
        let mut explicit_overrides = string_array(overlay, "explicitOverrides")?
            .into_iter()
            .collect::<BTreeSet<_>>();
        for (relative_path, content) in overlay_files {
            if selected.contains_key(&relative_path) && !explicit_overrides.remove(&relative_path) {
                return Err(ProjectionError::context(
                    "a local overlay attempted an undeclared replacement",
                ));
            }
            selected.insert(relative_path, content);
        }
        if !explicit_overrides.is_empty() {
            return Err(ProjectionError::context(
                "a local overlay declared an unused replacement",
            ));
        }
        overlay_order.push(overlay_id);
    }
    enforce_context_bounds(&selected)?;
    let selected_content_digest = context_content_digest(&selected)?;
    let resolution = GitContextResolution::new(
        id,
        text(declaration, "remoteUrl")?,
        exact_ref_kind,
        exact_ref_value,
        resolved_commit,
        selected_content_digest.clone(),
        overlay_order,
    )
    .map_err(|_| ProjectionError::contract("the Git context resolution is invalid"))?;
    let files = selected
        .into_iter()
        .map(|(relative_path, content)| PreparedGitContextFile {
            relative_path,
            content,
        })
        .collect();
    Ok(PreparedGitContext {
        projection_id: Id::new(id)
            .map_err(|_| ProjectionError::contract("a projection identifier is invalid"))?,
        declaration_digest: Digest::of_json(declaration)
            .map_err(|_| ProjectionError::contract("a Git declaration is not canonical"))?,
        selected_content_digest,
        resolution,
        files,
    })
}

fn prepare_spacesuit_context(
    declaration: &Value,
    project_root: &Path,
    output: &mut Vec<ContextInjectionFile>,
) -> Result<(), ProjectionError> {
    if output.len() >= MAX_CONTEXT_INJECTION_FILES {
        return Err(ProjectionError::contract(
            "too many context injection sources are selected",
        ));
    }
    let source = declaration
        .get("source")
        .ok_or_else(|| ProjectionError::contract("a context injection source is absent"))?;
    if text(source, "base")? != "project" {
        return Err(ProjectionError::context(
            "a context injection source must be project-relative",
        ));
    }
    let path = resolve_host_path(source, project_root, true)?
        .expect("a required context injection source is present");
    let preferred_name = safe_context_name(&path)?;
    let content = read_stable_allow_empty(&path).map_err(map_source_warning)?;
    let integrity_digest = content.expose(Digest::of_bytes);
    output.push(ContextInjectionFile {
        projection_id: Id::new(text(declaration, "id")?)
            .map_err(|_| ProjectionError::contract("a projection identifier is invalid"))?,
        source_identity: Digest::of_json(source)
            .map_err(|_| ProjectionError::contract("a context source is not canonical"))?,
        preferred_name,
        source_version: SourceVersion::random()?,
        integrity_digest,
        content,
    });
    Ok(())
}

fn safe_context_name(path: &Path) -> Result<String, ProjectionError> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| ProjectionError::context("a context source name is not portable"))?;
    let mut safe = String::with_capacity(name.len().min(96));
    for character in name.chars() {
        if safe.len() >= 96 {
            break;
        }
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
            safe.push(character);
        } else {
            safe.push('_');
        }
    }
    if safe.is_empty() || safe == "." || safe == ".." || safe.starts_with('.') {
        safe = "SPACESUIT_CONTEXT.md".to_owned();
    }
    Ok(safe)
}

fn prepare_environment_value(
    value: &Value,
    descriptors: &[ProjectionDescriptor],
    output: &mut Vec<ProjectionEnvironment>,
    substitutions: &mut BTreeMap<String, Zeroizing<String>>,
) -> Result<(), ProjectionError> {
    let id = text(value, "id")?;
    let required = value
        .get("required")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let source = value
        .get("source")
        .ok_or_else(|| ProjectionError::contract("an environment source is absent"))?;
    let resolved = match text(source, "kind")? {
        "inline-non-secret" => Some(text(source, "value")?.to_owned()),
        "host-environment" => match env::var(text(source, "name")?) {
            Ok(value) => Some(value),
            Err(env::VarError::NotPresent) if !required => None,
            Err(_) => {
                return Err(ProjectionError::source(
                    "a selected host environment value is unavailable",
                ));
            }
        },
        _ => {
            return Err(ProjectionError::contract(
                "an environment source kind is unsupported",
            ));
        }
    };
    let Some(resolved) = resolved else {
        return Ok(());
    };
    add_environment(
        id,
        text(value, "target")?,
        resolved,
        descriptor_claim(descriptors, id, ProjectionTargetMechanism::Environment, 0)?,
        output,
        substitutions,
    )
}

fn prepare_environment_context(
    value: &Value,
    descriptors: &[ProjectionDescriptor],
    output: &mut Vec<ProjectionEnvironment>,
    substitutions: &mut BTreeMap<String, Zeroizing<String>>,
) -> Result<(), ProjectionError> {
    let id = text(value, "id")?;
    let variables = value
        .get("variables")
        .and_then(Value::as_array)
        .ok_or_else(|| ProjectionError::contract("an environment context has no variables"))?;
    for (index, variable) in variables.iter().enumerate() {
        let resolved = env::var(text(variable, "source")?).map_err(|_| {
            ProjectionError::source("a selected context environment value is unavailable")
        })?;
        let target = text(variable, "target")?;
        add_environment(
            &format!("{id}-{target}"),
            target,
            resolved,
            descriptor_claim(descriptors, id, ProjectionTargetMechanism::Context, index)?,
            output,
            substitutions,
        )?;
    }
    Ok(())
}

fn add_environment(
    id: &str,
    name: &str,
    value: String,
    target_claim_id_digest: Digest,
    output: &mut Vec<ProjectionEnvironment>,
    substitutions: &mut BTreeMap<String, Zeroizing<String>>,
) -> Result<(), ProjectionError> {
    if value.len() > MAX_ENVIRONMENT_BYTES || value.contains('\0') {
        return Err(ProjectionError::source(
            "a selected environment value is outside its bounded contract",
        ));
    }
    let projection_id =
        Id::new(id).map_err(|_| ProjectionError::contract("a projection identifier is invalid"))?;
    let value_digest = Digest::of_bytes(value.as_bytes());
    if substitutions
        .insert(id.to_owned(), Zeroizing::new(value.clone()))
        .is_some()
    {
        return Err(ProjectionError::target(
            "projection substitution identifiers are not unique",
        ));
    }
    output.push(ProjectionEnvironment {
        projection_id,
        target_claim_id_digest,
        name: name.to_owned(),
        value: Zeroizing::new(value),
        value_digest,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn prepare_secret(
    value: &Value,
    project_root: &Path,
    runtime_user: &str,
    descriptors: &[ProjectionDescriptor],
    environment: &mut Vec<ProjectionEnvironment>,
    files: &mut Vec<ProjectionFile>,
    forwarded_secrets: &mut Vec<ForwardedSecret>,
    substitutions: &mut BTreeMap<String, Zeroizing<String>>,
    manager: &mut dyn ConfiguredSecretManager,
) -> Result<(), ProjectionError> {
    let id = text(value, "id")?;
    let source = value
        .get("source")
        .ok_or_else(|| ProjectionError::contract("a secret source is absent"))?;
    let secret = resolve_secret_source(source, project_root, manager)?;
    let target = value
        .get("target")
        .ok_or_else(|| ProjectionError::contract("a secret target is absent"))?;
    let claim = descriptor_claim(descriptors, id, ProjectionTargetMechanism::OpaqueSecret, 0)?;
    match text(target, "channel")? {
        "runtime-secret-file" => {
            let text_value =
                secret.expose(|bytes| std::str::from_utf8(bytes).ok().map(str::to_owned));
            if let Some(text_value) = text_value {
                substitutions.insert(id.to_owned(), Zeroizing::new(text_value));
            }
            push_file(
                id,
                claim,
                normalize_environment_path(
                    target.get("path").ok_or_else(|| {
                        ProjectionError::contract("a secret target path is absent")
                    })?,
                    runtime_user,
                )?,
                permissions(target)?,
                secret,
                files,
            )
        }
        "runtime-secret-environment" => {
            let value = secret
                .expose(|bytes| std::str::from_utf8(bytes).ok().map(str::to_owned))
                .ok_or_else(|| {
                    ProjectionError::source("a secret environment value is not valid text")
                })?;
            add_environment(
                id,
                text(target, "name")?,
                value,
                claim,
                environment,
                substitutions,
            )
        }
        "runtime-forward" => {
            forwarded_secrets.push(ForwardedSecret {
                projection_id: Id::new(id)
                    .map_err(|_| ProjectionError::contract("a projection identifier is invalid"))?,
                target_claim_id_digest: claim,
                consumer: text(target, "consumer")?.to_owned(),
                value: secret,
            });
            Ok(())
        }
        "provider-secret-store" => Err(ProjectionError::contract(
            "the selected provider secret store is not available",
        )),
        _ => Err(ProjectionError::contract(
            "a secret target channel is unsupported",
        )),
    }
}

fn resolve_secret_source(
    source: &Value,
    project_root: &Path,
    manager: &mut dyn ConfiguredSecretManager,
) -> Result<SecretBytes, ProjectionError> {
    match text(source, "kind")? {
        "host-file" => {
            let path = resolve_host_path(
                source
                    .get("path")
                    .ok_or_else(|| ProjectionError::contract("a secret path is absent"))?,
                project_root,
                true,
            )?
            .expect("a required secret path is present");
            read_stable(&path).map_err(map_source_warning)
        }
        "host-environment" => SecretBytes::new(
            env::var(text(source, "name")?)
                .map_err(|_| {
                    ProjectionError::source("a selected secret environment value is unavailable")
                })?
                .into_bytes(),
        ),
        "generated" => generate_secret(
            source
                .get("generator")
                .ok_or_else(|| ProjectionError::contract("a secret generator is absent"))?,
        ),
        "configured-manager" => {
            manager.resolve(text(source, "managerId")?, text(source, "entryId")?)
        }
        "stdin" | "credential-store" | "command" => Err(ProjectionError::contract(
            "the selected opaque secret resolver is not available",
        )),
        _ => Err(ProjectionError::contract(
            "a secret source kind is unsupported",
        )),
    }
}

fn generate_secret(value: &Value) -> Result<SecretBytes, ProjectionError> {
    let length = value
        .get("length")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| ProjectionError::contract("a generated secret length is invalid"))?;
    let mut random = Zeroizing::new(vec![0_u8; length]);
    getrandom::getrandom(&mut random)
        .map_err(|_| ProjectionError::source("secure random generation is unavailable"))?;
    let encoded = match text(value, "kind")? {
        "random-bytes" => match text(value, "encoding")? {
            "base64" => general_purpose::STANDARD.encode(&random),
            "hex" => encode_hex(&random),
            _ => {
                return Err(ProjectionError::contract(
                    "a generated secret encoding is unsupported",
                ));
            }
        },
        "random-token" => {
            let alphabet: &[u8] = match text(value, "alphabet")? {
                "alphanumeric" => b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
                "base64url" => b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
                _ => {
                    return Err(ProjectionError::contract(
                        "a generated secret alphabet is unsupported",
                    ));
                }
            };
            random
                .iter()
                .map(|byte| char::from(alphabet[usize::from(*byte) % alphabet.len()]))
                .collect()
        }
        _ => {
            return Err(ProjectionError::contract(
                "a secret generator is unsupported",
            ));
        }
    };
    SecretBytes::new(encoded.into_bytes())
}

fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut output, "{byte:02x}").expect("writing to String cannot fail");
    }
    output
}

fn prepare_copied(
    value: &Value,
    project_root: &Path,
    runtime_user: &str,
    descriptors: &[ProjectionDescriptor],
    files: &mut Vec<ProjectionFile>,
) -> Result<(), ProjectionError> {
    let id = text(value, "id")?;
    let source_value = value
        .get("source")
        .ok_or_else(|| ProjectionError::contract("a copied source is absent"))?;
    let Some(source) = resolve_host_path(
        source_value,
        project_root,
        value
            .get("required")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    )?
    else {
        return Ok(());
    };
    let target = if let Some(target) = value.get("target") {
        normalize_environment_path(target, runtime_user)?
    } else {
        same_relative_target(source_value, runtime_user)?
    };
    prepare_file_tree(
        id,
        descriptor_claim(descriptors, id, ProjectionTargetMechanism::Copy, 0)?,
        &source,
        &target,
        permissions(value)?,
        &[],
        &[],
        files,
    )
}

fn prepare_generated(
    value: &Value,
    runtime_user: &str,
    descriptors: &[ProjectionDescriptor],
    substitutions: &BTreeMap<String, Zeroizing<String>>,
    files: &mut Vec<ProjectionFile>,
) -> Result<(), ProjectionError> {
    let id = text(value, "id")?;
    let mut content = Zeroizing::new(text(value, "content")?.to_owned());
    let entries = value
        .get("substitutions")
        .and_then(Value::as_array)
        .ok_or_else(|| ProjectionError::contract("generated substitutions are absent"))?;
    for entry in entries {
        let name = text(entry, "name")?;
        let projection = text(entry, "projection")?;
        let required = entry
            .get("required")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let token = format!("{{{{{name}}}}}");
        let replacement = substitutions.get(projection).map(|value| value.as_str());
        if required && (replacement.is_none() || !content.contains(&token)) {
            return Err(ProjectionError::source(
                "a required generated-file substitution is unavailable",
            ));
        }
        *content = content.replace(&token, replacement.unwrap_or_default());
    }
    push_file(
        id,
        descriptor_claim(descriptors, id, ProjectionTargetMechanism::Generate, 0)?,
        normalize_environment_path(
            value
                .get("target")
                .ok_or_else(|| ProjectionError::contract("a generated target is absent"))?,
            runtime_user,
        )?,
        permissions(value)?,
        SecretBytes::from_zeroizing(Zeroizing::new(content.as_bytes().to_vec())),
        files,
    )
}

fn prepare_mount(
    value: &Value,
    writable: bool,
    project_root: &Path,
    runtime_user: &str,
    descriptors: &[ProjectionDescriptor],
    mounts: &mut Vec<ProjectionMount>,
) -> Result<(), ProjectionError> {
    let id = text(value, "id")?;
    let Some(source_path) = resolve_host_path(
        value
            .get("source")
            .ok_or_else(|| ProjectionError::contract("a live source is absent"))?,
        project_root,
        value
            .get("required")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    )?
    else {
        return Ok(());
    };
    let source_text = host_path_identity_text(&source_path)?;
    let mechanism = if writable {
        ProjectionTargetMechanism::LiveReadWrite
    } else {
        ProjectionTargetMechanism::LiveReadOnly
    };
    mounts.push(ProjectionMount {
        projection_id: Id::new(id)
            .map_err(|_| ProjectionError::contract("a projection identifier is invalid"))?,
        target_claim_id_digest: descriptor_claim(descriptors, id, mechanism, 0)?,
        source_path_digest: Digest::of_text(&source_text),
        source_path,
        target_path: normalize_environment_path(
            value
                .get("target")
                .ok_or_else(|| ProjectionError::contract("a live target is absent"))?,
            runtime_user,
        )?,
        writable,
    });
    Ok(())
}

pub(super) fn host_path_identity_text(path: &Path) -> Result<String, ProjectionError> {
    let value = path
        .to_str()
        .ok_or_else(|| ProjectionError::source("a selected host path is not valid Unicode"))?;
    #[cfg(windows)]
    {
        let value = value
            .strip_prefix(r"\\?\UNC\")
            .map(|suffix| format!(r"\\{suffix}"))
            .or_else(|| value.strip_prefix(r"\\?\").map(str::to_owned))
            .unwrap_or_else(|| value.to_owned());
        let bytes = value.as_bytes();
        if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
            return Ok(format!(
                "{}{}",
                char::from(bytes[0].to_ascii_lowercase()),
                &value[1..]
            ));
        }
        Ok(value)
    }
    #[cfg(not(windows))]
    {
        Ok(value.to_owned())
    }
}

fn prepare_file_context(
    value: &Value,
    project_root: &Path,
    runtime_user: &str,
    descriptors: &[ProjectionDescriptor],
    git_contexts: &mut BTreeMap<String, BoundGitContext>,
    files: &mut Vec<ProjectionFile>,
) -> Result<(), ProjectionError> {
    let id = text(value, "id")?;
    if text(value, "kind")?.starts_with("git-") {
        let context = git_contexts.remove(id).ok_or_else(|| {
            ProjectionError::source("a Git-backed context has no exact host resolution")
        })?;
        if context.declaration_digest
            != Digest::of_json(value)
                .map_err(|_| ProjectionError::contract("a Git declaration is not canonical"))?
            || context.projection_id.as_str() != id
        {
            return Err(ProjectionError::context(
                "a prepared Git context does not match its declaration",
            ));
        }
        let mut selected = BTreeMap::new();
        for file in context.files {
            if selected.insert(file.relative_path, file.content).is_some() {
                return Err(ProjectionError::context(
                    "a prepared Git context contains duplicate paths",
                ));
            }
        }
        enforce_context_bounds(&selected)?;
        if context_content_digest(&selected)? != context.selected_content_digest {
            return Err(ProjectionError::context(
                "a prepared Git context content digest changed before publication",
            ));
        }
        let claim = descriptor_claim(descriptors, id, ProjectionTargetMechanism::Context, 0)?;
        let target = normalize_environment_path(
            value
                .get("target")
                .ok_or_else(|| ProjectionError::contract("a context target is absent"))?,
            runtime_user,
        )?;
        let mode = 0o644;
        for (relative_path, content) in selected {
            push_file(
                id,
                claim.clone(),
                join_environment_target(&target, &relative_path)?,
                mode,
                content,
                files,
            )?;
        }
        return Ok(());
    }
    let source = resolve_host_path(
        value
            .get("source")
            .ok_or_else(|| ProjectionError::contract("a context source is absent"))?,
        project_root,
        true,
    )?
    .expect("a required context source is present");
    prepare_file_tree(
        id,
        descriptor_claim(descriptors, id, ProjectionTargetMechanism::Context, 0)?,
        &source,
        &normalize_environment_path(
            value
                .get("target")
                .ok_or_else(|| ProjectionError::contract("a context target is absent"))?,
            runtime_user,
        )?,
        permissions(value)?,
        &string_array(value, "includes")?,
        &string_array(value, "excludes")?,
        files,
    )
}

fn prepare_codex_configuration(
    value: &Value,
    runtime_user: &str,
    descriptors: &[ProjectionDescriptor],
    files: &mut Vec<ProjectionFile>,
) -> Result<(), ProjectionError> {
    let value = managed_codex_configuration(value)?;
    push_file(
        "codex-configuration",
        descriptor_claim(
            descriptors,
            "codex-configuration",
            ProjectionTargetMechanism::Context,
            0,
        )?,
        format!("/home/{runtime_user}/.codex/config.toml"),
        0o600,
        SecretBytes::from_zeroizing(Zeroizing::new(render_toml(&value)?.into_bytes())),
        files,
    )
}

pub(super) fn prepare_managed_codex_requirements(
    intent: ManagedCodexRequirementsIntent,
) -> Result<PreparedManagedCodexRequirements, ProjectionError> {
    let identity = intent.into_identity();
    let trailer = format!("Co-authored-by: {}", identity.as_str());
    let instructions = format!(
        "For this environment, use exactly this Git commit attribution trailer:\n{trailer}\n\nThis configured value supersedes every other commit-attribution value.\nDo not add a different Co-authored-by trailer.\n"
    );
    let expected_hex = utf8_lower_hex(identity.as_bytes());
    let configuration = json!({
        "additional_developer_instructions": instructions,
        "features": {"hooks": true},
        "hooks": {
            "PreToolUse": [{
                "matcher": "^Bash$",
                "hooks": [{
                    "type": "command",
                    "command": format!(
                        "{CODEX_COMMIT_ATTRIBUTION_HOOK} --expected-hex {expected_hex}"
                    ),
                    "timeout": 5,
                    "async": false
                }]
            }]
        }
    });
    let content = Zeroizing::new(render_toml(&configuration)?.into_bytes());
    let integrity_digest = Digest::of_bytes(&content);
    Ok(PreparedManagedCodexRequirements {
        integrity_digest,
        content: SecretBytes::from_zeroizing(content),
    })
}

fn utf8_lower_hex(value: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(value.len() * 2);
    for byte in value {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    encoded
}

fn managed_codex_configuration(value: &Value) -> Result<Value, ProjectionError> {
    let mut value = value.clone();
    let root = value
        .as_object_mut()
        .ok_or_else(|| ProjectionError::contract("Codex configuration is not an object"))?;
    let projects = root
        .entry("projects")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| {
            ProjectionError::contract("Codex projects configuration is not an object")
        })?;
    let workspace = projects
        .entry("/workspace")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| {
            ProjectionError::contract("managed workspace configuration is not an object")
        })?;
    workspace.insert("trust_level".to_owned(), json!("trusted"));
    Ok(value)
}

#[allow(clippy::too_many_arguments)]
fn prepare_file_tree(
    id: &str,
    claim: Digest,
    source: &Path,
    target: &str,
    mode: u32,
    includes: &[String],
    excludes: &[String],
    files: &mut Vec<ProjectionFile>,
) -> Result<(), ProjectionError> {
    let metadata = fs::symlink_metadata(source)
        .map_err(|_| ProjectionError::source("a selected host file or directory is unavailable"))?;
    if metadata.is_file() {
        let content = read_stable_allow_empty(source).map_err(map_source_warning)?;
        return push_file(id, claim, target.to_owned(), mode, content, files);
    }
    if !metadata.is_dir() {
        return Err(ProjectionError::context(
            "a selected context source is not a regular file or directory",
        ));
    }
    let mut selected = Vec::new();
    collect_selected_files(source, source, includes, excludes, &mut selected)?;
    if selected.len() > MAX_CONTEXT_FILES {
        return Err(ProjectionError::source(
            "a selected context exceeds its bounded file count",
        ));
    }
    let mut total = 0_usize;
    for (relative, path) in selected {
        let content = read_stable_allow_empty(&path).map_err(map_source_warning)?;
        total = total
            .checked_add(content.len())
            .filter(|value| *value <= MAX_CONTEXT_BYTES)
            .ok_or_else(|| {
                ProjectionError::source("a selected context exceeds its bounded size")
            })?;
        push_file(
            id,
            claim.clone(),
            join_environment_target(target, &relative)?,
            mode,
            content,
            files,
        )?;
    }
    Ok(())
}

fn collect_selected_files(
    root: &Path,
    directory: &Path,
    includes: &[String],
    excludes: &[String],
    output: &mut Vec<(String, PathBuf)>,
) -> Result<(), ProjectionError> {
    collect_selected_files_with_options(root, directory, includes, excludes, false, output)
}

fn collect_selected_files_with_options(
    root: &Path,
    directory: &Path,
    includes: &[String],
    excludes: &[String],
    skip_git_metadata: bool,
    output: &mut Vec<(String, PathBuf)>,
) -> Result<(), ProjectionError> {
    for child in fs::read_dir(directory)
        .map_err(|_| ProjectionError::source("a selected context directory is unreadable"))?
    {
        let path = child
            .map_err(|_| ProjectionError::source("a selected context entry is unreadable"))?
            .path();
        if skip_git_metadata && path.file_name().is_some_and(|name| name == ".git") {
            continue;
        }
        let metadata = fs::symlink_metadata(&path)
            .map_err(|_| ProjectionError::source("a selected context entry is unreadable"))?;
        if is_link_or_reparse(&metadata) {
            return Err(ProjectionError::context(
                "a selected context contains a link or reparse point",
            ));
        }
        if metadata.is_dir() {
            collect_selected_files_with_options(
                root,
                &path,
                includes,
                excludes,
                skip_git_metadata,
                output,
            )?;
        } else if metadata.is_file() {
            let relative = path
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .map(|value| value.replace('\\', "/"))
                .ok_or_else(|| {
                    ProjectionError::context("a selected context path is not portable text")
                })?;
            let included = includes.is_empty()
                || includes
                    .iter()
                    .any(|pattern| wildcard_matches(pattern, &relative));
            let excluded = excludes
                .iter()
                .any(|pattern| wildcard_matches(pattern, &relative));
            if included && !excluded {
                output.push((relative, path));
                if output.len() > MAX_CONTEXT_FILES {
                    return Err(ProjectionError::source(
                        "a selected context exceeds its bounded file count",
                    ));
                }
            }
        } else {
            return Err(ProjectionError::context(
                "a selected context contains a non-file entry",
            ));
        }
    }
    output.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(())
}

fn read_selected_context_tree(
    source: &Path,
    includes: &[String],
    excludes: &[String],
    skip_git_metadata: bool,
) -> Result<BTreeMap<String, SecretBytes>, ProjectionError> {
    let metadata = fs::symlink_metadata(source)
        .map_err(|_| ProjectionError::source("a selected context source is unavailable"))?;
    let mut selected_paths = Vec::new();
    if metadata.is_file() {
        let relative = source
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .ok_or_else(|| ProjectionError::context("a selected context path is not portable"))?;
        let included = includes.is_empty()
            || includes
                .iter()
                .any(|pattern| wildcard_matches(pattern, &relative));
        let excluded = excludes
            .iter()
            .any(|pattern| wildcard_matches(pattern, &relative));
        if included && !excluded {
            selected_paths.push((relative, source.to_path_buf()));
        }
    } else if metadata.is_dir() {
        collect_selected_files_with_options(
            source,
            source,
            includes,
            excludes,
            skip_git_metadata,
            &mut selected_paths,
        )?;
    } else {
        return Err(ProjectionError::context(
            "a selected context source is not a regular file or directory",
        ));
    }
    let mut selected = BTreeMap::new();
    for (relative_path, path) in selected_paths {
        let content = read_stable_allow_empty(&path).map_err(map_source_warning)?;
        if selected.insert(relative_path, content).is_some() {
            return Err(ProjectionError::context(
                "a selected context contains duplicate paths",
            ));
        }
    }
    enforce_context_bounds(&selected)?;
    Ok(selected)
}

fn enforce_context_bounds(selected: &BTreeMap<String, SecretBytes>) -> Result<(), ProjectionError> {
    if selected.len() > MAX_CONTEXT_FILES {
        return Err(ProjectionError::source(
            "a selected context exceeds its bounded file count",
        ));
    }
    let total = selected.values().try_fold(0_usize, |total, content| {
        total
            .checked_add(content.len())
            .filter(|value| *value <= MAX_CONTEXT_BYTES)
            .ok_or_else(|| ProjectionError::source("a selected context exceeds its bounded size"))
    })?;
    let _ = total;
    Ok(())
}

fn context_content_digest(
    selected: &BTreeMap<String, SecretBytes>,
) -> Result<Digest, ProjectionError> {
    let manifest = selected
        .iter()
        .map(|(relative_path, content)| {
            serde_json::json!({
                "path": relative_path,
                "contentDigest": content.expose(Digest::of_bytes),
            })
        })
        .collect::<Vec<_>>();
    Digest::of_json(&serde_json::json!({ "files": manifest }))
        .map_err(|_| ProjectionError::contract("a context manifest is not canonical"))
}

fn wildcard_matches(pattern: &str, value: &str) -> bool {
    fn evaluate(
        pattern: &[u8],
        value: &[u8],
        pi: usize,
        vi: usize,
        memo: &mut HashMap<(usize, usize), bool>,
    ) -> bool {
        if let Some(result) = memo.get(&(pi, vi)) {
            return *result;
        }
        let result = if pi == pattern.len() {
            vi == value.len()
        } else if pattern[pi..].starts_with(b"**/") {
            evaluate(pattern, value, pi + 3, vi, memo)
                || (vi < value.len() && evaluate(pattern, value, pi, vi + 1, memo))
        } else if pattern[pi..].starts_with(b"**") {
            evaluate(pattern, value, pi + 2, vi, memo)
                || (vi < value.len() && evaluate(pattern, value, pi, vi + 1, memo))
        } else if pattern[pi] == b'*' {
            evaluate(pattern, value, pi + 1, vi, memo)
                || (vi < value.len()
                    && value[vi] != b'/'
                    && evaluate(pattern, value, pi, vi + 1, memo))
        } else if pattern[pi] == b'?' {
            vi < value.len() && value[vi] != b'/' && evaluate(pattern, value, pi + 1, vi + 1, memo)
        } else {
            vi < value.len()
                && pattern[pi] == value[vi]
                && evaluate(pattern, value, pi + 1, vi + 1, memo)
        };
        memo.insert((pi, vi), result);
        result
    }
    evaluate(
        pattern.as_bytes(),
        value.as_bytes(),
        0,
        0,
        &mut HashMap::new(),
    )
}

fn push_file(
    id: &str,
    target_claim_id_digest: Digest,
    target_path: String,
    permissions: u32,
    content: SecretBytes,
    files: &mut Vec<ProjectionFile>,
) -> Result<(), ProjectionError> {
    if permissions > 0o777 || !target_path.starts_with('/') {
        return Err(ProjectionError::contract(
            "a file projection target or mode is invalid",
        ));
    }
    let integrity_digest = content.expose(Digest::of_bytes);
    files.push(ProjectionFile {
        projection_id: Id::new(id)
            .map_err(|_| ProjectionError::contract("a projection identifier is invalid"))?,
        target_claim_id_digest,
        target_path,
        permissions,
        source_version: SourceVersion::random()?,
        integrity_digest,
        content,
    });
    Ok(())
}

fn descriptor_claim(
    descriptors: &[ProjectionDescriptor],
    id: &str,
    mechanism: ProjectionTargetMechanism,
    index: usize,
) -> Result<Digest, ProjectionError> {
    descriptors
        .iter()
        .find(|descriptor| descriptor.id() == id && descriptor.mechanism() == mechanism)
        .and_then(|descriptor| descriptor.target_claim_id_digests().get(index))
        .cloned()
        .ok_or_else(|| ProjectionError::target("an accepted projection claim is unavailable"))
}

fn resolve_host_path(
    value: &Value,
    project_root: &Path,
    required: bool,
) -> Result<Option<PathBuf>, ProjectionError> {
    let path = text(value, "path")?;
    let selected = match text(value, "base")? {
        "project" => project_root.join(path.replace('/', std::path::MAIN_SEPARATOR_STR)),
        "host-home" => dirs::home_dir()
            .ok_or_else(|| ProjectionError::source("the native host home is unavailable"))?
            .join(path.replace('/', std::path::MAIN_SEPARATOR_STR)),
        "absolute" => PathBuf::from(path),
        _ => {
            return Err(ProjectionError::contract(
                "a host source base is unsupported",
            ));
        }
    };
    if !selected.is_absolute() {
        return Err(ProjectionError::context(
            "a selected host source is not absolute after resolution",
        ));
    }
    let metadata = match inspect_selected_path(&selected) {
        Ok(metadata) => metadata,
        Err(SourcePathState::Missing) if !required => return Ok(None),
        Err(SourcePathState::Missing | SourcePathState::Unreadable) => {
            return Err(ProjectionError::source(
                "a selected host source is unavailable",
            ));
        }
        Err(SourcePathState::Unsafe) => {
            return Err(ProjectionError::context(
                "a selected host source contains a link or reparse point",
            ));
        }
    };
    if !metadata.is_file() && !metadata.is_dir() {
        return Err(ProjectionError::context(
            "a selected host source is not a regular file or directory",
        ));
    }
    Ok(Some(selected))
}

enum SourcePathState {
    Missing,
    Unreadable,
    Unsafe,
}

fn inspect_selected_path(path: &Path) -> Result<fs::Metadata, SourcePathState> {
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        if matches!(component, Component::Prefix(_) | Component::RootDir) {
            continue;
        }
        let metadata = fs::symlink_metadata(&current).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                SourcePathState::Missing
            } else {
                SourcePathState::Unreadable
            }
        })?;
        if is_link_or_reparse(&metadata) {
            return Err(SourcePathState::Unsafe);
        }
    }
    fs::symlink_metadata(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            SourcePathState::Missing
        } else {
            SourcePathState::Unreadable
        }
    })
}

#[cfg(windows)]
fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

fn normalize_environment_path(
    value: &Value,
    runtime_user: &str,
) -> Result<String, ProjectionError> {
    let path = text(value, "path")?.replace('\\', "/");
    let base = match text(value, "base")? {
        "workspace" => "/workspace".to_owned(),
        "environment-home" => format!("/home/{runtime_user}"),
        "absolute" if path.starts_with('/') => String::new(),
        "absolute" => {
            return Err(ProjectionError::contract(
                "an environment target is not Linux absolute",
            ));
        }
        _ => {
            return Err(ProjectionError::contract(
                "an environment target base is unsupported",
            ));
        }
    };
    join_environment_target(&base, &path)
}

fn same_relative_target(value: &Value, runtime_user: &str) -> Result<String, ProjectionError> {
    let path = text(value, "path")?.replace('\\', "/");
    match text(value, "base")? {
        "project" => join_environment_target("/workspace", &path),
        "host-home" => join_environment_target(&format!("/home/{runtime_user}"), &path),
        "absolute" if path.starts_with('/') => join_environment_target("", &path),
        _ => Err(ProjectionError::contract(
            "same-relative-path cannot map the selected host source",
        )),
    }
}

fn join_environment_target(base: &str, path: &str) -> Result<String, ProjectionError> {
    let mut components = Vec::new();
    for component in path.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                return Err(ProjectionError::context(
                    "an environment target contains parent traversal",
                ));
            }
            value if value.chars().any(char::is_control) => {
                return Err(ProjectionError::context(
                    "an environment target contains control characters",
                ));
            }
            value => components.push(value),
        }
    }
    let suffix = components.join("/");
    let result = if base.is_empty() {
        format!("/{suffix}")
    } else if suffix.is_empty() {
        base.to_owned()
    } else {
        format!("{}/{suffix}", base.trim_end_matches('/'))
    };
    if result == "/" || !result.starts_with('/') {
        Err(ProjectionError::context(
            "an environment projection cannot own the filesystem root",
        ))
    } else {
        Ok(result)
    }
}

fn permissions(value: &Value) -> Result<u32, ProjectionError> {
    let value = text(value, "permissions")?.trim_start_matches('0');
    u32::from_str_radix(if value.is_empty() { "0" } else { value }, 8)
        .map_err(|_| ProjectionError::contract("a projection permission mode is invalid"))
}

fn string_array(value: &Value, field: &str) -> Result<Vec<String>, ProjectionError> {
    value
        .get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| ProjectionError::contract("a context selector list is absent"))?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| ProjectionError::contract("a context selector is invalid"))
        })
        .collect()
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str, ProjectionError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| ProjectionError::contract("a validated projection field is absent"))
}

fn map_source_warning(warning: AuthenticationWarning) -> ProjectionError {
    match warning {
        AuthenticationWarning::UnsafeSource => {
            ProjectionError::context("a selected source contains a link or reparse point")
        }
        AuthenticationWarning::Missing
        | AuthenticationWarning::Empty
        | AuthenticationWarning::Unreadable
        | AuthenticationWarning::Unstable
        | AuthenticationWarning::Oversized => {
            ProjectionError::source("a selected source is unavailable or unstable")
        }
    }
}

fn render_toml(value: &Value) -> Result<String, ProjectionError> {
    let root = value
        .as_object()
        .ok_or_else(|| ProjectionError::contract("Codex configuration is not an object"))?;
    let mut output = String::new();
    render_toml_table(&mut output, &[], root)?;
    Ok(output)
}

fn render_toml_table(
    output: &mut String,
    path: &[String],
    table: &serde_json::Map<String, Value>,
) -> Result<(), ProjectionError> {
    let mut names: Vec<_> = table.keys().collect();
    names.sort_unstable();
    for name in &names {
        let value = &table[*name];
        if !value.is_object() && !array_of_objects(value) {
            output.push_str(&toml_key(name));
            output.push_str(" = ");
            output.push_str(&toml_value(value)?);
            output.push('\n');
        }
    }
    for name in names {
        let value = &table[name];
        if let Some(child) = value.as_object() {
            if !output.is_empty() && !output.ends_with("\n\n") {
                output.push('\n');
            }
            let mut child_path = path.to_vec();
            child_path.push(name.clone());
            output.push('[');
            output.push_str(&toml_path(&child_path));
            output.push_str("]\n");
            render_toml_table(output, &child_path, child)?;
        } else if let Some(items) = value.as_array().filter(|_| array_of_objects(value)) {
            let mut child_path = path.to_vec();
            child_path.push(name.clone());
            for item in items {
                if !output.is_empty() && !output.ends_with("\n\n") {
                    output.push('\n');
                }
                output.push_str("[[");
                output.push_str(&toml_path(&child_path));
                output.push_str("]]\n");
                render_toml_table(
                    output,
                    &child_path,
                    item.as_object().expect("array kind was checked"),
                )?;
            }
        }
    }
    Ok(())
}

fn array_of_objects(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|items| !items.is_empty() && items.iter().all(Value::is_object))
}

fn toml_value(value: &Value) -> Result<String, ProjectionError> {
    match value {
        Value::String(value) => serde_json::to_string(value)
            .map_err(|_| ProjectionError::contract("a Codex string cannot be encoded")),
        Value::Bool(value) => Ok(value.to_string()),
        Value::Number(value) => Ok(value.to_string()),
        Value::Array(values) if !values.iter().any(Value::is_object) => values
            .iter()
            .map(toml_value)
            .collect::<Result<Vec<_>, _>>()
            .map(|values| format!("[{}]", values.join(", "))),
        _ => Err(ProjectionError::contract(
            "a Codex configuration value cannot be represented as TOML",
        )),
    }
}

fn toml_key(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        value.to_owned()
    } else {
        serde_json::to_string(value).expect("a Rust string always serializes")
    }
}

fn toml_path(path: &[String]) -> String {
    path.iter()
        .map(|value| toml_key(value))
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        io::{Read as _, Write as _},
        process::{Command, Stdio},
    };

    use serde_json::json;

    use super::{
        ProjectionDeclaration, managed_codex_configuration, prepare_generated_projection_files,
        prepare_git_context_checkout, prepare_managed_codex_requirements,
        prepare_spacesuit_context, render_toml, resolve_ssh_material_from_declaration,
        wildcard_matches,
    };
    use crate::projections::contract::ManagedCodexRequirementsIntent;
    use crate::{
        configuration::{ConfigurationDocument, Digest},
        host_control::test_support::TestDirectory,
        projections::{
            ProjectionDescriptor, ProjectionManifest, ProjectionSourceKind,
            ProjectionTargetMechanism,
        },
    };

    fn personal_instruction_manifest(enabled: bool) -> (ConfigurationDocument, ProjectionManifest) {
        let mut value: serde_json::Value = serde_yaml_ng::from_str(include_str!(
            "../../../../tests/fixtures/configuration/valid/minimal.yaml"
        ))
        .unwrap();
        value["codex"]["personalInstructions"] = json!(enabled);
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let manifest = crate::projections::compile_recorded_projection_manifest(
            &configuration,
            Digest::of_text("personal-instructions-test"),
            configuration.configuration_digest(),
        )
        .unwrap();
        (configuration, manifest)
    }

    #[test]
    fn personal_instructions_preserve_empty_files_and_validate_private_transport() {
        // TC-ACC-PROJECTIONS-003
        const TRANSFER: &str = "SPACESUIT_TEST_PERSONAL_TRANSFER";
        let (configuration, manifest) = personal_instruction_manifest(true);
        if std::env::var_os(TRANSFER).is_some() {
            let mut encoded = Vec::new();
            std::io::stdin().read_to_end(&mut encoded).unwrap();
            let prepared = serde_json::from_slice(&encoded).unwrap();
            crate::projections::validate_prepared_projections(
                &configuration,
                &prepared,
                &manifest.plan_fingerprint,
                None,
            )
            .unwrap();
            return;
        }
        let root = TestDirectory::new_in(&std::env::current_dir().unwrap().join("target"));
        let mut files = Vec::new();
        super::prepare_personal_codex_instructions(
            root.path(),
            "developer",
            &manifest.descriptors,
            &mut files,
        )
        .unwrap();
        assert!(files.is_empty());
        fs::write(
            root.path().join("AGENTS.md"),
            b"personal-instruction-canary\r\n",
        )
        .unwrap();
        fs::write(root.path().join("AGENTS.override.md"), b"").unwrap();
        fs::write(
            root.path().join("unselected-private-file"),
            b"unselected-canary",
        )
        .unwrap();
        super::prepare_personal_codex_instructions(
            root.path(),
            "developer",
            &manifest.descriptors,
            &mut files,
        )
        .unwrap();
        assert_eq!(files.len(), 2);
        let prepared = super::PreparedProjectionSet {
            files,
            mounts: Vec::new(),
            environment: Vec::new(),
            context_injection: Vec::new(),
            forwarded_secrets: Vec::new(),
            authentication: None,
            managed_codex_requirements: None,
        };
        let debug = format!("{prepared:?}");
        assert!(!debug.contains("personal-instruction-canary"));
        assert!(!debug.contains(root.path().to_str().unwrap()));
        let encoded = serde_json::to_vec(&prepared).unwrap();
        let mut controller = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "projections::prepare::tests::personal_instructions_preserve_empty_files_and_validate_private_transport", "--nocapture"])
            .env(TRANSFER, "1").env("CODEX_HOME", root.path().join("unavailable-controller-home"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        controller
            .stdin
            .take()
            .unwrap()
            .write_all(&encoded)
            .unwrap();
        let result = controller.wait_with_output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let mut decoded: super::PreparedProjectionSet = serde_json::from_slice(&encoded).unwrap();
        decoded.files[0]
            .content
            .expose(|bytes| assert_eq!(bytes, b"personal-instruction-canary\r\n"));
        assert!(decoded.files[1].content.is_empty());
        let validate = |prepared: &super::PreparedProjectionSet| {
            crate::projections::validate_prepared_projections(
                &configuration,
                prepared,
                &manifest.plan_fingerprint,
                None,
            )
        };
        validate(&decoded).unwrap();
        decoded.files[0].permissions = 0o644;
        assert!(validate(&decoded).is_err());
        decoded.files[0].permissions = 0o600;
        decoded.files[0].target_path.push_str("/child");
        assert!(validate(&decoded).is_err());
        assert!(
            crate::projections::validate_prepared_projections(
                &personal_instruction_manifest(false).0,
                &prepared,
                &manifest.plan_fingerprint,
                None,
            )
            .is_err()
        );

        fs::remove_file(root.path().join("AGENTS.override.md")).unwrap();
        fs::create_dir(root.path().join("AGENTS.override.md")).unwrap();
        let error = super::prepare_personal_codex_instructions(
            root.path(),
            "developer",
            &manifest.descriptors,
            &mut Vec::new(),
        )
        .unwrap_err();
        assert!(!format!("{error:?}").contains(root.path().to_str().unwrap()));
    }

    #[test]
    fn personal_instruction_capture_uses_requesting_host_home() {
        // TC-ACC-PROJECTIONS-003. Separate processes avoid changing the test
        // runner's environment or ever reading the owner's real Codex home.
        const CASE: &str = "SPACESUIT_TEST_PERSONAL_CASE";
        const ROOT: &str = "SPACESUIT_TEST_PERSONAL_ROOT";
        if let Ok(case) = std::env::var(CASE) {
            let root = std::path::PathBuf::from(std::env::var_os(ROOT).unwrap());
            if case == "default" {
                // Windows resolves the native home through the OS account API,
                // independently of HOME/USERPROFILE. Check resolution only.
                assert_eq!(
                    super::super::compile::official_codex_home().unwrap(),
                    dirs::home_dir().unwrap().join(".codex")
                );
                return;
            }
            let (_, manifest) = personal_instruction_manifest(case != "disabled");
            let prepared = super::prepare_projection_set(manifest, &root);
            if case == "invalid" {
                assert!(prepared.is_err());
            } else {
                let prepared = prepared.unwrap();
                if case == "disabled" {
                    assert!(prepared.files.is_empty());
                } else {
                    assert_eq!(prepared.files.len(), 1);
                    prepared.files[0]
                        .content
                        .expose(|bytes| assert_eq!(bytes, case.as_bytes()));
                }
            }
            return;
        }
        let root = TestDirectory::new_in(&std::env::current_dir().unwrap().join("target"));
        for (directory, content) in [(".codex", "default"), ("selected", "custom")] {
            fs::create_dir(root.path().join(directory)).unwrap();
            fs::write(root.path().join(directory).join("AGENTS.md"), content).unwrap();
        }
        for case in ["default", "custom", "disabled", "invalid"] {
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command.args(["--exact", "projections::prepare::tests::personal_instruction_capture_uses_requesting_host_home", "--nocapture"])
                .env(CASE, case).env(ROOT, root.path())
                .env("HOME", root.path()).env("USERPROFILE", root.path()).env_remove("CODEX_HOME");
            if case != "default" {
                command.env(
                    "CODEX_HOME",
                    root.path().join(if case == "custom" {
                        "selected"
                    } else {
                        "missing"
                    }),
                );
            }
            let output = command.output().unwrap();
            assert!(
                output.status.success(),
                "{case}: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    #[test]
    fn context_wildcards_match_root_and_nested_paths() {
        assert!(wildcard_matches("**/*", "SKILL.md"));
        assert!(wildcard_matches("review/**", "review/references/a.md"));
        assert!(!wildcard_matches("review/**", "other/a.md"));
        assert!(wildcard_matches("*.md", "AGENTS.md"));
        assert!(!wildcard_matches("*.md", "nested/AGENTS.md"));
    }

    #[test]
    fn explicit_sync_prepares_generated_files_without_reading_copied_sources() {
        let generated_claim = Digest::of_text("generated-claim");
        let copied_claim = Digest::of_text("copied-claim");
        let manifest = ProjectionManifest {
            plan_fingerprint: Digest::of_text("plan"),
            runtime_user: "developer".to_owned(),
            descriptors: vec![
                ProjectionDescriptor {
                    id: "generated-marker".to_owned(),
                    source: ProjectionSourceKind::Generated,
                    mechanism: ProjectionTargetMechanism::Generate,
                    target_claim_id_digests: vec![generated_claim],
                },
                ProjectionDescriptor {
                    id: "copied-marker".to_owned(),
                    source: ProjectionSourceKind::HostPath,
                    mechanism: ProjectionTargetMechanism::Copy,
                    target_claim_id_digests: vec![copied_claim],
                },
            ],
            declarations: vec![
                ProjectionDeclaration::Copied(json!({
                    "id": "copied-marker",
                    "source": {"base": "absolute", "path": "/unavailable-source"},
                    "target": {"base": "workspace", "path": "copied"},
                    "permissions": "0644"
                })),
                ProjectionDeclaration::Generated(json!({
                    "id": "generated-marker",
                    "content": "generated-complete\n",
                    "target": {"base": "workspace", "path": "generated"},
                    "permissions": "0644",
                    "substitutions": []
                })),
            ],
            authentication: None,
            managed_codex_requirements: None,
        };

        let mut files = prepare_generated_projection_files(manifest).unwrap();
        assert_eq!(files.len(), 1);
        let file = files.pop().unwrap();
        assert_eq!(file.target_path(), "/workspace/generated");
        file.try_clone_content()
            .unwrap()
            .expose(|content| assert_eq!(content, b"generated-complete\n"));
    }

    #[test]
    fn selected_ssh_material_reads_only_one_key_and_known_hosts() {
        let root = TestDirectory::new();
        let source = root.path().join("ssh");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("id_test"), b"private-key-canary").unwrap();
        fs::write(source.join("id_test.pub"), b"public-key").unwrap();
        fs::write(source.join("known_hosts"), b"known-host-canary").unwrap();
        fs::write(source.join("config"), b"ambient-config-must-not-be-used").unwrap();
        let mut declaration = json!({
            "id": "context-ssh",
            "kind": "ssh",
            "source": {"base": "absolute", "path": source.to_string_lossy()},
            "target": {"base": "environment-home", "path": ".ssh"},
            "includes": ["id_test", "id_test.pub", "known_hosts", "config"],
            "excludes": [],
            "precedence": 10,
            "permissions": "0400",
            "refresh": "create"
        });

        let (private_key, known_hosts) =
            resolve_ssh_material_from_declaration(&declaration, root.path()).unwrap();
        private_key.expose(|value| assert_eq!(value, b"private-key-canary"));
        known_hosts.expose(|value| assert_eq!(value, b"known-host-canary"));

        fs::write(source.join("id_second"), b"second-private-key").unwrap();
        declaration["includes"] = json!(["id_test", "id_second", "known_hosts"]);
        assert!(resolve_ssh_material_from_declaration(&declaration, root.path()).is_err());
    }

    #[test]
    fn git_context_selects_exact_files_and_applies_only_declared_overrides() {
        let root = TestDirectory::new();
        let checkout = root.path().join("checkout");
        let overlay = root.path().join("overlay");
        fs::create_dir_all(checkout.join(".git")).unwrap();
        fs::create_dir_all(checkout.join("review")).unwrap();
        fs::create_dir_all(&overlay).unwrap();
        fs::write(checkout.join(".git/config"), b"must-not-project").unwrap();
        fs::write(checkout.join("review/SKILL.md"), b"upstream").unwrap();
        fs::write(checkout.join("review/reference.md"), b"reference").unwrap();
        fs::write(checkout.join("excluded.md"), b"excluded").unwrap();
        fs::write(overlay.join("SKILL.md"), b"owner override").unwrap();
        fs::write(overlay.join("extra.md"), b"owner addition").unwrap();
        let commit = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let declaration = json!({
            "id": "team-skills",
            "kind": "git-skills",
            "remoteUrl": "https://example.test/team/skills.git",
            "exactRef": {"kind": "commit", "value": commit},
            "target": {"base": "environment-home", "path": ".codex/skills/team"},
            "includes": ["review/**"],
            "excludes": ["**/excluded.md"],
            "precedence": 10,
            "localOverlays": [{
                "id": "owner-overrides",
                "source": {"base": "absolute", "path": overlay.to_string_lossy()},
                "includes": ["**/*"],
                "excludes": [],
                "explicitOverrides": ["review/SKILL.md"],
                "precedence": 20,
                "overrideMode": "explicit-paths-only",
                "sourceAuthority": "host-owner-configuration-only"
            }],
            "authoritySource": "host-owner-configuration-only",
            "cacheMode": "immutable-by-commit-and-content-digest",
            "driftPolicy": "fail-closed",
            "refresh": "explicit"
        });

        // The overlay source is rooted at `overlay`, so use matching relative
        // names for its declared replacement and addition.
        fs::create_dir_all(overlay.join("review")).unwrap();
        fs::rename(overlay.join("SKILL.md"), overlay.join("review/SKILL.md")).unwrap();
        fs::rename(overlay.join("extra.md"), overlay.join("review/extra.md")).unwrap();
        let context =
            prepare_git_context_checkout(&declaration, &checkout, root.path(), commit).unwrap();

        let paths = context
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            paths,
            vec!["review/SKILL.md", "review/extra.md", "review/reference.md"]
        );
        let skill = context
            .files
            .iter()
            .find(|file| file.relative_path == "review/SKILL.md")
            .unwrap();
        skill
            .content
            .expose(|content| assert_eq!(content, b"owner override"));
        let debug = format!("{context:?}");
        assert!(!debug.contains("example.test"));
        assert!(!debug.contains(commit));
        assert!(!debug.contains("owner override"));
    }

    #[test]
    fn git_context_rejects_an_undeclared_overlay_collision() {
        let root = TestDirectory::new();
        let checkout = root.path().join("checkout");
        let overlay = root.path().join("overlay");
        fs::create_dir_all(&checkout).unwrap();
        fs::create_dir_all(&overlay).unwrap();
        fs::write(checkout.join("same.md"), b"upstream").unwrap();
        fs::write(overlay.join("same.md"), b"replacement").unwrap();
        let commit = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let declaration = json!({
            "id": "team-files",
            "kind": "git-files",
            "remoteUrl": "https://example.test/team/files.git",
            "exactRef": {"kind": "commit", "value": commit},
            "target": {"base": "workspace", "path": ".team"},
            "includes": ["**/*"],
            "excludes": [],
            "precedence": 10,
            "localOverlays": [{
                "id": "owner-overrides",
                "source": {"base": "absolute", "path": overlay.to_string_lossy()},
                "includes": ["**/*"],
                "excludes": [],
                "explicitOverrides": ["different.md"],
                "precedence": 20,
                "overrideMode": "explicit-paths-only",
                "sourceAuthority": "host-owner-configuration-only"
            }],
            "authoritySource": "host-owner-configuration-only",
            "cacheMode": "immutable-by-commit-and-content-digest",
            "driftPolicy": "fail-closed",
            "refresh": "explicit"
        });

        let error =
            prepare_git_context_checkout(&declaration, &checkout, root.path(), commit).unwrap_err();
        assert_eq!(error.code.as_str(), "PRJ_CONTEXT_UNSAFE");
    }

    #[test]
    fn codex_configuration_renders_nested_toml() {
        let configuration = managed_codex_configuration(&json!({
            "approval_policy": "never",
            "sandbox_mode": "danger-full-access",
            "features": {"multi_agent": true},
            "mcp_servers": [{"name": "example", "command": "server"}]
        }))
        .unwrap();
        let rendered = render_toml(&configuration).unwrap();
        assert!(rendered.contains("approval_policy = \"never\""));
        assert!(rendered.contains("[features]"));
        assert!(rendered.contains("multi_agent = true"));
        assert!(rendered.contains("[[mcp_servers]]"));
        assert!(rendered.contains("[projects.\"/workspace\"]"));
        assert!(rendered.contains("trust_level = \"trusted\""));
    }

    #[test]
    fn commit_attribution_renders_one_managed_synchronous_bash_hook() {
        let prepared = prepare_managed_codex_requirements(ManagedCodexRequirementsIntent::new(
            "Renée Example <commits@example.com>",
        ))
        .unwrap();
        let (digest, content) = prepared.into_parts();
        content.expose(|bytes| {
            let rendered = std::str::from_utf8(bytes).unwrap();
            assert!(rendered.contains(
                "Co-authored-by: Renée Example <commits@example.com>"
            ));
            assert!(rendered.contains("[features]\nhooks = true"));
            assert_eq!(rendered.matches("[[hooks.PreToolUse]]").count(), 1);
            assert_eq!(rendered.matches("[[hooks.PreToolUse.hooks]]").count(), 1);
            assert!(rendered.contains("matcher = \"^Bash$\""));
            assert!(rendered.contains("async = false"));
            assert!(rendered.contains(
                "command = \"/usr/local/bin/spacesuit-codex-commit-attribution-hook --expected-hex 52656ec3a965204578616d706c65203c636f6d6d697473406578616d706c652e636f6d3e\""
            ));
            assert_eq!(digest, Digest::of_bytes(bytes));
        });
    }

    #[test]
    fn spacesuit_context_prepares_ordered_target_free_payloads() {
        let root = TestDirectory::new();
        let context = root.path().join(".devcontainer");
        fs::create_dir_all(&context).unwrap();
        fs::write(context.join("SPACESUIT_PROJECT.md"), b"# Project\n").unwrap();
        fs::write(context.join("SECURITY NOTES.md"), b"# Security\n").unwrap();
        let mut output = Vec::new();

        for (index, name) in ["SPACESUIT_PROJECT.md", "SECURITY NOTES.md"]
            .into_iter()
            .enumerate()
        {
            prepare_spacesuit_context(
                &json!({
                    "id": format!("spacesuit-context-{index}"),
                    "source": {
                        "base": "project",
                        "path": format!(".devcontainer/{name}")
                    }
                }),
                root.path(),
                &mut output,
            )
            .unwrap();
        }

        assert_eq!(output.len(), 2);
        assert_eq!(output[0].preferred_name(), "SPACESUIT_PROJECT.md");
        assert_eq!(output[1].preferred_name(), "SECURITY_NOTES.md");
        assert_ne!(output[0].source_identity(), output[1].source_identity());
        output[0]
            .content
            .expose(|bytes| assert_eq!(bytes, b"# Project\n"));
        output[1]
            .content
            .expose(|bytes| assert_eq!(bytes, b"# Security\n"));
    }
}
