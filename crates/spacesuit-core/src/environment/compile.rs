use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::configuration::{ConfigurationDocument, Digest, ResolvedPlan};

use super::{
    BuildCacheImportReference, BuildCachePlan, BuildChannelBinding, CachePlan, CacheRetention,
    CacheScope, ContextRelativePath, ElevationMode, EnvironmentBinding, EnvironmentError,
    EnvironmentPlan, Hook, HookCancellationPolicy, HookEdge, HookFailureDisposition, HookGraph,
    HookLoggingPolicy, HookPhase, HookRetryPolicy, ImageBuildPlan, Platform,
    PrivateBuildCacheReference, PrivateScope, ResourceLimits, Service, ServiceGraph, ServiceHealth,
    ServiceRetention, ServiceRetryPolicy, SharedBuildCacheImportReference, SharedScope, ToolKind,
    ToolRequirement, VerifiedImageSet, build_source_digest, image_source_digest,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BuildContext {
    root: PathBuf,
    source_content_identity: Digest,
    configuration_digest: Digest,
    context_ref: Digest,
}

impl BuildContext {
    pub fn bind(
        configuration: &ConfigurationDocument,
        root: impl Into<PathBuf>,
        source_content_identity: Digest,
    ) -> Result<Self, EnvironmentError> {
        if configuration
            .resolved_value()
            .pointer("/environment/image/kind")
            .and_then(Value::as_str)
            != Some("build")
        {
            return Err(EnvironmentError::build(
                "/environment/image/context",
                "a build context can bind only a custom-build configuration",
            ));
        }
        let runtime_user = configuration
            .resolved_value()
            .pointer("/environment/runtime/user")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                EnvironmentError::build(
                    "/environment/runtime/user",
                    "custom image build requires a runtime user",
                )
            })?;
        let configured_context: RawEnvironmentPath = serde_json::from_value(
            configuration
                .resolved_value()
                .pointer("/environment/image/context")
                .cloned()
                .ok_or_else(|| {
                    EnvironmentError::build(
                        "/environment/image/context",
                        "custom image build requires a context path",
                    )
                })?,
        )
        .map_err(|_| {
            EnvironmentError::build(
                "/environment/image/context",
                "custom image build context could not be decoded",
            )
        })?;
        let context_ref = build_context_ref(
            &configured_context.normalized(runtime_user)?,
            &source_content_identity,
        )?;
        Ok(Self {
            root: root.into(),
            source_content_identity,
            configuration_digest: configuration.configuration_digest().clone(),
            context_ref,
        })
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn binds(&self, plan: &ImageBuildPlan) -> bool {
        plan.context_ref == self.context_ref.to_string()
    }
}

const MAX_BUILD_CONTEXT_ENTRIES: usize = 100_000;
const MAX_BUILD_CONTEXT_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Bind the configured project build context to the exact local project tree.
///
/// A project build is evaluated before the managed workspace exists, so its
/// context must be explicitly rooted in the initialized project. Other
/// environment path bases fail closed instead of being guessed or mapped to
/// ambient host state.
pub fn bind_project_build_context(
    configuration: &ConfigurationDocument,
    project_root: &Path,
) -> Result<Option<BuildContext>, EnvironmentError> {
    if configuration
        .resolved_value()
        .pointer("/environment/image/kind")
        .and_then(Value::as_str)
        != Some("build")
    {
        return Ok(None);
    }
    let configured_context: RawEnvironmentPath = serde_json::from_value(
        configuration
            .resolved_value()
            .pointer("/environment/image/context")
            .cloned()
            .ok_or_else(|| {
                EnvironmentError::build(
                    "/environment/image/context",
                    "custom image build requires a context path",
                )
            })?,
    )
    .map_err(|_| {
        EnvironmentError::build(
            "/environment/image/context",
            "custom image build context could not be decoded",
        )
    })?;
    let relative = match configured_context {
        RawEnvironmentPath::Workspace { path } => path,
        RawEnvironmentPath::EnvironmentHome { .. } | RawEnvironmentPath::Absolute { .. } => {
            return Err(EnvironmentError::build(
                "/environment/image/context",
                "a native project build context must be workspace-relative",
            ));
        }
    };
    let canonical_project = fs::canonicalize(project_root).map_err(|_| {
        EnvironmentError::build(
            "/environment/image/context",
            "the project root is unavailable or cannot be resolved",
        )
    })?;
    let candidate = canonical_project.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
    let canonical_context = fs::canonicalize(candidate).map_err(|_| {
        EnvironmentError::build(
            "/environment/image/context",
            "the configured build context is unavailable or cannot be resolved",
        )
    })?;
    if !canonical_context.is_dir() || !canonical_context.starts_with(&canonical_project) {
        return Err(EnvironmentError::build(
            "/environment/image/context",
            "the configured build context escapes the selected project",
        ));
    }
    let source_content_identity = digest_build_context(&canonical_context)?;
    BuildContext::bind(configuration, canonical_context, source_content_identity).map(Some)
}

