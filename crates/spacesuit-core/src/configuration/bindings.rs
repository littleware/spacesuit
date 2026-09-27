use std::{collections::BTreeMap, fmt};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ConfigurationDocument, ConfigurationError, Digest};
use crate::configuration::error::ErrorCode;

/// One immutable result from resolving a configured Git context without mutation.
///
/// The URL and exact ref remain private and are used only to prove that the
/// result belongs to the authored declaration. Public plans receive a digest.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GitContextResolution {
    projection_id: String,
    remote_url: String,
    exact_ref_kind: String,
    exact_ref_value: String,
    resolved_commit: String,
    selected_content_digest: Digest,
    overlay_order: Vec<String>,
}

impl GitContextResolution {
    pub fn new(
        projection_id: impl Into<String>,
        remote_url: impl Into<String>,
        exact_ref_kind: impl Into<String>,
        exact_ref_value: impl Into<String>,
        resolved_commit: impl Into<String>,
        selected_content_digest: Digest,
        overlay_order: Vec<String>,
    ) -> Result<Self, ConfigurationError> {
        let result = Self {
            projection_id: projection_id.into(),
            remote_url: remote_url.into(),
            exact_ref_kind: exact_ref_kind.into(),
            exact_ref_value: exact_ref_value.into(),
            resolved_commit: resolved_commit.into(),
            selected_content_digest,
            overlay_order,
        };
        result.validate()?;
        Ok(result)
    }

    pub(crate) fn projection_id(&self) -> &str {
        &self.projection_id
    }

    pub(crate) fn validate_for_declaration(
        &self,
        declaration: &Value,
    ) -> Result<(), ConfigurationError> {
        validate_git_binding(declaration, self)
    }

    fn validate(&self) -> Result<(), ConfigurationError> {
        let valid_commit = matches!(self.resolved_commit.len(), 40 | 64)
            && self
                .resolved_commit
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        if self.projection_id.is_empty()
            || self.remote_url.is_empty()
            || self.exact_ref_value.is_empty()
            || !matches!(self.exact_ref_kind.as_str(), "branch" | "tag" | "commit")
            || !valid_commit
        {
            return Err(ConfigurationError::schema(
                "/gitContextResolution",
                "Git context resolution is not a complete exact binding",
            ));
        }
        Ok(())
    }
}

impl fmt::Debug for GitContextResolution {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GitContextResolution")
            .field(
                "projection_id_digest",
                &Digest::of_text(&self.projection_id),
            )
            .field("selected_content_digest", &self.selected_content_digest)
            .finish_non_exhaustive()
    }
}

/// Owner-local argv bound to one opaque command source in the configuration.
#[derive(Clone)]
pub struct OwnerCommandBinding {
    projection_id: String,
    owner_command_id: String,
    argv: Vec<String>,
}

impl OwnerCommandBinding {
    pub fn new(
        projection_id: impl Into<String>,
        owner_command_id: impl Into<String>,
        argv: Vec<String>,
    ) -> Result<Self, ConfigurationError> {
        let result = Self {
            projection_id: projection_id.into(),
            owner_command_id: owner_command_id.into(),
            argv,
        };
        let valid_argv = (1..=64).contains(&result.argv.len())
            && result.argv.iter().all(|argument| {
                !argument.is_empty()
                    && argument.chars().count() <= 8192
                    && !argument.chars().any(|character| character.is_control())
            });
        if result.projection_id.is_empty() || result.owner_command_id.is_empty() || !valid_argv {
            return Err(ConfigurationError::new(
                ErrorCode::SecretCommandUnauthorized,
                "/commandBinding",
                "owner command binding is missing or invalid",
                false,
            ));
        }
        Ok(result)
    }
}

impl fmt::Debug for OwnerCommandBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OwnerCommandBinding")
            .field(
                "projection_id_digest",
                &Digest::of_text(&self.projection_id),
            )
            .field(
                "owner_command_id_digest",
                &Digest::of_text(&self.owner_command_id),
            )
            .field("argument_count", &self.argv.len())
            .finish()
    }
}

/// One owner acceptance for the exact plan and command digest.
#[derive(Clone)]
pub struct OwnerCommandConsent {
    consent_id: String,
    accepted_plan_id: String,
    command_digest: Digest,
    accepted_at: String,
    replayed: bool,
}

