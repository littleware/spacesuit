use std::{collections::BTreeSet, env, fs, path::PathBuf};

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

struct DerivedConfiguration {
    descriptors: Vec<ProjectionDescriptor>,
    target_claims: Vec<TargetClaim>,
    declarations: Vec<ProjectionDeclaration>,
    authentication: Option<AuthenticationDeclaration>,
}

struct AuthenticationDeclaration {
    delivery: AuthenticationDelivery,
    projection_id: String,
    target_claim_id: String,
    target_path: String,
    source: AuthenticationSource,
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

/// Private publication validation needs declarations and claims, without
/// resolving authentication against the Controller's home or reading sources.
pub(crate) fn runtime_projection_contract(
    configuration: &ConfigurationDocument,
) -> Result<(Vec<ProjectionDescriptor>, Vec<TargetClaim>), ProjectionError> {
    let derived = derive(configuration)?;
    Ok((derived.descriptors, derived.target_claims))
}

/// A Git-context fetch is finished before publication. Its HTTPS credential
/// has no runtime consumer unless the workspace explicitly selects it too.
pub(crate) fn runtime_host_fetch_only_credentials(
    configuration: &ConfigurationDocument,
) -> BTreeSet<String> {
    let value = configuration.resolved_value();
    let workspace_credential = value
        .pointer("/workspace/repository/credential/id")
        .and_then(Value::as_str);
    let Some(secrets) = value
        .pointer("/capabilities/credentials/secrets")
        .filter(|subtree| enabled(Some(subtree)))
    else {
        return BTreeSet::new();
    };
    let Some(secrets) = secrets.get("items").and_then(Value::as_array) else {
        return BTreeSet::new();
    };
    super::configured_git_context_declarations(configuration)
        .iter()
        .filter_map(|context| {
            let authentication = context.get("hostFetchAuthentication")?;
            if authentication.get("scope").and_then(Value::as_str) != Some("host-fetch-only") {
                return None;
            }
            let id = authentication.pointer("/credential/id")?.as_str()?;
            (Some(id) != workspace_credential
                && secrets.iter().any(|secret| {
                    secret.get("id").and_then(Value::as_str) == Some(id)
                        && secret.pointer("/target/channel").and_then(Value::as_str)
                            == Some("runtime-forward")
                }))
            .then(|| id.to_owned())
        })
        .collect()
}

/// Omission is determined by the same validated declarations as native
/// capture. Only an explicitly non-required source can be absent.
pub(crate) fn runtime_projection_omissions(
    configuration: &ConfigurationDocument,
) -> Result<(BTreeSet<String>, BTreeSet<String>), ProjectionError> {
    let mut optional = BTreeSet::new();
    let mut trees = BTreeSet::new();
    for declaration in derive(configuration)?.declarations {
        match &declaration {
            ProjectionDeclaration::Copied(value) => {
                trees.insert(text(value, "id")?.to_owned());
            }
            ProjectionDeclaration::Context(value) if text(value, "kind")? != "environment" => {
                trees.insert(text(value, "id")?.to_owned());
            }
            _ => {}
        }
        let value = match declaration {
            ProjectionDeclaration::Copied(value)
            | ProjectionDeclaration::Mount { value, .. }
            | ProjectionDeclaration::Environment(value) => value,
            _ => continue,
        };
        if value.get("required").and_then(Value::as_bool) == Some(false) {
            optional.insert(text(&value, "id")?.to_owned());
        }
    }
    Ok((optional, trees))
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

fn derive(configuration: &ConfigurationDocument) -> Result<DerivedConfiguration, ProjectionError> {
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
    collect_declarations(value, &mut derived)?;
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
    value: &Value,
    derived: &mut DerivedConfiguration,
) -> Result<(), ProjectionError> {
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
                        ProjectionDeclaration::Context(item.clone())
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
    // Old retained normalized configurations omit mode and retain copy delivery.
    // Public project expansion explicitly selects the new-environment default.
    let delivery = if item.get("mode").and_then(Value::as_str) == Some("live") {
        AuthenticationDelivery::Live
    } else {
        AuthenticationDelivery::Copy
    };
    let target_claim_id = claim_id(ProjectionTargetMechanism::CodexAuthentication, id, None);
    push_claim(
        derived,
        target_claim_id.clone(),
        TargetKind::Path,
        target_path.clone(),
        if delivery == AuthenticationDelivery::Live {
            TargetAccess::ReadWrite
        } else {
            TargetAccess::Create
        },
    );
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
    let source_path = match declaration.source {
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
    };
    Ok(AuthenticationIntent {
        delivery: declaration.delivery,
        projection_id: Id::new(declaration.projection_id).map_err(|_| {
            ProjectionError::contract("the authentication projection identifier is invalid")
        })?,
        plan_fingerprint,
        target_claim_id_digest: Digest::of_text(&declaration.target_claim_id),
        source_path,
        target_path: declaration.target_path,
    })
}

/// Mirrors pinned Codex v0.150.0: a nonempty Unicode CODEX_HOME must exist,
/// be a directory, and canonicalize; otherwise the native home plus `.codex`
/// is used without enumerating that directory.
fn official_codex_home() -> Result<PathBuf, ProjectionError> {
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

    use super::{compile_projection_manifest, projection_target_claims};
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