fn digest_build_context(root: &Path) -> Result<Digest, EnvironmentError> {
    let mut entries = Vec::new();
    collect_build_context_entries(root, root, &mut entries)?;
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    if entries.len() > MAX_BUILD_CONTEXT_ENTRIES {
        return Err(build_context_unavailable());
    }

    let mut total_bytes = 0_u64;
    let mut hasher = Sha256::new();
    for (relative, path, is_directory, length) in entries {
        hasher.update(if is_directory {
            b"directory\0".as_slice()
        } else {
            b"file\0".as_slice()
        });
        hasher.update((relative.len() as u64).to_le_bytes());
        hasher.update(relative.as_bytes());
        hasher.update(length.to_le_bytes());
        if is_directory {
            continue;
        }
        total_bytes = total_bytes
            .checked_add(length)
            .filter(|bytes| *bytes <= MAX_BUILD_CONTEXT_BYTES)
            .ok_or_else(build_context_unavailable)?;
        let mut file = File::open(path).map_err(|_| build_context_unavailable())?;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let count = file
                .read(&mut buffer)
                .map_err(|_| build_context_unavailable())?;
            if count == 0 {
                break;
            }
            hasher.update(&buffer[..count]);
        }
    }
    let mut value = String::with_capacity(71);
    value.push_str("sha256:");
    for byte in hasher.finalize() {
        write!(&mut value, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(Digest::try_from(value).expect("SHA-256 formatting is canonical"))
}

fn collect_build_context_entries(
    root: &Path,
    directory: &Path,
    entries: &mut Vec<(String, PathBuf, bool, u64)>,
) -> Result<(), EnvironmentError> {
    let children = fs::read_dir(directory).map_err(|_| build_context_unavailable())?;
    for child in children {
        let child = child.map_err(|_| build_context_unavailable())?;
        let path = child.path();
        let metadata = fs::symlink_metadata(&path).map_err(|_| build_context_unavailable())?;
        if unsafe_build_context_entry(&metadata) {
            return Err(EnvironmentError::build(
                "/environment/image/context",
                "the build context contains a link or reparse point",
            ));
        }
        let relative = path
            .strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
            .map(|value| value.replace('\\', "/"))
            .filter(|value| !value.is_empty())
            .ok_or_else(build_context_unavailable)?;
        let is_directory = metadata.is_dir();
        if !is_directory && !metadata.is_file() {
            return Err(build_context_unavailable());
        }
        entries.push((relative, path.clone(), is_directory, metadata.len()));
        if entries.len() > MAX_BUILD_CONTEXT_ENTRIES {
            return Err(build_context_unavailable());
        }
        if is_directory {
            collect_build_context_entries(root, &path, entries)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn unsafe_build_context_entry(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn unsafe_build_context_entry(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

const fn build_context_unavailable() -> EnvironmentError {
    EnvironmentError::build(
        "/environment/image/context",
        "the build context is unreadable or outside its bounded contract",
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SuppressedResourceKind {
    BuildCacheImport,
    RuntimeCache,
    ServiceNetwork,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SuppressedResource {
    pub kind: SuppressedResourceKind,
    pub id: String,
    pub capability_grant: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum PreparedImage {
    Prebuilt {
        reference: String,
        manifest_digest: Digest,
    },
    Build(ImageBuildPlan),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedEnvironment {
    environment_id: String,
    plan_fingerprint: Digest,
    component_plan_digest: Digest,
    image: PreparedImage,
    runtime_user: String,
    init: Vec<String>,
    tools: Vec<ToolRequirement>,
    elevation: ElevationMode,
    resources: ResourceLimits,
    hooks: HookGraph,
    caches: Vec<CachePlan>,
    services: ServiceGraph,
    suppressed: Vec<SuppressedResource>,
}

impl PreparedEnvironment {
    #[must_use]
    pub fn environment_id(&self) -> &str {
        &self.environment_id
    }

    #[must_use]
    pub fn runtime_user(&self) -> &str {
        &self.runtime_user
    }

    #[must_use]
    pub const fn resources(&self) -> &ResourceLimits {
        &self.resources
    }

    #[must_use]
    pub fn image_build_plan(&self) -> Option<&ImageBuildPlan> {
        match &self.image {
            PreparedImage::Build(plan) => Some(plan),
            PreparedImage::Prebuilt { .. } => None,
        }
    }

    #[must_use]
    pub fn suppressed_resources(&self) -> &[SuppressedResource] {
        &self.suppressed
    }

    #[must_use]
    pub fn plan_fingerprint(&self) -> &Digest {
        &self.plan_fingerprint
    }

    #[must_use]
    pub fn component_plan_digest(&self) -> &Digest {
        &self.component_plan_digest
    }

    pub fn activate(
        &self,
        images: &VerifiedImageSet,
        platform: Platform,
        codex_artifact_ref: impl Into<String>,
    ) -> Result<EnvironmentPlan, EnvironmentError> {
        let expected_source = match &self.image {
            PreparedImage::Prebuilt {
                reference,
                manifest_digest,
            } => {
                if images.manifest_digest() != manifest_digest {
                    return Err(EnvironmentError::image(
                        "/environment/image/digest",
                        "verified image manifest does not match the resolved image",
                    ));
                }
                image_source_digest(reference, manifest_digest)?
            }
            PreparedImage::Build(plan) => build_source_digest(plan)?,
        };
        if images.source_digest() != &expected_source {
            return Err(EnvironmentError::image(
                "/environment/image",
                "verified image evidence is bound to a different source plan",
            ));
        }
        let codex_artifact_ref = codex_artifact_ref.into();
        require_id(
            &codex_artifact_ref,
            "/environment/codexArtifactRef",
            "Codex artifact reference",
        )?;
        let plan = EnvironmentPlan {
            environment_id: self.environment_id.clone(),
            image: images.artifact(platform).clone(),
            runtime_user: self.runtime_user.clone(),
            init: self.init.clone(),
            tools: self.tools.clone(),
            elevation: self.elevation,
            resources: self.resources.clone(),
            hooks: self.hooks.clone(),
            caches: self.caches.clone(),
            services: self.services.clone(),
            codex_artifact_ref,
        };
        plan.validate()?;
        Ok(plan)
    }
}

pub fn prepare_environment(
    configuration: &ConfigurationDocument,
    resolved_plan: &ResolvedPlan,
    build_context: Option<&BuildContext>,
) -> Result<PreparedEnvironment, EnvironmentError> {
    if !resolved_plan.binds_configuration(configuration) {
        return Err(EnvironmentError::resource(
            "/resolvedPlan",
            "resolved plan is bound to a different configuration",
        ));
    }
    if let Some(build_context) = build_context
        && build_context.configuration_digest != *configuration.configuration_digest()
    {
        return Err(EnvironmentError::build(
            "/environment/image/context",
            "build context is bound to a different configuration",
        ));
    }
    let raw: RawEnvironment = serde_json::from_value(
        configuration
            .resolved_value()
            .get("environment")
            .cloned()
            .ok_or_else(|| {
                EnvironmentError::resource(
                    "/environment",
                    "validated configuration has no environment definition",
                )
            })?,
    )
    .map_err(|_| {
        EnvironmentError::resource(
            "/environment",
            "environment definition could not be decoded into the frozen contract",
        )
    })?;
    require_id(
        &raw.runtime.user,
        "/environment/runtime/user",
        "runtime user",
    )?;
    if raw.runtime.user.contains(['/', '\\', ':']) {
        return Err(EnvironmentError::resource(
            "/environment/runtime/user",
            "runtime user is not a portable Linux account name",
        ));
    }

    let plan_fingerprint = resolved_plan.fingerprint().clone();
    let component_plan_digest = resolved_plan
        .component_plan(crate::configuration::ComponentKind::Environment)
        .plan_digest()
        .clone();
    let environment_id = derived_id(
        "env",
        &json!({
            "project": configuration.project_id(),
            // V1 has one primary environment slot per configured project.
            // Configuration and resolved-plan changes replace compute in
            // that slot; they do not allocate a new durable environment.
            "slot": "primary-v1",
        }),
    )?;
    let sharing = SharingState::from_configuration(configuration.resolved_value());
    let mut suppressed = Vec::new();
    let image = compile_image(
        raw.image,
        build_context,
        &sharing,
        &component_plan_digest,
        &raw.runtime.user,
        &mut suppressed,
    )?;
    let tools = compile_tools(raw.tools)?;
    let hooks = compile_hooks(raw.hooks, &raw.runtime.user)?;
    let caches = compile_caches(
        raw.caches,
        &raw.runtime.user,
        &sharing,
        &environment_id,
        &mut suppressed,
    )?;
    let services = compile_services(raw.services, &sharing, &environment_id, &mut suppressed)?;
    suppressed.sort_by(|left, right| left.id.cmp(&right.id));

    Ok(PreparedEnvironment {
        environment_id,
        plan_fingerprint,
        component_plan_digest,
        image,
        runtime_user: raw.runtime.user,
        init: raw.runtime.init,
        tools,
        elevation: effective_elevation(configuration.resolved_value()),
        resources: raw.runtime.resources,
        hooks,
        caches,
        services,
        suppressed,
    })
}

fn compile_image(
    raw: RawImage,
    build_context: Option<&BuildContext>,
    sharing: &SharingState,
    component_plan_digest: &Digest,
    runtime_user: &str,
    suppressed: &mut Vec<SuppressedResource>,
) -> Result<PreparedImage, EnvironmentError> {
    match raw {
        RawImage::Image {
            image,
            platforms,
            verification,
        } => {
            require_platforms(platforms)?;
            verification.require_complete()?;
            require_id(
                &image.reference,
                "/environment/image/image/reference",
                "image reference",
            )?;
            Ok(PreparedImage::Prebuilt {
                reference: image.reference,
                manifest_digest: image.digest,
            })
        }
        RawImage::Build {
            context,
            dockerfile,
            target,
            platforms,
            cache,
            secrets,
            ssh,
            resources,
            verification,
        } => {
            require_platforms(platforms)?;
            verification.require_complete()?;
            let build_context = build_context.ok_or_else(|| {
                EnvironmentError::build(
                    "/environment/image/context",
                    "custom image build requires a bound context identity",
                )
            })?;
            let dockerfile = ContextRelativePath::parse(dockerfile)?;
            dockerfile.prove_contained(build_context.root())?;
            let context_ref = build_context_ref(
                &context.normalized(runtime_user)?,
                &build_context.source_content_identity,
            )?;
            if context_ref != build_context.context_ref {
                return Err(EnvironmentError::build(
                    "/environment/image/context",
                    "build context identity does not match the selected configuration",
                ));
            }
            let cache = compile_build_cache(cache, sharing, suppressed)?;
            let secret_bindings = compile_channels(secrets, true)?;
            let ssh_bindings = compile_channels(ssh, false)?;
            let build_id = derived_id(
                "build",
                &json!({
                    // Equivalent fresh provider observations must not force a
                    // new project image. The stable environment component and
                    // exact context content own the build identity.
                    "component": component_plan_digest,
                    "context": &context_ref,
                    "dockerfile": dockerfile.as_str(),
                    "target": target,
                }),
            )?;
            let plan = ImageBuildPlan {
                build_id,
                context_ref: context_ref.to_string(),
                dockerfile: dockerfile.as_str().to_owned(),
                target,
                platforms: [Platform::LinuxAmd64, Platform::LinuxArm64],
                cache,
                secret_bindings,
                ssh_bindings,
                resources,
            };
            plan.validate()?;
            Ok(PreparedImage::Build(plan))
        }
    }
}

fn build_context_ref(
    configured_path: &str,
    source_content_identity: &Digest,
) -> Result<Digest, EnvironmentError> {
    Digest::of_json(&json!({
        "configuredPath": configured_path,
        "sourceContentIdentity": source_content_identity,
    }))
    .map_err(|_| {
        EnvironmentError::build(
            "/environment/image/context",
            "build context identity could not be canonicalized",
        )
    })
}

fn compile_build_cache(
    raw: RawBuildCache,
    sharing: &SharingState,
    suppressed: &mut Vec<SuppressedResource>,
) -> Result<BuildCachePlan, EnvironmentError> {
    match raw {
        RawBuildCache::Disabled => Ok(BuildCachePlan::Disabled),
        RawBuildCache::Enabled {
            imports,
            exports,
            maximum_bytes,
            credential_free,
        } => {
            let mut effective = Vec::new();
            for import in imports {
                match import {
                    RawBuildCacheImport::Private { id, scope } => {
                        require_id(&id, "/environment/image/cache/imports", "cache ID")?;
                        effective.push(BuildCacheImportReference::Private(
                            PrivateBuildCacheReference {
                                cache_id: id,
                                scope,
                            },
                        ));
                    }
                    RawBuildCacheImport::Shared {
                        id,
                        scope,
                        capability_grant,
                    } => {
                        if sharing.build_cache_imports.contains(&capability_grant) {
                            effective.push(BuildCacheImportReference::Shared(
                                SharedBuildCacheImportReference {
                                    cache_id: id,
                                    scope,
                                    capability_grant,
                                },
                            ));
                        } else {
                            suppressed.push(SuppressedResource {
                                kind: SuppressedResourceKind::BuildCacheImport,
                                id,
                                capability_grant,
                            });
                        }
                    }
                }
            }
            effective.sort_by(|left, right| build_cache_key(left).cmp(build_cache_key(right)));
            let mut exports: Vec<_> = exports
                .into_iter()
                .map(|endpoint| PrivateBuildCacheReference {
                    cache_id: endpoint.id,
                    scope: endpoint.scope,
                })
                .collect();
            exports.sort_by(|left, right| left.cache_id.cmp(&right.cache_id));
            Ok(BuildCachePlan::Enabled {
                imports: effective,
                exports,
                maximum_bytes,
                credential_free,
            })
        }
    }
}

fn build_cache_key(reference: &BuildCacheImportReference) -> &str {
    match reference {
        BuildCacheImportReference::Private(reference) => &reference.cache_id,
        BuildCacheImportReference::Shared(reference) => &reference.cache_id,
    }
}

fn compile_channels(
    bindings: Vec<RawBuildChannel>,
    secret: bool,
) -> Result<Vec<BuildChannelBinding>, EnvironmentError> {
    let mut ids = BTreeSet::new();
    let mut mounts = BTreeSet::new();
    let mut result = Vec::with_capacity(bindings.len());
    for binding in bindings {
        let expected_kind = if secret { "secret" } else { "credential" };
        if binding.handle.kind != expected_kind {
            return Err(EnvironmentError::secret(
                if secret {
                    "/environment/image/secrets"
                } else {
                    "/environment/image/ssh"
                },
                "build channel handle kind does not match its channel",
            ));
        }
        if !ids.insert(binding.id.clone()) || !mounts.insert(binding.mount_id.clone()) {
            return Err(EnvironmentError::secret(
                if secret {
                    "/environment/image/secrets"
                } else {
                    "/environment/image/ssh"
                },
                "build channel IDs and mount IDs must be unique",
            ));
        }
        let mut step_ids = binding.steps;
        step_ids.sort();
        result.push(BuildChannelBinding {
            binding_id: binding.id,
            handle_id: binding.handle.id,
            mount_id: binding.mount_id,
            step_ids,
        });
    }
    result.sort_by(|left, right| left.binding_id.cmp(&right.binding_id));
    Ok(result)
}

fn compile_tools(raw: Vec<RawTool>) -> Result<Vec<ToolRequirement>, EnvironmentError> {
    let mut ids = BTreeSet::new();
    let mut tools = Vec::with_capacity(raw.len());
    for tool in raw {
        if !ids.insert(tool.id.clone()) {
            return Err(EnvironmentError::resource(
                "/environment/tools",
                "tool IDs must be unique",
            ));
        }
        tools.push(ToolRequirement {
            tool_id: tool.id,
            kind: tool.kind,
            version: tool.version,
            check_argv: tool.check,
        });
    }
    tools.sort_by(|left, right| left.tool_id.cmp(&right.tool_id));
    Ok(tools)
}

fn compile_hooks(raw: RawHookGraph, runtime_user: &str) -> Result<HookGraph, EnvironmentError> {
    let mut hooks = Vec::with_capacity(raw.hooks.len());
    let mut phases = BTreeMap::new();
    for hook in raw.hooks {
        if phases.insert(hook.id.clone(), hook.phase.clone()).is_some() {
            return Err(EnvironmentError::resource(
                "/environment/hooks/hooks",
                "hook IDs must be unique",
            ));
        }
        hooks.push(Hook {
            hook_id: hook.id,
            phase: hook.phase,
            argv: hook.argv,
            working_directory: hook.working_directory.normalized(runtime_user)?,
            environment: compile_bindings(hook.environment)?,
            timeout_seconds: hook.timeout_seconds,
            failure: hook.failure,
            retry: hook.retry,
            logging: hook.logging,
            cancellation: hook.cancellation,
        });
    }
    validate_hook_graph(&phases, &raw.edges)?;
    hooks.sort_by(|left, right| left.hook_id.cmp(&right.hook_id));
    let mut edges: Vec<_> = raw
        .edges
        .into_iter()
        .map(|edge| HookEdge {
            before: edge.before,
            after: edge.after,
        })
        .collect();
    edges.sort_by(|left, right| (&left.before, &left.after).cmp(&(&right.before, &right.after)));
    let graph = HookGraph { hooks, edges };
    super::schema::validate("HookGraph", &graph)?;
    Ok(graph)
}

fn validate_hook_graph(
    phases: &BTreeMap<String, HookPhase>,
    edges: &[RawEdge],
) -> Result<(), EnvironmentError> {
    let mut graph_edges = Vec::with_capacity(edges.len());
    for edge in edges {
        let Some(before) = phases.get(&edge.before) else {
            return Err(EnvironmentError::resource(
                "/environment/hooks/edges",
                "hook edge references an unknown hook",
            ));
        };
        let Some(after) = phases.get(&edge.after) else {
            return Err(EnvironmentError::resource(
                "/environment/hooks/edges",
                "hook edge references an unknown hook",
            ));
        };
        if before.order() > after.order() {
            return Err(EnvironmentError::resource(
                "/environment/hooks/edges",
                "hook edge reverses lifecycle phase order",
            ));
        }
        graph_edges.push((edge.before.as_str(), edge.after.as_str()));
    }
    validate_dag(phases.keys().map(String::as_str), graph_edges)
}

fn compile_caches(
    raw: Vec<RawCache>,
    runtime_user: &str,
    sharing: &SharingState,
    environment_id: &str,
    suppressed: &mut Vec<SuppressedResource>,
) -> Result<Vec<CachePlan>, EnvironmentError> {
    let mut ids = BTreeSet::new();
    let mut result = Vec::new();
    for cache in raw {
        if !ids.insert(cache.id.clone()) {
            return Err(EnvironmentError::resource(
                "/environment/caches",
                "cache IDs must be unique",
            ));
        }
        if let Some(grant) = &cache.capability_grant
            && !sharing.caches.contains(grant)
        {
            suppressed.push(SuppressedResource {
                kind: SuppressedResourceKind::RuntimeCache,
                id: cache.id,
                capability_grant: grant.clone(),
            });
            continue;
        }
        let ownership_id = derived_id(
            "cache-owner",
            &json!({"environment": environment_id, "cache": cache.id}),
        )?;
        result.push(CachePlan {
            cache_id: cache.id,
            target_path: cache.target.normalized(runtime_user)?,
            scope: cache.scope,
            capability_grant: cache.capability_grant,
            retention: cache.retention,
            credential_free: cache.credential_free,
            maximum_bytes: cache.maximum_bytes,
            ownership_id,
        });
    }
    result.sort_by(|left, right| left.cache_id.cmp(&right.cache_id));
    for cache in &result {
        super::schema::validate("CachePlan", cache)?;
    }
    Ok(result)
}

fn compile_services(
    raw: Vec<RawService>,
    sharing: &SharingState,
    environment_id: &str,
    suppressed: &mut Vec<SuppressedResource>,
) -> Result<ServiceGraph, EnvironmentError> {
    let mut ids = BTreeSet::new();
    for service in &raw {
        if !ids.insert(service.id.clone()) {
            return Err(EnvironmentError::resource(
                "/environment/services",
                "service IDs must be unique",
            ));
        }
    }
    let edges = raw.iter().flat_map(|service| {
        service
            .dependencies
            .iter()
            .map(|dependency| (dependency.as_str(), service.id.as_str()))
    });
    validate_dag(ids.iter().map(String::as_str), edges)?;

    let mut services = Vec::new();
    for mut service in raw {
        if let Some(grant) = &service.capability_grant
            && !sharing.service_networks.contains(grant)
        {
            suppressed.push(SuppressedResource {
                kind: SuppressedResourceKind::ServiceNetwork,
                id: service.id,
                capability_grant: grant.clone(),
            });
            continue;
        }
        service.dependencies.sort();
        service.volumes.sort();
        service
            .secrets
            .sort_by(|left, right| left.id.cmp(&right.id));
        let ownership_id = derived_id(
            "service-owner",
            &json!({"environment": environment_id, "service": service.id}),
        )?;
        let origin_id = derived_id(
            "service-origin",
            &json!({"environment": environment_id, "service": service.id}),
        )?;
        let image = format!("{}@{}", service.image.reference, service.image.digest);
        require_id(
            &image,
            "/environment/services/image",
            "service image identity",
        )?;
        services.push(Service {
            service_id: service.id,
            image,
            argv: service.argv,
            environment: compile_bindings(service.environment)?,
            dependencies: service.dependencies,
            required: service.required,
            health: service.health,
            network_scope: service.network_scope,
            capability_grant: service.capability_grant,
            startup_timeout_seconds: service.startup_timeout_seconds,
            shutdown_timeout_seconds: service.shutdown_timeout_seconds,
            retry: service.retry,
            resources: service.resources,
            retention: service.retention,
            ownership_id,
            origin_id,
            volume_refs: service.volumes,
            secret_handles: service
                .secrets
                .into_iter()
                .map(|secret| secret.id)
                .collect(),
        });
    }
    let effective_ids: BTreeSet<_> = services
        .iter()
        .map(|service| service.service_id.as_str())
        .collect();
    if services.iter().any(|service| {
        service
            .dependencies
            .iter()
            .any(|dependency| !effective_ids.contains(dependency.as_str()))
    }) {
        return Err(EnvironmentError::resource(
            "/environment/services/dependencies",
            "effective service depends on an inert service",
        ));
    }
    services.sort_by(|left, right| left.service_id.cmp(&right.service_id));
    let graph = ServiceGraph { services };
    super::schema::validate("ServiceGraph", &graph)?;
    Ok(graph)
}

fn compile_bindings(
    raw: Vec<RawEnvironmentBinding>,
) -> Result<Vec<EnvironmentBinding>, EnvironmentError> {
    let mut names = BTreeSet::new();
    let mut result = Vec::with_capacity(raw.len());
    for binding in raw {
        if !names.insert(binding.name.clone()) {
            return Err(EnvironmentError::resource(
                "/environment/environment",
                "environment binding names must be unique",
            ));
        }
        result.push(EnvironmentBinding {
            name: binding.name,
            projection_id: binding.projection,
        });
    }
    result.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(result)
}

fn validate_dag<'a>(
    nodes: impl IntoIterator<Item = &'a str>,
    edges: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<(), EnvironmentError> {
    let nodes: BTreeSet<_> = nodes.into_iter().collect();
    let mut incoming: BTreeMap<_, usize> = nodes.iter().map(|node| (*node, 0)).collect();
    let mut outgoing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut unique_edges = BTreeSet::new();
    for (before, after) in edges {
        if !nodes.contains(before)
            || !nodes.contains(after)
            || !unique_edges.insert((before, after))
        {
            return Err(EnvironmentError::resource(
                "/environment/graph",
                "graph edges must be unique and reference declared nodes",
            ));
        }
        *incoming.get_mut(after).expect("declared node") += 1;
        outgoing.entry(before).or_default().push(after);
    }
    let mut ready: BTreeSet<_> = incoming
        .iter()
        .filter_map(|(node, count)| (*count == 0).then_some(*node))
        .collect();
    let mut visited = 0;
    while let Some(node) = ready.pop_first() {
        visited += 1;
        for after in outgoing.get(node).into_iter().flatten() {
            let count = incoming.get_mut(after).expect("declared node");
            *count -= 1;
            if *count == 0 {
                ready.insert(after);
            }
        }
    }
    if visited == nodes.len() {
        Ok(())
    } else {
        Err(EnvironmentError::resource(
            "/environment/graph",
            "hook or service dependency graph contains a cycle",
        ))
    }
}

fn require_platforms(platforms: [Platform; 2]) -> Result<(), EnvironmentError> {
    let mut platforms = platforms;
    platforms.sort();
    if platforms == [Platform::LinuxAmd64, Platform::LinuxArm64] {
        Ok(())
    } else {
        Err(EnvironmentError::image(
            "/environment/image/platforms",
            "image definition must contain Linux amd64 and arm64 exactly once",
        ))
    }
}

fn require_id(
    value: &str,
    field: &'static str,
    noun: &'static str,
) -> Result<(), EnvironmentError> {
    if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
        Err(EnvironmentError::resource(
            field,
            match noun {
                "runtime user" => "runtime user is outside the supported identifier bounds",
                "image reference" => "image reference is outside the supported identifier bounds",
                "Codex artifact reference" => {
                    "Codex artifact reference is outside the supported identifier bounds"
                }
                "service image identity" => {
                    "service image identity is outside the supported identifier bounds"
                }
                _ => "environment identifier is outside the supported bounds",
            },
        ))
    } else {
        Ok(())
    }
}

fn derived_id(prefix: &str, value: &Value) -> Result<String, EnvironmentError> {
    let digest = Digest::of_json(value).map_err(|_| {
        EnvironmentError::resource(
            "/environment",
            "environment identity could not be canonicalized",
        )
    })?;
    Ok(format!("{prefix}-{}", &digest.as_str()[7..31]))
}

fn effective_elevation(value: &Value) -> ElevationMode {
    let enabled = value
        .pointer("/capabilities/enabled")
        .and_then(Value::as_bool)
        == Some(true)
        && value
            .pointer("/capabilities/privilege/enabled")
            .and_then(Value::as_bool)
            == Some(true);
    if !enabled {
        return ElevationMode::None;
    }
    match value
        .pointer("/capabilities/privilege/mode")
        .and_then(Value::as_str)
    {
        Some("direct-root") => ElevationMode::DirectRoot,
        Some("passwordless") => ElevationMode::Passwordless,
        _ => ElevationMode::None,
    }
}

#[derive(Default)]
struct SharingState {
    caches: BTreeSet<String>,
    build_cache_imports: BTreeSet<String>,
    service_networks: BTreeSet<String>,
}

impl SharingState {
    fn from_configuration(value: &Value) -> Self {
        let root_enabled = value
            .pointer("/capabilities/enabled")
            .and_then(Value::as_bool)
            == Some(true);
        let sharing_enabled = root_enabled
            && value
                .pointer("/capabilities/sharing/enabled")
                .and_then(Value::as_bool)
                == Some(true);
        Self {
            caches: active_ids(value, sharing_enabled, "caches"),
            build_cache_imports: active_ids(value, sharing_enabled, "buildCacheImports"),
            service_networks: active_ids(value, sharing_enabled, "serviceNetworks"),
        }
    }
}

fn active_ids(value: &Value, parent_enabled: bool, leaf: &str) -> BTreeSet<String> {
    let pointer = format!("/capabilities/sharing/{leaf}");
    value
        .pointer(&pointer)
        .filter(|leaf| parent_enabled && leaf.get("enabled").and_then(Value::as_bool) == Some(true))
        .and_then(|leaf| leaf.get("grants"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|grant| grant.get("id").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawEnvironment {
    image: RawImage,
    runtime: RawRuntime,
    tools: Vec<RawTool>,
    hooks: RawHookGraph,
    caches: Vec<RawCache>,
    services: Vec<RawService>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum RawImage {
    Image {
        image: RawImageReference,
        platforms: [Platform; 2],
        verification: RawVerification,
    },
    Build {
        context: RawEnvironmentPath,
        dockerfile: String,
        target: Option<String>,
        platforms: [Platform; 2],
        cache: RawBuildCache,
        secrets: Vec<RawBuildChannel>,
        ssh: Vec<RawBuildChannel>,
        resources: ResourceLimits,
        verification: RawVerification,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawImageReference {
    reference: String,
    digest: Digest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawVerification {
    sbom: bool,
    provenance: bool,
    vulnerability_scan: bool,
}

impl RawVerification {
    fn require_complete(&self) -> Result<(), EnvironmentError> {
        if self.sbom && self.provenance && self.vulnerability_scan {
            Ok(())
        } else {
            Err(EnvironmentError::image(
                "/environment/image/verification",
                "SBOM, provenance, and vulnerability verification are mandatory",
            ))
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
enum RawBuildCache {
    Disabled,
    Enabled {
        imports: Vec<RawBuildCacheImport>,
        exports: Vec<RawPrivateBuildCache>,
        #[serde(rename = "maximumBytes")]
        maximum_bytes: u64,
        #[serde(rename = "credentialFree")]
        credential_free: bool,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawBuildCacheImport {
    Private {
        id: String,
        scope: PrivateScope,
    },
    Shared {
        id: String,
        scope: SharedScope,
        #[serde(rename = "capabilityGrant")]
        capability_grant: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPrivateBuildCache {
    id: String,
    scope: PrivateScope,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpaqueHandle {
    kind: String,
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawBuildChannel {
    id: String,
    #[serde(alias = "secret", alias = "credential")]
    handle: RawOpaqueHandle,
    mount_id: String,
    steps: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawRuntime {
    user: String,
    init: Vec<String>,
    resources: ResourceLimits,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawTool {
    id: String,
    kind: ToolKind,
    version: String,
    check: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawEnvironmentBinding {
    name: String,
    projection: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawHook {
    id: String,
    phase: HookPhase,
    argv: Vec<String>,
    working_directory: RawEnvironmentPath,
    environment: Vec<RawEnvironmentBinding>,
    timeout_seconds: u64,
    failure: HookFailureDisposition,
    retry: HookRetryPolicy,
    logging: HookLoggingPolicy,
    cancellation: HookCancellationPolicy,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawEdge {
    before: String,
    after: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawHookGraph {
    hooks: Vec<RawHook>,
    edges: Vec<RawEdge>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawCache {
    id: String,
    target: RawEnvironmentPath,
    scope: CacheScope,
    capability_grant: Option<String>,
    retention: CacheRetention,
    maximum_bytes: u64,
    credential_free: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawService {
    id: String,
    image: RawImageReference,
    argv: Vec<String>,
    environment: Vec<RawEnvironmentBinding>,
    dependencies: Vec<String>,
    required: bool,
    health: ServiceHealth,
    network_scope: CacheScope,
    capability_grant: Option<String>,
    startup_timeout_seconds: u64,
    shutdown_timeout_seconds: u64,
    retry: ServiceRetryPolicy,
    resources: ResourceLimits,
    retention: ServiceRetention,
    volumes: Vec<String>,
    secrets: Vec<RawOpaqueHandle>,
}

#[derive(Deserialize)]
#[serde(tag = "base", rename_all = "kebab-case", deny_unknown_fields)]
enum RawEnvironmentPath {
    Workspace { path: String },
    EnvironmentHome { path: String },
    Absolute { path: String },
}

impl RawEnvironmentPath {
    fn normalized(&self, runtime_user: &str) -> Result<String, EnvironmentError> {
        let (base, path) = match self {
            Self::Workspace { path } => ("/workspace", path.as_str()),
            Self::EnvironmentHome { path } => {
                return join_environment_path(&format!("/home/{runtime_user}"), path);
            }
            Self::Absolute { path } => ("", path.as_str()),
        };
        join_environment_path(base, path)
    }
}

fn join_environment_path(base: &str, path: &str) -> Result<String, EnvironmentError> {
    let path = path.replace('\\', "/");
    let mut components = Vec::new();
    for component in path.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                return Err(EnvironmentError::resource(
                    "/environment/path",
                    "environment path contains parent traversal",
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
        format!("{base}/{suffix}")
    };
    if result == "/" || result.starts_with('/') {
        Ok(result)
    } else {
        Err(EnvironmentError::resource(
            "/environment/path",
            "environment path is not absolute after normalization",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Value, json};

    use super::{BuildContext, bind_project_build_context, prepare_environment};
    use crate::{
        configuration::{
            ConfigurationDocument, Digest, PUBLIC_SCHEMA, compile_test_plan, compile_test_plan_at,
        },
        environment::{EnvironmentErrorCode, ImageArtifact, Platform, VerifiedImageSet},
        host_control::test_support::TestDirectory,
    };

    fn example_value() -> Value {
        let schema: Value = serde_json::from_str(PUBLIC_SCHEMA).unwrap();
        schema["$defs"]["ConfigurationDocument"]["examples"][0].clone()
    }

    fn document(value: &Value) -> ConfigurationDocument {
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(value).unwrap()).unwrap()
    }

    fn verified_images(manifest_digest: Digest) -> VerifiedImageSet {
        let reference = "registry.example.test/spacesuit/tools";
        let artifact = |platform, byte: char| ImageArtifact {
            image_id: reference.to_owned(),
            digest: Digest::try_from(format!("sha256:{}", byte.to_string().repeat(64))).unwrap(),
            platform,
            sbom_ref: format!("sbom-{byte}"),
            provenance_ref: format!("provenance-{byte}"),
            verified: true,
        };
        VerifiedImageSet::for_prebuilt(
            reference,
            manifest_digest,
            [
                artifact(Platform::LinuxArm64, 'c'),
                artifact(Platform::LinuxAmd64, 'b'),
            ],
            Digest::of_text("verification-evidence"),
            true,
        )
        .unwrap()
    }

    #[test]
    fn minimal_prebuilt_definition_activates_only_matching_verified_artifact() {
        let configuration = document(&example_value());
        let resolved = compile_test_plan(&configuration);
        let prepared = prepare_environment(&configuration, &resolved, None).unwrap();
        assert!(prepared.image_build_plan().is_none());
        assert!(prepared.suppressed_resources().is_empty());

        let manifest_digest = Digest::try_from(
            example_value()["environment"]["image"]["image"]["digest"]
                .as_str()
                .unwrap()
                .to_owned(),
        )
        .unwrap();
        let plan = prepared
            .activate(
                &verified_images(manifest_digest),
                Platform::LinuxAmd64,
                "codex-artifact-1",
            )
            .unwrap();
        assert_eq!(plan.image.platform, Platform::LinuxAmd64);
        assert_eq!(plan.runtime_user, "developer");
        assert_eq!(plan.services.services.len(), 0);

        let mut serialized = serde_json::to_value(&plan).unwrap();
        let decoded = crate::environment::EnvironmentContract::from_json(serialized.clone())
            .expect("canonical plan round-trips");
        assert!(matches!(
            decoded,
            crate::environment::EnvironmentContract::EnvironmentPlan(_)
        ));
        serialized["unknown"] = json!(true);
        assert!(crate::environment::EnvironmentContract::from_json(serialized).is_err());
    }

    #[test]
    fn equivalent_fresh_provider_observations_reuse_the_environment_identity() {
        let configuration = document(&example_value());
        let first_plan = compile_test_plan_at(
            &configuration,
            "2026-08-22T00:00:00Z",
            "2026-08-22T01:00:00Z",
            "2026-08-22T00:30:00Z",
        );
        let second_plan = compile_test_plan_at(
            &configuration,
            "2026-08-22T02:00:00Z",
            "2026-08-22T03:00:00Z",
            "2026-08-22T02:30:00Z",
        );
        assert_ne!(first_plan.plan_id(), second_plan.plan_id());

        let first = prepare_environment(&configuration, &first_plan, None).unwrap();
        let second = prepare_environment(&configuration, &second_plan, None).unwrap();
        assert_eq!(first.environment_id(), second.environment_id());
    }

    #[test]
    fn configuration_changes_reuse_the_primary_environment_identity() {
        let first_value = example_value();
        let mut second_value = first_value.clone();
        second_value["environment"]["runtime"]["resources"]["cpuMilli"] = json!(3000);

        let first_configuration = document(&first_value);
        let second_configuration = document(&second_value);
        let first_plan = compile_test_plan(&first_configuration);
        let second_plan = compile_test_plan(&second_configuration);
        assert_ne!(first_plan.fingerprint(), second_plan.fingerprint());

        let first = prepare_environment(&first_configuration, &first_plan, None).unwrap();
        let second = prepare_environment(&second_configuration, &second_plan, None).unwrap();
        assert_eq!(first.environment_id(), second.environment_id());
    }

    #[test]
    fn distinct_projects_receive_distinct_primary_environment_identities() {
        let first_value = example_value();
        let mut second_value = first_value.clone();
        second_value["project"]["id"] = json!("another-project");

        let first_configuration = document(&first_value);
        let second_configuration = document(&second_value);
        let first_plan = compile_test_plan(&first_configuration);
        let second_plan = compile_test_plan(&second_configuration);

        let first = prepare_environment(&first_configuration, &first_plan, None).unwrap();
        let second = prepare_environment(&second_configuration, &second_plan, None).unwrap();
        assert_ne!(first.environment_id(), second.environment_id());
    }

    #[test]
    fn configuration_and_resolved_plan_cannot_be_mixed() {
        let first = document(&example_value());
        let resolved = compile_test_plan(&first);
        let mut second_value = example_value();
        second_value["project"]["id"] = json!("other-project");
        let second = document(&second_value);
        let error = prepare_environment(&second, &resolved, None).unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::ResourceUnsupported);
    }

    #[test]
    fn disabled_sharing_keeps_intent_visible_but_has_no_effective_cache() {
        let mut value = example_value();
        value["capabilities"]["sharing"] = json!({
            "enabled": false,
            "caches": {
                "enabled": true,
                "grants": [{"id": "shared-cache", "shareId": "provider-cache"}]
            }
        });
        value["environment"]["caches"] = json!([{
            "id": "cargo",
            "target": {"base": "environment-home", "path": ".cargo"},
            "scope": "shared-capability",
            "capabilityGrant": "shared-cache",
            "retention": "replaceable",
            "maximumBytes": 1024,
            "credentialFree": true
        }]);
        let configuration = document(&value);
        let resolved = compile_test_plan(&configuration);
        let prepared = prepare_environment(&configuration, &resolved, None).unwrap();
        assert_eq!(prepared.suppressed_resources().len(), 1);
        let manifest_digest = Digest::try_from(
            value["environment"]["image"]["image"]["digest"]
                .as_str()
                .unwrap()
                .to_owned(),
        )
        .unwrap();
        let plan = prepared
            .activate(
                &verified_images(manifest_digest),
                Platform::LinuxAmd64,
                "codex-artifact-1",
            )
            .unwrap();
        assert!(plan.caches.is_empty());
    }

    #[test]
    fn tools_hooks_private_caches_and_services_compile_into_one_exact_plan() {
        let mut value = example_value();
        value["environment"]["tools"] = json!([{
            "id": "rust", "kind": "compiler", "version": "1.94.1",
            "check": ["rustc", "--version"]
        }]);
        value["environment"]["hooks"] = json!({
            "hooks": [{
                "id": "ready-check", "phase": "ready", "argv": ["/bin/true"],
                "workingDirectory": {"base": "workspace", "path": "."},
                "environment": [], "timeoutSeconds": 10, "failure": "stop",
                "retry": {"mode": "never"}, "logging": {"mode": "discard"},
                "cancellation": {"signal": "TERM", "graceSeconds": 1}
            }],
            "edges": []
        });
        value["environment"]["caches"] = json!([{
            "id": "cargo", "target": {"base": "environment-home", "path": ".cargo"},
            "scope": "environment-private", "retention": "replaceable",
            "maximumBytes": 4096, "credentialFree": true
        }]);
        value["environment"]["services"] = json!([{
            "id": "database",
            "image": {
                "reference": "registry.example.test/database",
                "digest": "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"
            },
            "argv": ["/bin/true"], "environment": [], "dependencies": [],
            "required": true,
            "health": {
                "kind": "process", "initialDelaySeconds": 0,
                "intervalSeconds": 1, "timeoutSeconds": 1,
                "successThreshold": 1, "failureThreshold": 1
            },
            "networkScope": "environment-private", "startupTimeoutSeconds": 10,
            "shutdownTimeoutSeconds": 10,
            "retry": {"maximumAttempts": 1, "backoffSeconds": 0, "idempotent": false},
            "resources": {"cpuMilli": 100, "memoryBytes": 1024, "processLimit": 4, "storageBytes": 1024},
            "retention": {"scope": "service-state", "scopeId": "database-state", "disposition": "durable"},
            "volumes": ["database-state"], "secrets": []
        }]);
        let configuration = document(&value);
        let resolved = compile_test_plan(&configuration);
        let prepared = prepare_environment(&configuration, &resolved, None).unwrap();
        let manifest_digest = Digest::try_from(
            value["environment"]["image"]["image"]["digest"]
                .as_str()
                .unwrap()
                .to_owned(),
        )
        .unwrap();
        let plan = prepared
            .activate(
                &verified_images(manifest_digest),
                Platform::LinuxAmd64,
                "codex-artifact-1",
            )
            .unwrap();
        assert_eq!(plan.tools.len(), 1);
        assert_eq!(plan.hooks.hooks.len(), 1);
        assert_eq!(plan.caches.len(), 1);
        assert_eq!(plan.services.services.len(), 1);
        assert_eq!(plan.caches[0].target_path, "/home/developer/.cargo");
    }

    #[test]
    fn hook_and_service_cycles_fail_before_a_provider_boundary() {
        let mut hook_value = example_value();
        let hook = |id: &str| {
            json!({
                "id": id,
                "phase": "start",
                "argv": ["/bin/true"],
                "workingDirectory": {"base": "workspace", "path": "."},
                "environment": [],
                "timeoutSeconds": 10,
                "failure": "stop",
                "retry": {"mode": "never"},
                "logging": {"mode": "discard"},
                "cancellation": {"signal": "TERM", "graceSeconds": 1}
            })
        };
        hook_value["environment"]["hooks"] = json!({
            "hooks": [hook("a"), hook("b")],
            "edges": [{"before": "a", "after": "b"}, {"before": "b", "after": "a"}]
        });
        let configuration = document(&hook_value);
        let resolved = compile_test_plan(&configuration);
        let error = prepare_environment(&configuration, &resolved, None).unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::ResourceUnsupported);
        assert!(error.message.contains("cycle"));

        let mut service_value = example_value();
        let service = |id: &str, dependency: &str| {
            json!({
                "id": id,
                "image": {
                    "reference": "registry.example.test/service",
                    "digest": "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"
                },
                "argv": ["/bin/true"],
                "environment": [],
                "dependencies": [dependency],
                "required": true,
                "health": {
                    "kind": "process", "initialDelaySeconds": 0,
                    "intervalSeconds": 1, "timeoutSeconds": 1,
                    "successThreshold": 1, "failureThreshold": 1
                },
                "networkScope": "environment-private",
                "startupTimeoutSeconds": 10,
                "shutdownTimeoutSeconds": 10,
                "retry": {"maximumAttempts": 1, "backoffSeconds": 0, "idempotent": false},
                "resources": {"cpuMilli": 100, "memoryBytes": 1024, "processLimit": 4, "storageBytes": 1024},
                "retention": {"scope": "service-state", "scopeId": "state", "disposition": "ephemeral"},
                "volumes": [], "secrets": []
            })
        };
        service_value["environment"]["services"] = json!([service("a", "b"), service("b", "a")]);
        let configuration = document(&service_value);
        let resolved = compile_test_plan(&configuration);
        let error = prepare_environment(&configuration, &resolved, None).unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::ResourceUnsupported);
        assert!(error.message.contains("cycle"));
    }

    #[test]
    fn custom_build_binds_context_and_opaque_channels_without_secret_bytes() {
        let context = TestDirectory::new();
        fs::write(context.path().join("Dockerfile"), b"FROM scratch\n").unwrap();
        let mut value = example_value();
        value["environment"]["image"] = json!({
            "kind": "build",
            "context": {"base": "workspace", "path": "."},
            "dockerfile": "Dockerfile",
            "platforms": ["linux/amd64", "linux/arm64"],
            "cache": {
                "mode": "enabled",
                "imports": [{"id": "local-build-cache", "scope": "environment-private"}],
                "exports": [{"id": "local-build-cache", "scope": "environment-private"}],
                "maximumBytes": 4096,
                "credentialFree": true
            },
            "secrets": [{
                "id": "registry-token", "secret": {"kind": "secret", "id": "secret-handle"},
                "mountId": "registry", "steps": ["fetch"]
            }],
            "ssh": [{
                "id": "source-key", "credential": {"kind": "credential", "id": "ssh-handle"},
                "mountId": "git", "steps": ["fetch"]
            }],
            "resources": {"cpuMilli": 1000, "memoryBytes": 1048576, "processLimit": 64, "storageBytes": 1048576},
            "verification": {"sbom": true, "provenance": true, "vulnerabilityScan": true}
        });
        let configuration = document(&value);
        let resolved = compile_test_plan(&configuration);
        let build_context = BuildContext::bind(
            &configuration,
            context.path(),
            Digest::of_text("source-content"),
        )
        .unwrap();
        let prepared =
            prepare_environment(&configuration, &resolved, Some(&build_context)).unwrap();
        let build = prepared.image_build_plan().unwrap();
        assert!(build_context.binds(build));
        let wrong_context = BuildContext::bind(
            &configuration,
            context.path(),
            Digest::of_text("different-source-content"),
        )
        .unwrap();
        assert!(!wrong_context.binds(build));
        let serialized = serde_json::to_string(build).unwrap();
        assert_eq!(
            build.platforms,
            [Platform::LinuxAmd64, Platform::LinuxArm64]
        );
        assert!(serialized.contains("local-build-cache"));
        assert!(serialized.contains("secret-handle"));
        assert!(serialized.contains("ssh-handle"));
        assert!(!serialized.contains(context.path().to_string_lossy().as_ref()));
        assert!(!serialized.contains("actual-secret-value"));
    }

    #[test]
    fn project_build_context_is_content_bound_and_project_contained() {
        let project = TestDirectory::new();
        let context = project.path().join(".devcontainer");
        fs::create_dir(&context).unwrap();
        fs::write(context.join("Dockerfile"), b"FROM scratch\n").unwrap();
        let mut value = example_value();
        value["environment"]["image"] = json!({
            "kind": "build",
            "context": {"base": "workspace", "path": ".devcontainer"},
            "dockerfile": "Dockerfile",
            "platforms": ["linux/amd64", "linux/arm64"],
            "cache": {"mode": "disabled"},
            "secrets": [],
            "ssh": [],
            "resources": {"cpuMilli": 1000, "memoryBytes": 1048576, "processLimit": 64, "storageBytes": 1048576},
            "verification": {"sbom": true, "provenance": true, "vulnerabilityScan": true}
        });
        let configuration = document(&value);
        let resolved = compile_test_plan(&configuration);
        let first = bind_project_build_context(&configuration, project.path())
            .unwrap()
            .unwrap();
        let first_environment =
            prepare_environment(&configuration, &resolved, Some(&first)).unwrap();
        assert!(first.binds(first_environment.image_build_plan().unwrap()));

        fs::write(context.join("Dockerfile"), b"FROM scratch\n# changed\n").unwrap();
        let second = bind_project_build_context(&configuration, project.path())
            .unwrap()
            .unwrap();
        assert!(!second.binds(first_environment.image_build_plan().unwrap()));
    }

    #[test]
    fn project_build_context_rejects_non_project_path_bases() {
        let project = TestDirectory::new();
        let mut value = example_value();
        value["environment"]["image"] = json!({
            "kind": "build",
            "context": {"base": "environment-home", "path": ".devcontainer"},
            "dockerfile": "Dockerfile",
            "platforms": ["linux/amd64", "linux/arm64"],
            "cache": {"mode": "disabled"},
            "secrets": [],
            "ssh": [],
            "resources": {"cpuMilli": 1000, "memoryBytes": 1048576, "processLimit": 64, "storageBytes": 1048576},
            "verification": {"sbom": true, "provenance": true, "vulnerabilityScan": true}
        });
        let configuration = document(&value);
        let error = bind_project_build_context(&configuration, project.path()).unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::BuildFailed);
    }

    #[test]
    fn incomplete_or_duplicate_platform_verification_is_rejected() {
        let artifact = ImageArtifact::from_verified_evidence(
            "registry.example.test/spacesuit/tools",
            Digest::of_text("artifact"),
            Platform::LinuxAmd64,
            "sbom",
            "provenance",
            true,
        )
        .unwrap();
        let error = VerifiedImageSet::for_prebuilt(
            "registry.example.test/spacesuit/tools",
            Digest::of_text("manifest"),
            [artifact.clone(), artifact],
            Digest::of_text("evidence"),
            true,
        )
        .unwrap_err();
        assert_eq!(error.code, EnvironmentErrorCode::ImageUnverified);
    }
}