impl OwnerCommandConsent {
    #[must_use]
    pub fn accepted(
        consent_id: impl Into<String>,
        accepted_plan_id: impl Into<String>,
        command_digest: Digest,
        accepted_at: impl Into<String>,
    ) -> Self {
        Self {
            consent_id: consent_id.into(),
            accepted_plan_id: accepted_plan_id.into(),
            command_digest,
            accepted_at: accepted_at.into(),
            replayed: false,
        }
    }

    #[must_use]
    pub fn replayed(mut self) -> Self {
        self.replayed = true;
        self
    }
}

impl fmt::Debug for OwnerCommandConsent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OwnerCommandConsent")
            .field("consent_id_digest", &Digest::of_text(&self.consent_id))
            .field("accepted_plan_id", &self.accepted_plan_id)
            .field("command_digest", &self.command_digest)
            .field("replayed", &self.replayed)
            .finish()
    }
}

/// Exact local-only information that an owner reviews before accepting a plan.
pub struct CommandConsentPreview {
    projection_id: String,
    owner_command_id: String,
    argv: Vec<String>,
    command_digest: Digest,
    execution_parameters: Value,
}

impl CommandConsentPreview {
    #[must_use]
    pub fn projection_id(&self) -> &str {
        &self.projection_id
    }

    #[must_use]
    pub fn owner_command_id(&self) -> &str {
        &self.owner_command_id
    }

    #[must_use]
    pub fn argv(&self) -> &[String] {
        &self.argv
    }

    #[must_use]
    pub fn command_digest(&self) -> &Digest {
        &self.command_digest
    }

    #[must_use]
    pub fn execution_parameters(&self) -> &Value {
        &self.execution_parameters
    }
}

impl fmt::Debug for CommandConsentPreview {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CommandConsentPreview")
            .field(
                "projection_id_digest",
                &Digest::of_text(&self.projection_id),
            )
            .field("command_digest", &self.command_digest)
            .field("argument_count", &self.argv.len())
            .finish_non_exhaustive()
    }
}

/// Candidate plan identity plus the exact commands requiring local acceptance.
pub struct PlanAcceptancePreview {
    pub(crate) plan_id: String,
    pub(crate) commands: Vec<CommandConsentPreview>,
}

impl PlanAcceptancePreview {
    #[must_use]
    pub fn plan_id(&self) -> &str {
        &self.plan_id
    }

    #[must_use]
    pub fn commands(&self) -> &[CommandConsentPreview] {
        &self.commands
    }
}

impl fmt::Debug for PlanAcceptancePreview {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PlanAcceptancePreview")
            .field("plan_id", &self.plan_id)
            .field("command_count", &self.commands.len())
            .finish()
    }
}

pub(crate) struct PreparedProjectionBindings {
    pub(crate) binding_digest: Digest,
    commands: Vec<CommandConsentPreview>,
}

impl PreparedProjectionBindings {
    pub(crate) fn preview(&self, plan_id: String) -> PlanAcceptancePreview {
        PlanAcceptancePreview {
            plan_id,
            commands: self.commands.clone(),
        }
    }

    pub(crate) fn consent_digest(
        &self,
        plan_id: &str,
        observed_now: &str,
        consents: &[OwnerCommandConsent],
    ) -> Result<Option<Digest>, ConfigurationError> {
        if self.commands.is_empty() {
            if consents.is_empty() {
                return Ok(None);
            }
            return Err(command_error(
                "consent was supplied for no active command source",
            ));
        }

        let now: Timestamp = observed_now
            .parse()
            .map_err(|_| command_error("the plan clock is not a valid RFC 3339 instant"))?;
        let mut consent_ids = BTreeMap::new();
        for consent in consents {
            if consent_ids
                .insert(consent.consent_id.as_str(), ())
                .is_some()
            {
                return Err(command_error("command consent identifier is duplicated"));
            }
        }
        let mut used = vec![false; consents.len()];
        let mut accepted = Vec::with_capacity(self.commands.len());
        for command in &self.commands {
            let (consent_index, consent) = consents
                .iter()
                .enumerate()
                .find(|(index, consent)| {
                    !used[*index] && consent.command_digest == command.command_digest
                })
                .ok_or_else(|| command_error("matching one-use owner command consent is absent"))?;
            used[consent_index] = true;
            let accepted_at: Timestamp = consent
                .accepted_at
                .parse()
                .map_err(|_| command_error("command consent timestamp is invalid"))?;
            if consent.consent_id.is_empty()
                || consent.accepted_plan_id != plan_id
                || consent.replayed
                || accepted_at > now
            {
                return Err(command_error(
                    "owner command consent is stale, mismatched, or replayed",
                ));
            }
            accepted.push(json!({
                "projectionIdDigest": Digest::of_text(&command.projection_id),
                "consentIdDigest": Digest::of_text(&consent.consent_id),
                "acceptedPlanId": plan_id,
                "commandDigest": consent.command_digest,
                "acceptedAt": consent.accepted_at,
                "oneUse": true,
            }));
        }
        if used.iter().any(|used| !used) {
            return Err(command_error("unmatched command consent was supplied"));
        }
        Ok(Some(Digest::of_json(
            &json!({"acceptedCommands": accepted}),
        )?))
    }
}

impl Clone for CommandConsentPreview {
    fn clone(&self) -> Self {
        Self {
            projection_id: self.projection_id.clone(),
            owner_command_id: self.owner_command_id.clone(),
            argv: self.argv.clone(),
            command_digest: self.command_digest.clone(),
            execution_parameters: self.execution_parameters.clone(),
        }
    }
}

pub(crate) fn prepare_projection_bindings(
    configuration: &ConfigurationDocument,
    git_active: bool,
    commands_active: bool,
    git_resolutions: &[GitContextResolution],
    command_bindings: &[OwnerCommandBinding],
) -> Result<PreparedProjectionBindings, ConfigurationError> {
    let mut git_inputs = unique_by_id(
        git_resolutions,
        |input| &input.projection_id,
        "/gitContextResolutions",
    )?;
    let mut command_inputs = unique_by_id(
        command_bindings,
        |input| &input.projection_id,
        "/ownerCommandBindings",
    )?;
    let mut private_git = Vec::new();
    let mut commands = Vec::new();

    if git_active {
        for declaration in configuration
            .resolved_value()
            .pointer("/capabilities/hostInputs/contexts/items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|item| {
                item.get("kind")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind.starts_with("git-"))
            })
        {
            let id = required_text(declaration, "id", "/capabilities/hostInputs/contexts")?;
            let input = git_inputs.remove(id).ok_or_else(|| {
                ConfigurationError::new(
                    ErrorCode::DiscoveryUnavailable,
                    "/gitContextResolutions",
                    "an active Git context has no exact read-only resolution",
                    true,
                )
            })?;
            validate_git_binding(declaration, input)?;
            private_git.push(git_private_record(declaration, input)?);
        }
    }
    if !git_inputs.is_empty() {
        return Err(ConfigurationError::capability(
            "/gitContextResolutions",
            "a Git resolution does not belong to an active configured context",
        ));
    }

    if commands_active {
        for projection in configuration
            .resolved_value()
            .pointer("/capabilities/credentials/secrets/items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|item| item.pointer("/source/kind").and_then(Value::as_str) == Some("command"))
        {
            let id = required_text(projection, "id", "/capabilities/credentials/secrets")?;
            let binding = command_inputs.remove(id).ok_or_else(|| {
                command_error("an active command secret has no owner-local command binding")
            })?;
            commands.push(prepare_command(projection, binding)?);
        }
    }
    if !command_inputs.is_empty() {
        return Err(command_error(
            "an owner command binding does not belong to an active command source",
        ));
    }

    private_git.sort_by(|left, right| {
        left["projectionIdDigest"]
            .as_str()
            .cmp(&right["projectionIdDigest"].as_str())
    });
    commands.sort_by(|left, right| left.projection_id.cmp(&right.projection_id));
    let command_records: Vec<_> = commands
        .iter()
        .map(|command| {
            json!({
                "projectionIdDigest": Digest::of_text(&command.projection_id),
                "ownerCommandIdDigest": Digest::of_text(&command.owner_command_id),
                "commandDigest": command.command_digest,
            })
        })
        .collect();
    let binding_digest = Digest::of_json(&json!({
        "gitContexts": private_git,
        "ownerCommands": command_records,
    }))?;
    Ok(PreparedProjectionBindings {
        binding_digest,
        commands,
    })
}

fn validate_git_binding(
    declaration: &Value,
    input: &GitContextResolution,
) -> Result<(), ConfigurationError> {
    input.validate()?;
    let exact_ref = &declaration["exactRef"];
    let expected_overlays = overlay_order(declaration)?;
    if declaration["id"].as_str() != Some(&input.projection_id)
        || declaration["remoteUrl"].as_str() != Some(&input.remote_url)
        || exact_ref["kind"].as_str() != Some(&input.exact_ref_kind)
        || exact_ref["value"].as_str() != Some(&input.exact_ref_value)
        || expected_overlays != input.overlay_order
    {
        return Err(ConfigurationError::capability(
            "/gitContextResolutions",
            "Git resolution does not match its exact declaration and overlay order",
        ));
    }
    Ok(())
}

fn git_private_record(
    declaration: &Value,
    input: &GitContextResolution,
) -> Result<Value, ConfigurationError> {
    let cache_key = Digest::of_json(&json!({
        "remoteUrl": declaration["remoteUrl"],
        "contextKind": declaration["kind"],
        "resolvedCommit": input.resolved_commit,
        "includes": declaration["includes"],
        "excludes": declaration["excludes"],
        "selectedContentDigest": input.selected_content_digest,
    }))?;
    Ok(json!({
        "projectionIdDigest": Digest::of_text(&input.projection_id),
        "declarationDigest": Digest::of_json(declaration)?,
        "resolvedCommitDigest": Digest::of_text(&input.resolved_commit),
        "selectedContentDigest": input.selected_content_digest,
        "cacheKey": cache_key,
        "overlayOrderDigest": Digest::of_json(&json!(input.overlay_order))?,
    }))
}

fn prepare_command(
    projection: &Value,
    binding: &OwnerCommandBinding,
) -> Result<CommandConsentPreview, ConfigurationError> {
    let source = &projection["source"];
    let owner_command_id = required_text(source, "ownerCommandId", "/secret/source")?;
    if owner_command_id != binding.owner_command_id {
        return Err(command_error(
            "owner command binding does not match the configured opaque source",
        ));
    }
    let execution_parameters = json!({
        "shell": false,
        "executionBoundary": source["executionBoundary"],
        "commandAuthority": source["commandAuthority"],
        "timeoutMilliseconds": source["timeoutMilliseconds"],
        "stdoutMaxBytes": source["stdoutMaxBytes"],
        "stdoutPolicy": source["stdoutPolicy"],
        "stdoutTransform": source["stdoutTransform"],
        "stderrPolicy": source["stderrPolicy"],
        "exitPolicy": source["exitPolicy"],
        "lifecycle": source["invocationLifecycle"],
        "refresh": projection["refresh"],
    });
    let command_digest = Digest::of_json(&json!({
        "ownerCommandId": owner_command_id,
        "argv": binding.argv,
        "executionParameters": execution_parameters,
    }))?;
    Ok(CommandConsentPreview {
        projection_id: binding.projection_id.clone(),
        owner_command_id: binding.owner_command_id.clone(),
        argv: binding.argv.clone(),
        command_digest,
        execution_parameters,
    })
}

fn overlay_order(declaration: &Value) -> Result<Vec<String>, ConfigurationError> {
    let mut overlays = declaration["localOverlays"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|overlay| {
            Ok((
                overlay["precedence"].as_i64().ok_or_else(|| {
                    ConfigurationError::schema(
                        "/capabilities/hostInputs/contexts/localOverlays/precedence",
                        "overlay precedence is invalid",
                    )
                })?,
                required_text(
                    overlay,
                    "id",
                    "/capabilities/hostInputs/contexts/localOverlays",
                )?
                .to_owned(),
            ))
        })
        .collect::<Result<Vec<_>, ConfigurationError>>()?;
    overlays.sort();
    Ok(overlays.into_iter().map(|(_, id)| id).collect())
}

fn unique_by_id<'a, T>(
    values: &'a [T],
    id: impl Fn(&T) -> &String,
    path: &str,
) -> Result<BTreeMap<&'a str, &'a T>, ConfigurationError> {
    let mut result = BTreeMap::new();
    for value in values {
        let key = id(value);
        if key.is_empty() || result.insert(key.as_str(), value).is_some() {
            return Err(ConfigurationError::schema(
                path,
                "binding identifiers must be nonempty and unique",
            ));
        }
    }
    Ok(result)
}

fn required_text<'a>(
    value: &'a Value,
    field: &str,
    path: &str,
) -> Result<&'a str, ConfigurationError> {
    value[field]
        .as_str()
        .ok_or_else(|| ConfigurationError::schema(path, "validated field is missing"))
}

fn command_error(message: &str) -> ConfigurationError {
    ConfigurationError::new(
        ErrorCode::SecretCommandUnauthorized,
        "/ownerCommandConsent",
        message,
        false,
    )
}
