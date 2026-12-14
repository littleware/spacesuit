use std::{collections::BTreeSet, net::IpAddr};

use serde_json::{Value, json};

use super::{ConfigurationError, Digest};

const DEFAULT_CPU_MILLI: u64 = 2_000;
const DEFAULT_MEMORY_BYTES: u64 = 4_294_967_296;
const DEFAULT_PROCESS_LIMIT: u64 = 1_024;
const DEFAULT_STORAGE_BYTES: u64 = 21_474_836_480;
pub(super) const GITHUB_APP_ID: &str = "connector_76869538009648d5b282a4bb21c3d157";

pub(crate) fn expand_project_configuration(value: &Value) -> Result<Value, ConfigurationError> {
    let project_id = text(value, "/project/name")?;

    let workspace = expand_workspace(value)?;
    let environment = expand_container(value)?;
    let mut capabilities = json!({
        "enabled": true,
        "engines": expand_engines(value),
    });

    if let Some(host_inputs) = expand_host_inputs(value)? {
        capabilities["hostInputs"] = host_inputs;
    }
    if let Some(credentials) = expand_credentials(value)? {
        capabilities["credentials"] = credentials;
    }
    if let Some(network) = expand_network(value)? {
        capabilities["network"] = network;
    }
    if let Some(devices) = expand_gpu(value) {
        capabilities["devices"] = devices;
    }
    if let Some(radio) = expand_radio(value) {
        capabilities["radio"] = radio;
    }

    let codex_configuration = expand_codex_configuration(value)?;
    let mut codex = json!({
        "personalInstructions": optional_bool(value, "/agents/codex/personal_instructions").unwrap_or(true),
        "autoUpdate": optional_bool(value, "/agents/codex/auto_update").unwrap_or(true),
        "updateIntervalHours": value.pointer("/agents/codex/update_interval_hours").and_then(Value::as_u64).unwrap_or(24),
        "updateIdleSeconds": value.pointer("/agents/codex/update_idle_seconds").and_then(Value::as_u64).unwrap_or(60),
        "updateActivation": optional_text(value, "/agents/codex/update_activation").unwrap_or("between-turns"),
        "configuration": codex_configuration
    });
    if let Some(statusline) = expand_statusline(value, "/agents/codex/statusline") {
        codex["statusline"] = statusline;
    }
    if let Some(commit_attribution) = optional_text(value, "/agents/codex/commit_attribution") {
        codex["commitAttribution"] = json!(commit_attribution);
    }
    let mut expanded = json!({
        "schemaVersion": "1",
        "runtime": optional_text(value, "/runtime").unwrap_or("docker"),
        "project": {"id": project_id},
        "backend": {
            "kind": "docker",
            "target": {"kind": "host-selected"}
        },
        "codex": codex,
        "workspace": workspace,
        "environment": environment,
        "capabilities": capabilities,
        "lifecycle": {
            "compute": "replaceable",
            "workspace": "durable",
            "codexSession": "durable",
            "workspaceStorage": optional_text(value, "/storage/workspace").unwrap_or("container"),
            "codexHomeStorage": optional_text(value, "/storage/codex_home").unwrap_or("container"),
            "credentials": "refreshable",
            "caches": "replaceable",
            "copiedInputs": "replaceable",
            "runtimeOverlay": "replaceable",
            "controllerJournal": "durable"
        },
        "concurrency": {
            "enabled": false,
            "maximumEnvironments": 1,
            "maximumSessions": 1,
            "maximumRuns": 1
        }
    });

    if let Some(kubeconfig) = expand_kubeconfig(value)? {
        expanded["kubeconfig"] = kubeconfig;
    }
    if let Some(spacesuit_context) = expand_spacesuit_context(value) {
        expanded["spacesuitContext"] = spacesuit_context;
    }
    Ok(expanded)
}

fn expand_codex_configuration(value: &Value) -> Result<Value, ConfigurationError> {
    let mut configuration = value
        .pointer("/agents/codex/configuration")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let root = configuration.as_object_mut().ok_or_else(|| {
        ConfigurationError::schema(
            "/agents/codex/configuration",
            "Codex configuration must be an object",
        )
    })?;

    if root.contains_key("commit_attribution") {
        return Err(ConfigurationError::schema(
            "/agents/codex/configuration/commit_attribution",
            "commit_attribution is Spacesuit-owned; use agents.codex.commit_attribution",
        ));
    }

    root.entry("approval_policy")
        .or_insert_with(|| json!("never"));
    root.entry("sandbox_mode")
        .or_insert_with(|| json!("danger-full-access"));
    object_member(root, "features", "/agents/codex/configuration/features")?
        .entry("default_mode_request_user_input")
        .or_insert_with(|| json!(true));

    // Keep Codex's connector available unless the project opts out.
    let apps = object_member(root, "apps", "/agents/codex/configuration/apps")?;
    let github_path = format!("/agents/codex/configuration/apps/{GITHUB_APP_ID}");
    let github = object_member(apps, GITHUB_APP_ID, &github_path)?;
    let enabled = github.entry("enabled").or_insert(Value::Bool(true));
    if !enabled.is_boolean() {
        return Err(ConfigurationError::schema(
            format!("{github_path}/enabled"),
            "GitHub connector enabled must be a boolean",
        ));
    }
    if let Some(selected) = optional_bool(value, "/agents/codex/github_connector") {
        *enabled = Value::Bool(selected);
    }

    for (source, target) in [
        ("/agents/codex/model", "model"),
        ("/agents/codex/reasoning_effort", "model_reasoning_effort"),
        ("/agents/codex/reasoning_summary", "model_reasoning_summary"),
        ("/agents/codex/service_tier", "service_tier"),
    ] {
        if let Some(selected) = value.pointer(source) {
            root.insert(target.to_owned(), selected.clone());
        }
    }

    if let Some(enabled) = value
        .pointer("/agents/codex/multi_agent")
        .and_then(Value::as_bool)
    {
        object_member(root, "features", "/agents/codex/multi_agent")?
            .insert("multi_agent".to_owned(), json!(enabled));
    }

    if let Some(statusline) = value
        .pointer("/agents/codex/statusline")
        .and_then(Value::as_object)
    {
        let enabled = statusline
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if !enabled {
            object_member(root, "tui", "/agents/codex/statusline")?
                .insert("status_line".to_owned(), json!([]));
        } else if let Some(items) = statusline.get("items") {
            object_member(root, "tui", "/agents/codex/statusline")?
                .insert("status_line".to_owned(), items.clone());
        }
    }

    Ok(configuration)
}

fn object_member<'a>(
    root: &'a mut serde_json::Map<String, Value>,
    name: &str,
    pointer: &str,
) -> Result<&'a mut serde_json::Map<String, Value>, ConfigurationError> {
    root.entry(name.to_owned())
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| {
            ConfigurationError::schema(
                pointer,
                format!("typed Codex settings require {name} to be an object"),
            )
        })
}

fn expand_workspace(value: &Value) -> Result<Value, ConfigurationError> {
    match text(value, "/workspace/mode")? {
        "local-only" => Ok(json!({"mode": "local-only"})),
        "remote" => {
            let url = text(value, "/workspace/repository/url")?;
            let remote_kind = if url.starts_with("https://") {
                "https"
            } else if url.starts_with("ssh://") || url.contains('@') {
                "ssh"
            } else {
                return Err(ConfigurationError::schema(
                    "/workspace/repository/url",
                    "repository URL must use HTTPS or SSH",
                ));
            };
            let mut repository = json!({
                "remote": {"kind": remote_kind, "url": url}
            });
            if let Some(host) = repository_host(url)
                && let Some(settings) = value
                    .pointer("/authentication/hosts")
                    .and_then(Value::as_object)
                    .and_then(|hosts| hosts.get(&host))
            {
                let configured = if remote_kind == "ssh" {
                    settings.get("private_key_file").is_some()
                        && settings.get("known_hosts_file").is_some()
                } else {
                    settings.get("token").is_some() || settings.get("github_token").is_some()
                };
                if configured {
                    repository["credential"] = json!({
                        "kind": "credential",
                        "id": format!("workspace-{}", identifier(&host))
                    });
                }
            }
            let mut workspace = json!({
                "mode": "remote",
                "repository": repository,
                "shallow": optional_bool(value, "/workspace/repository/shallow").unwrap_or(true),
                "depth": value.pointer("/workspace/repository/depth").and_then(Value::as_u64).unwrap_or(1),
                "submodules": optional_bool(value, "/workspace/repository/submodules").unwrap_or(false),
                "lfs": optional_bool(value, "/workspace/repository/lfs").unwrap_or(false)
            });
            if let Some(reference) = optional_text(value, "/workspace/repository/ref") {
                let (kind, reference_value) = parse_ref(reference)?;
                workspace["ref"] = json!({"kind": kind, "value": reference_value});
            }
            Ok(workspace)
        }
        _ => Err(ConfigurationError::schema(
            "/workspace/mode",
            "workspace mode is unsupported",
        )),
    }
}

fn expand_container(value: &Value) -> Result<Value, ConfigurationError> {
    let resources = value
        .pointer("/container/resources")
        .map(|resources| resource_limits(Some(resources)));

    let mut runtime = json!({
        "user": "developer"
    });
    if let Some(resources) = resources {
        runtime["resources"] = resources;
    }

    Ok(json!({"runtime": runtime}))
}

fn expand_host_inputs(value: &Value) -> Result<Option<Value>, ConfigurationError> {
    let mut copied = Vec::new();
    let mut generated = Vec::new();
    let mut read_only = Vec::new();
    let mut read_write = Vec::new();
    let mut environment = Vec::new();
    let mut contexts = Vec::new();

    for (index, file) in array(value, "/seed/files").iter().enumerate() {
        let (source, target, same_relative_path) =
            if let Some(path) = file.get("path").and_then(Value::as_str) {
                (host_source(path), Value::Null, true)
            } else {
                (
                    host_source(required_field_text(file, "source", "/seed/files/source")?),
                    environment_target(required_field_text(file, "target", "/seed/files/target")?),
                    false,
                )
            };
        let mut item = json!({
            "id": format!("seed-file-{index}"),
            "source": source,
            "required": file.get("required").and_then(Value::as_bool).unwrap_or(true),
            "permissions": file.get("permissions").and_then(Value::as_str).unwrap_or("0600")
        });
        if same_relative_path {
            item["sameRelativePath"] = Value::Bool(true);
        } else {
            item["target"] = target;
        }
        copied.push(item);

        if let Some(name) = file.get("environment").and_then(Value::as_str) {
            let target_path = file
                .get("target")
                .or_else(|| file.get("path"))
                .and_then(Value::as_str)
                .expect("the project schema requires a seed destination");
            environment.push(json!({
                "id": format!("seed-file-environment-{index}"),
                "source": {"kind": "inline-non-secret", "value": environment_path_text(target_path)},
                "target": name,
                "required": true
            }));
        }
    }

    for (index, file) in array(value, "/seed/generate").iter().enumerate() {
        generated.push(json!({
            "id": format!("generated-file-{index}"),
            "content": required_field_text(file, "content", "/seed/generate/content")?,
            "target": environment_target(required_field_text(file, "target", "/seed/generate/target")?),
            "permissions": file.get("permissions").and_then(Value::as_str).unwrap_or("0644"),
            "substitutions": []
        }));
    }

    if let Some(content) = git_identity_content(value)? {
        generated.push(json!({
            "id": "git-identity",
            "content": content,
            "target": {"base": "environment-home", "path": ".gitconfig"},
            "permissions": "0600",
            "substitutions": []
        }));
    }

    for (access, pointer, destination) in [
        ("read-only", "/mounts/read_only", &mut read_only),
        ("read-write", "/mounts/read_write", &mut read_write),
    ] {
        for (index, mount) in array(value, pointer).iter().enumerate() {
            destination.push(json!({
                "id": format!("mount-{}-{index}", access.replace('-', "")),
                "source": host_source(required_field_text(mount, "source", pointer)?),
                "target": environment_target(required_field_text(mount, "target", pointer)?),
                "required": mount.get("required").and_then(Value::as_bool).unwrap_or(true),
                "access": access
            }));
        }
    }

    if let Some(values) = value
        .pointer("/environment/values")
        .and_then(Value::as_object)
    {
        for (name, configured) in values {
            let source = environment_value_source(configured)?;
            environment.push(json!({
                "id": format!("environment-{}", identifier(name)),
                "source": source,
                "target": name,
                "required": true
            }));
        }
    }

    if optional_bool(value, "/environment/inherit/enabled").unwrap_or(false) {
        let excluded = array(value, "/environment/inherit/exclude")
            .iter()
            .filter_map(Value::as_str)
            .map(|name| name.to_ascii_uppercase())
            .collect::<BTreeSet<_>>();
        let mut occupied = environment
            .iter()
            .filter_map(|item| item.get("target").and_then(Value::as_str))
            .map(|name| name.to_ascii_uppercase())
            .collect::<BTreeSet<_>>();
        for item in array(value, "/environment/contents") {
            if let Some(name) = item.get("variable").and_then(Value::as_str) {
                occupied.insert(name.to_ascii_uppercase());
            }
        }
        for file in array(value, "/seed/files") {
            if let Some(name) = file.get("environment").and_then(Value::as_str) {
                occupied.insert(name.to_ascii_uppercase());
            }
        }
        if value
            .pointer("/authentication/hosts")
            .and_then(Value::as_object)
            .is_some_and(|hosts| !hosts.is_empty())
        {
            occupied.insert("GH_TOKEN".to_owned());
        }
        let mut names = std::env::vars_os()
            .filter_map(|(name, _)| name.into_string().ok())
            .filter(|name| valid_environment_name(name))
            .filter(|name| {
                let key = name.to_ascii_uppercase();
                !excluded.contains(&key) && !occupied.contains(&key)
            })
            .collect::<Vec<_>>();
        names.sort_by_key(|name| name.to_ascii_uppercase());
        names.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
        if !names.is_empty() {
            contexts.push(json!({
                "id": "inherited-environment",
                "kind": "environment",
                "variables": names.into_iter().map(|name| json!({"source": name, "target": name})).collect::<Vec<_>>(),
                "precedence": 0,
                "refresh": "session-start"
            }));
        }
    }
    if let Some(values) = value
        .pointer("/environment/json")
        .and_then(Value::as_object)
    {
        for (name, configured) in values {
            let serialized = serde_json::to_string(configured).map_err(|_| {
                ConfigurationError::schema("/environment/json", "JSON environment value is invalid")
            })?;
            environment.push(json!({
                "id": format!("environment-json-{}", identifier(name)),
                "source": {"kind": "inline-non-secret", "value": serialized},
                "target": name,
                "required": true
            }));
        }
    }

    for (index, folder) in array(value, "/skills/project_folders").iter().enumerate() {
        let folder = folder.as_str().ok_or_else(|| {
            ConfigurationError::schema("/skills/project_folders", "skill folder must be text")
        })?;
        contexts.push(json!({
            "id": format!("project-skills-{index}"),
            "kind": "skills",
            "source": host_source(folder),
            "target": {"base": "environment-home", "path": format!(".codex/skills/project-{index}")},
            "includes": ["**/*"],
            "excludes": [],
            "precedence": 100_000 + index as i64,
            "permissions": "0644",
            "refresh": "recreate"
        }));
    }

    for (index, folder) in array(value, "/skills/host_overlay_folders")
        .iter()
        .enumerate()
    {
        let folder = folder.as_str().ok_or_else(|| {
            ConfigurationError::schema(
                "/skills/host_overlay_folders",
                "host skill folder must be text",
            )
        })?;
        contexts.push(json!({
            "id": format!("host-skills-{index}"),
            "kind": "skills",
            "source": host_source(folder),
            "target": {"base": "environment-home", "path": format!(".codex/skills/host-{index}")},
            "includes": ["**/*"],
            "excludes": [],
            "precedence": 200_000 + index as i64,
            "permissions": "0644",
            "refresh": "recreate"
        }));
    }

    for (index, source) in array(value, "/skills/sources").iter().enumerate() {
        let url = required_field_text(source, "url", "/skills/sources/url")?;
        let reference = required_field_text(source, "ref", "/skills/sources/ref")?;
        let (kind, reference_value) = parse_skill_ref(reference)?;
        let includes = skill_source_includes(source)?;
        let mut context = json!({
            "id": format!("git-skills-{index}"),
            "kind": "git-skills",
            "remoteUrl": url,
            "exactRef": {"kind": kind, "value": reference_value},
            "target": {"base": "environment-home", "path": format!(".codex/skills/source-{index}")},
            "includes": includes,
            "excludes": [],
            "precedence": 300_000 + index as i64,
            "localOverlays": [],
            "authoritySource": "host-owner-configuration-only",
            "cacheMode": "immutable-by-commit-and-content-digest",
            "driftPolicy": "fail-closed",
            "refresh": "recreate"
        });
        if let Some(host) = source.get("authentication_host").and_then(Value::as_str) {
            context["hostFetchAuthentication"] = json!({
                "credential": {"kind": "credential", "id": format!("workspace-{}", identifier(host))},
                "scope": "host-fetch-only"
            });
        }
        contexts.push(context);
    }

    if let Some(hosts) = value
        .pointer("/authentication/hosts")
        .and_then(Value::as_object)
    {
        for (index, (host, settings)) in hosts.iter().enumerate() {
            let Some(private_key) = settings.get("private_key_file").and_then(Value::as_str) else {
                continue;
            };
            let Some(known_hosts) = settings.get("known_hosts_file").and_then(Value::as_str) else {
                continue;
            };
            let (key_directory, key_name) = split_host_file(private_key)?;
            let (known_hosts_directory, known_hosts_name) = split_host_file(known_hosts)?;
            if key_directory != known_hosts_directory || known_hosts_name != "known_hosts" {
                return Err(ConfigurationError::schema(
                    format!("/authentication/hosts/{host}"),
                    "SSH key and known_hosts must share one directory and the host file must be named known_hosts",
                ));
            }
            contexts.push(json!({
                "id": format!("workspace-{}", identifier(host)),
                "kind": "ssh",
                "source": host_source(&key_directory),
                "target": {"base": "environment-home", "path": ".ssh"},
                "includes": [key_name, known_hosts_name],
                "excludes": [],
                "precedence": 400_000 + index as i64,
                "permissions": "0400",
                "refresh": "explicit"
            }));
        }
    }

    if copied.is_empty()
        && generated.is_empty()
        && read_only.is_empty()
        && read_write.is_empty()
        && environment.is_empty()
        && contexts.is_empty()
    {
        return Ok(None);
    }

    let mut result = json!({"enabled": true});
    add_items(&mut result, "copied", copied);
    add_items(&mut result, "generated", generated);
    add_items(&mut result, "liveReadOnly", read_only);
    add_items(&mut result, "liveReadWrite", read_write);
    add_items(&mut result, "environment", environment);
    add_items(&mut result, "contexts", contexts);
    Ok(Some(result))
}

fn expand_credentials(value: &Value) -> Result<Option<Value>, ConfigurationError> {
    let mut secrets = Vec::new();
    let mut authentication = Vec::new();

    if let Some(codex) = value.pointer("/authentication/codex") {
        let mode = codex.get("mode").and_then(Value::as_str).unwrap_or("live");
        let writable = codex.get("access").and_then(Value::as_str) == Some("read-write");
        let source = if let Some(file) = codex.get("file").and_then(Value::as_str) {
            json!({
                "kind": "official-codex-auth-file",
                "path": host_source(file)
            })
        } else {
            json!({"kind": "official-codex-home"})
        };
        let mut entry = json!({
            "id": "codex-owner",
            "mode": mode,
            "source": source,
            "target": {
                "kind": "codex-authentication-file",
                "consumer": "official-codex",
                "permissions": "0600",
                "direction": if writable { "bidirectional" } else { "host-to-environment" }
            }
        });
        if codex.get("follow_symlink") == Some(&Value::Bool(true)) {
            entry["followSymlink"] = Value::Bool(true);
        }
        authentication.push(entry);
    }

    if let Some(hosts) = value
        .pointer("/authentication/hosts")
        .and_then(Value::as_object)
    {
        for (host, settings) in hosts {
            if host_requires_forwarded_token(value, host)
                && let Some(source_value) = settings
                    .get("token")
                    .or_else(|| settings.get("github_token"))
                    .and_then(Value::as_str)
            {
                let id = format!("workspace-{}", identifier(host));
                secrets.push(json!({
                    "id": id,
                    "source": secret_source(source_value),
                    "target": {"channel": "runtime-forward", "consumer": host},
                    "lifetime": "environment",
                    "refresh": "recreate"
                }));
            }
            if let Some(source_value) = settings
                .get("github_token")
                .or_else(|| settings.get("token"))
                .and_then(Value::as_str)
            {
                secrets.push(json!({
                    "id": format!("github-cli-{}", identifier(host)),
                    "source": secret_source(source_value),
                    "target": {"channel": "runtime-secret-environment", "name": "GH_TOKEN"},
                    "lifetime": "environment",
                    "refresh": "recreate"
                }));
            }
        }
    }

    for (index, item) in array(value, "/environment/contents").iter().enumerate() {
        secrets.push(json!({
            "id": format!("environment-content-{index}"),
            "source": {
                "kind": "host-file",
                "path": host_source(required_field_text(item, "source", "/environment/contents/source")?)
            },
            "target": {
                "channel": "runtime-secret-environment",
                "name": required_field_text(item, "variable", "/environment/contents/variable")?
            },
            "lifetime": "environment",
            "refresh": "recreate"
        }));
    }

    if secrets.is_empty() && authentication.is_empty() {
        return Ok(None);
    }
    let mut result = json!({"enabled": true});
    add_items(&mut result, "secrets", secrets);
    add_items(&mut result, "authentication", authentication);
    Ok(Some(result))
}

fn host_requires_forwarded_token(value: &Value, host: &str) -> bool {
    let workspace_uses_host = value
        .pointer("/workspace/repository/url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("https://"))
        .and_then(repository_host)
        .is_some_and(|authority| authority.eq_ignore_ascii_case(host));
    let skill_source_uses_host = array(value, "/skills/sources").iter().any(|source| {
        source
            .get("authentication_host")
            .and_then(Value::as_str)
            .is_some_and(|authority| authority.eq_ignore_ascii_case(host))
            && source
                .get("url")
                .and_then(Value::as_str)
                .is_some_and(|url| url.starts_with("https://"))
    });
    workspace_uses_host || skill_source_uses_host
}

fn expand_network(value: &Value) -> Result<Option<Value>, ConfigurationError> {
    let Some(network) = value.get("network") else {
        return Ok(None);
    };
    if network
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("default-allow")
        == "default-allow"
    {
        return Ok(Some(json!({
            "enabled": true,
            "mode": "default-allow",
            "dns": {"enabled": true, "servers": []},
            "egress": {"enabled": true, "default": "allow", "routes": []},
            "ingress": {"enabled": false, "publications": []}
        })));
    }

    let mut routes = Vec::new();
    for (index, route) in network
        .get("egress")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        routes.push(json!({
            "id": format!("egress-{index}"),
            "destination": network_destination(required_field_text(route, "destination", "/network/egress/destination")?)?,
            "protocols": route.get("protocols").cloned().unwrap_or_else(|| json!(["tcp"])),
            "ports": route.get("ports").cloned().unwrap_or_else(|| json!([]))
        }));
    }
    let dns_servers = network
        .get("dns_servers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|value| {
            let text = value.as_str().ok_or_else(|| {
                ConfigurationError::schema(
                    "/network/dns_servers",
                    "DNS server must be an IP address",
                )
            })?;
            ip_address(text)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut publications = Vec::new();
    for (index, publication) in network
        .get("ingress")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let public = publication
            .get("public")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let address = publication
            .get("host_address")
            .and_then(Value::as_str)
            .unwrap_or(if public { "0.0.0.0" } else { "127.0.0.1" });
        let mut item = json!({
            "id": format!("ingress-{index}"),
            "service": format!("project-service-{index}"),
            "protocol": publication.get("protocol").and_then(Value::as_str).unwrap_or("tcp"),
            "environmentPort": publication.get("container_port").cloned().unwrap_or(Value::Null),
            "hostAddress": ip_address(address)?,
            "bindScope": if public { "non-loopback" } else { "loopback" },
            "publicAcknowledged": public
        });
        if let Some(host_port) = publication.get("host_port") {
            item["hostPort"] = host_port.clone();
        }
        publications.push(item);
    }
    Ok(Some(json!({
        "enabled": true,
        "mode": "default-deny",
        "dns": {"enabled": !dns_servers.is_empty(), "servers": dns_servers},
        "egress": {"enabled": true, "default": "deny", "routes": routes},
        "ingress": {"enabled": !publications.is_empty(), "publications": publications}
    })))
}

fn expand_engines(value: &Value) -> Value {
    let host_access = optional_text(value, "/container/engine/host").unwrap_or("raw");
    let host = if host_access == "raw" {
        json!({"access": "raw", "endpoint": {"kind": "selected-backend"}})
    } else {
        json!({"access": "deny"})
    };
    let private = if optional_bool(value, "/container/engine/private/enabled").unwrap_or(false) {
        json!({
            "access": "allow",
            "durability": optional_text(value, "/container/engine/private/durability").unwrap_or("replaceable"),
            "resources": resource_limits(value.pointer("/container/engine/private/resources"))
        })
    } else {
        json!({"access": "deny", "durability": "not-applicable"})
    };
    json!({"enabled": true, "host": host, "private": private})
}

fn expand_gpu(value: &Value) -> Option<Value> {
    let gpu = value.pointer("/container/gpu")?;
    if gpu.get("access").and_then(Value::as_str).unwrap_or("allow") == "deny"
        || gpu.get("vendor").is_none()
        || gpu.get("devices").is_none()
    {
        return Some(json!({
            "enabled": false,
            "items": [],
            "gpus": {"enabled": false, "grants": []}
        }));
    }
    let selection = if gpu.get("devices").and_then(Value::as_str) == Some("all") {
        json!({"mode": "all"})
    } else {
        json!({"mode": "specific", "deviceIds": gpu.get("devices").cloned().unwrap_or_else(|| json!([]))})
    };
    Some(json!({
        "enabled": true,
        "items": [],
        "gpus": {
            "enabled": true,
            "grants": [{
                "id": "project-gpu",
                "vendor": gpu.get("vendor").cloned().unwrap_or(Value::Null),
                "selection": selection,
                "functions": gpu.get("functions").cloned().unwrap_or_else(|| json!(["compute", "utility"]))
            }]
        }
    }))
}

fn expand_radio(value: &Value) -> Option<Value> {
    let radio = value.get("radio")?;
    let enabled = radio
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !enabled {
        return Some(json!({"enabled": false}));
    }
    let mut slack = json!({
        "appToken": radio.pointer("/slack/app_token").cloned().unwrap_or(Value::Null),
        "botToken": radio.pointer("/slack/bot_token").cloned().unwrap_or(Value::Null)
    });
    if let Some(name) = radio.pointer("/slack/channel_name") {
        slack["channelName"] = name.clone();
    }
    if let Some(owner) = radio.pointer("/slack/owner_user_id") {
        slack["ownerUserId"] = owner.clone();
    }
    if let Some(statusline) = expand_statusline(value, "/radio/slack/statusline") {
        slack["statusline"] = statusline;
    }
    let mut expanded = json!({
        "enabled": true,
        "slack": slack
    });
    if let Some(collaboration) = radio.get("collaboration") {
        expanded["collaboration"] = collaboration.clone();
    }
    Some(expanded)
}

fn expand_statusline(value: &Value, pointer: &str) -> Option<Value> {
    let statusline = value.pointer(pointer)?.as_object()?;
    let mut expanded = json!({
        "enabled": statusline
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    });
    if let Some(items) = statusline.get("items") {
        expanded["items"] = items.clone();
    }
    Some(expanded)
}

fn expand_spacesuit_context(value: &Value) -> Option<Value> {
    let injection = value.pointer("/spacesuit_context/injection")?;
    let enabled = injection
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let sources = injection
        .get("files")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .enumerate()
                .filter_map(|(index, source)| {
                    source.as_str().map(|source| {
                        json!({
                            "id": format!("spacesuit-context-{index}"),
                            "source": host_source(source)
                        })
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some(json!({
        "injection": {
            "enabled": enabled,
            "sources": sources
        }
    }))
}

fn expand_kubeconfig(value: &Value) -> Result<Option<Value>, ConfigurationError> {
    let Some(kubeconfig) = value.get("kubeconfig") else {
        return Ok(None);
    };
    let mut result = json!({
        "seed": {"enabled": false}
    });
    if let Some(context) = kubeconfig.get("context") {
        result["context"] = context.clone();
    }
    if let Some(seed) = kubeconfig.get("seed") {
        let mut expanded = json!({
            "enabled": seed.get("enabled").and_then(Value::as_bool).unwrap_or(false)
        });
        if let Some(mode) = seed.get("mode") {
            expanded["mode"] = mode.clone();
        }
        if let Some(source) = seed.get("source").and_then(Value::as_str) {
            expanded["source"] = host_source(source);
        }
        if let Some(target) = seed.get("target").and_then(Value::as_str) {
            expanded["target"] = environment_target(target);
        }
        result["seed"] = expanded;
    }
    if let Some(rewrite) = kubeconfig.get("rewrite_loopback") {
        let mut expanded = json!({
            "enabled": rewrite.get("enabled").and_then(Value::as_bool).unwrap_or(false)
        });
        if let Some(host) = rewrite.get("host") {
            expanded["host"] = host.clone();
        }
        if let Some(name) = rewrite.get("tls_server_name") {
            expanded["tlsServerName"] = name.clone();
        }
        result["rewriteLoopback"] = expanded;
    }
    Ok(Some(result))
}

fn resource_limits(value: Option<&Value>) -> Value {
    json!({
        "cpuMilli": value.and_then(|v| v.get("cpu_milli")).and_then(Value::as_u64).unwrap_or(DEFAULT_CPU_MILLI),
        "memoryBytes": value.and_then(|v| v.get("memory_bytes")).and_then(Value::as_u64).unwrap_or(DEFAULT_MEMORY_BYTES),
        "processLimit": value.and_then(|v| v.get("process_limit")).and_then(Value::as_u64).unwrap_or(DEFAULT_PROCESS_LIMIT),
        "storageBytes": value.and_then(|v| v.get("storage_bytes")).and_then(Value::as_u64).unwrap_or(DEFAULT_STORAGE_BYTES)
    })
}

fn environment_value_source(value: &Value) -> Result<Value, ConfigurationError> {
    let text = match value {
        Value::String(value) => value.clone(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        _ => {
            return Err(ConfigurationError::schema(
                "/environment/values",
                "environment value must be a string, number, or boolean",
            ));
        }
    };
    if let Some(name) = interpolation_name(&text) {
        Ok(json!({"kind": "host-environment", "name": name}))
    } else {
        Ok(json!({"kind": "inline-non-secret", "value": text}))
    }
}

fn git_identity_content(value: &Value) -> Result<Option<String>, ConfigurationError> {
    let Some(user) = value.pointer("/git/user").and_then(Value::as_object) else {
        return Ok(None);
    };
    if user.is_empty() {
        return Ok(None);
    }
    let mut content = String::from("[user]\n");
    for (field, key) in [
        ("name", "name"),
        ("email", "email"),
        ("signing_key", "signingkey"),
    ] {
        if let Some(value) = user.get(field).and_then(Value::as_str) {
            content.push_str(&format!("\t{key} = \"{}\"\n", git_config_value(value)?));
        }
    }
    if let Some(signing_key) = user.get("signing_key").and_then(Value::as_str) {
        content.push_str("[commit]\n\tgpgsign = true\n");
        if signing_key.ends_with(".pub") || signing_key.starts_with("ssh-") {
            content.push_str("[gpg]\n\tformat = ssh\n");
        }
    }
    Ok(Some(content))
}

fn git_config_value(value: &str) -> Result<String, ConfigurationError> {
    if value.contains(['\0', '\r', '\n']) {
        return Err(ConfigurationError::schema(
            "/git/user",
            "Git identity values must be one line",
        ));
    }
    Ok(value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn secret_source(value: &str) -> Value {
    if let Some(name) = value
        .strip_prefix("env://")
        .or_else(|| interpolation_name(value))
    {
        json!({"kind": "host-environment", "name": name})
    } else if value.starts_with("op://") {
        json!({"kind": "configured-manager", "managerId": "one-password-cli", "entryId": value})
    } else {
        json!({
            "kind": "configured-manager",
            "managerId": "spacesuit-configuration",
            "entryId": Digest::of_bytes(value.as_bytes()).as_str()
        })
    }
}

fn interpolation_name(value: &str) -> Option<&str> {
    value
        .strip_prefix("${")
        .and_then(|value| value.strip_suffix('}'))
        .filter(|value| {
            let mut bytes = value.bytes();
            matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
                && bytes.all(|byte| matches!(byte, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_'))
        })
}

fn valid_environment_name(value: &str) -> bool {
    let mut bytes = value.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        && bytes.all(|byte| matches!(byte, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

fn host_source(path: &str) -> Value {
    if let Some(path) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        json!({"base": "host-home", "path": path.replace('\\', "/")})
    } else if path.starts_with('/')
        || path.as_bytes().get(1) == Some(&b':')
        || path.starts_with("\\\\")
    {
        json!({"base": "absolute", "path": path})
    } else {
        json!({"base": "project", "path": path.replace('\\', "/")})
    }
}

fn environment_target(path: &str) -> Value {
    if let Some(path) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        json!({"base": "environment-home", "path": path.replace('\\', "/")})
    } else if path.starts_with('/') {
        json!({"base": "absolute", "path": path})
    } else {
        json!({"base": "workspace", "path": path.replace('\\', "/")})
    }
}

fn environment_path_text(path: &str) -> String {
    if let Some(path) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        format!("/home/developer/{}", path.replace('\\', "/"))
    } else if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/workspace/{}", path.replace('\\', "/"))
    }
}

fn network_destination(value: &str) -> Result<Value, ConfigurationError> {
    if let Some(value) = value.strip_prefix("host-service:") {
        return Ok(json!({"kind": "host-service", "value": value}));
    }
    if let Some(value) = value.strip_prefix("provider-endpoint:") {
        return Ok(json!({"kind": "provider-endpoint", "value": value}));
    }
    if let Some((address, prefix)) = value.split_once('/') {
        let address: IpAddr = address.parse().map_err(|_| {
            ConfigurationError::schema("/network/egress/destination", "CIDR address is invalid")
        })?;
        let prefix: u8 = prefix.parse().map_err(|_| {
            ConfigurationError::schema("/network/egress/destination", "CIDR prefix is invalid")
        })?;
        return Ok(json!({
            "kind": "cidr",
            "network": {
                "family": if address.is_ipv4() { "ipv4" } else { "ipv6" },
                "address": address.to_string(),
                "prefixLength": prefix
            }
        }));
    }
    if value.parse::<IpAddr>().is_ok() {
        return Ok(json!({"kind": "ip", "address": ip_address(value)?}));
    }
    Ok(json!({"kind": "dns-name", "value": value}))
}

fn ip_address(value: &str) -> Result<Value, ConfigurationError> {
    let address: IpAddr = value.parse().map_err(|_| {
        ConfigurationError::schema("/network", "network address is not a valid IP address")
    })?;
    Ok(json!({
        "family": if address.is_ipv4() { "ipv4" } else { "ipv6" },
        "address": address.to_string()
    }))
}

fn repository_host(url: &str) -> Option<String> {
    if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("ssh://"))
    {
        return rest
            .split('/')
            .next()
            .and_then(|authority| authority.rsplit('@').next())
            .map(|authority| authority.split(':').next().unwrap_or(authority).to_owned());
    }
    url.split_once('@')
        .and_then(|(_, host_and_path)| host_and_path.split_once(':'))
        .map(|(host, _)| host.to_owned())
}

fn split_host_file(value: &str) -> Result<(String, String), ConfigurationError> {
    let normalized = value.replace('\\', "/");
    let (directory, name) = normalized.rsplit_once('/').ok_or_else(|| {
        ConfigurationError::schema(
            "/authentication/hosts",
            "SSH file paths must include their directory",
        )
    })?;
    if directory.is_empty() || name.is_empty() {
        return Err(ConfigurationError::schema(
            "/authentication/hosts",
            "SSH file paths must name one file inside a directory",
        ));
    }
    Ok((directory.to_owned(), name.to_owned()))
}

fn parse_skill_ref(value: &str) -> Result<(&str, &str), ConfigurationError> {
    let (kind, value) = value.split_once(':').ok_or_else(|| {
        ConfigurationError::schema("/skills/sources/ref", "skill reference must be kind:value")
    })?;
    if !matches!(kind, "branch" | "tag" | "commit") || value.is_empty() {
        return Err(ConfigurationError::schema(
            "/skills/sources/ref",
            "skill reference must be a non-empty branch, tag, or commit",
        ));
    }
    Ok((kind, value))
}

fn skill_source_includes(source: &Value) -> Result<Vec<String>, ConfigurationError> {
    if let Some(includes) = source.get("include").and_then(Value::as_array) {
        return includes
            .iter()
            .map(|value| {
                value.as_str().map(str::to_owned).ok_or_else(|| {
                    ConfigurationError::schema(
                        "/skills/sources/include",
                        "skill include selector must be text",
                    )
                })
            })
            .collect();
    }
    if let Some(collections) = source.get("collections").and_then(Value::as_array) {
        return collections
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(|value| format!("{value}/**"))
                    .ok_or_else(|| {
                        ConfigurationError::schema(
                            "/skills/sources/collections",
                            "skill collection must be text",
                        )
                    })
            })
            .collect();
    }
    Ok(vec!["**/*".to_owned()])
}

fn parse_ref(value: &str) -> Result<(&str, &str), ConfigurationError> {
    let (kind, value) = value.split_once(':').ok_or_else(|| {
        ConfigurationError::schema("/workspace/repository/ref", "reference must be kind:value")
    })?;
    let kind = match kind {
        "branch" | "tag" | "commit" | "remote-ref" => kind,
        "pull-request" | "pr" => "pull-request",
        _ => {
            return Err(ConfigurationError::schema(
                "/workspace/repository/ref",
                "reference kind is unsupported",
            ));
        }
    };
    if value.is_empty() {
        return Err(ConfigurationError::schema(
            "/workspace/repository/ref",
            "reference value is empty",
        ));
    }
    Ok((kind, value))
}

fn add_items(parent: &mut Value, name: &str, items: Vec<Value>) {
    if !items.is_empty() {
        parent[name] = json!({"enabled": true, "items": items});
    }
}

pub(super) fn identifier(value: &str) -> String {
    let mut result = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    while result.contains("--") {
        result = result.replace("--", "-");
    }
    result.trim_matches('-').to_owned()
}

fn array<'a>(value: &'a Value, pointer: &str) -> &'a [Value] {
    value
        .pointer(pointer)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn text<'a>(value: &'a Value, pointer: &str) -> Result<&'a str, ConfigurationError> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .ok_or_else(|| ConfigurationError::schema(pointer, "required text setting is absent"))
}

fn optional_text<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer).and_then(Value::as_str)
}

fn optional_bool(value: &Value, pointer: &str) -> Option<bool> {
    value.pointer(pointer).and_then(Value::as_bool)
}

fn required_field_text<'a>(
    value: &'a Value,
    field: &str,
    pointer: &str,
) -> Result<&'a str, ConfigurationError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| ConfigurationError::schema(pointer, "required text setting is absent"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::{
        ConfigurationDocument, ConfiguredSecretValue, GpuFunctionConfiguration,
        GpuSelectionConfiguration, GpuVendorConfiguration, ProjectConfigurationOverrides,
    };

    const MINIMAL_PROJECT: &str = r#"
schema_version: "1"
project:
  name: example-project
workspace:
  mode: remote
  repository:
    url: git@github.com:example/example-project.git
    ref: branch:main
container:
  engine:
    host: raw
agents:
  codex:
    configuration:
      approval_policy: never
      sandbox_mode: danger-full-access
network:
  mode: default-allow
radio:
  enabled: true
  slack:
    app_token: env://SPACESUIT_SLACK_APP_TOKEN
    bot_token: op://Private/Spacesuit/bot-token
"#;

    #[test]
    fn personal_instructions() {
        // TC-ACC-PROJECTIONS-001: public default and opt-out reach exact copy claims.
        for setting in [None, Some(true), Some(false)] {
            let mut value: serde_json::Value = serde_yaml_ng::from_str(MINIMAL_PROJECT).unwrap();
            if let Some(setting) = setting {
                value["agents"]["codex"]["personal_instructions"] = setting.into();
            }
            let document =
                ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
                    .unwrap();
            let mut claims = crate::projections::projection_target_claims(&document).unwrap();
            claims.retain(|claim| claim.normalized_target.contains("/.codex/AGENTS"));
            assert_eq!(claims.len(), if setting == Some(false) { 0 } else { 2 });
        }
    }

    #[test]
    fn project_examples_enable_github_connector_without_a_cli_token() {
        for example in [
            ".devcontainer/spacesuit.example.yaml",
            "docs/examples/spacesuit.minimal.yaml",
        ] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(example);
            let document =
                ConfigurationDocument::from_yaml_bytes(&fs::read(path).unwrap()).unwrap();
            assert_eq!(document.github_connector_enabled(), Some(true), "{example}");
            let secrets = document
                .resolved_value()
                .pointer("/capabilities/credentials/secrets/items")
                .and_then(serde_json::Value::as_array);
            assert!(
                secrets.is_none_or(|items| items.iter().all(|secret| {
                    secret
                        .pointer("/target/name")
                        .and_then(serde_json::Value::as_str)
                        != Some("GH_TOKEN")
                })),
                "{example}"
            );
        }
    }

    #[test]
    fn public_project_document_expands_into_the_typed_runtime_contract() {
        let document = ConfigurationDocument::from_yaml_bytes(MINIMAL_PROJECT.as_bytes()).unwrap();

        assert_eq!(document.schema_version(), "1");
        assert_eq!(document.project_id(), "example-project");
        assert!(document.workspace_is_remote());
        assert_eq!(
            document
                .resolved_value()
                .pointer("/workspace/shallow")
                .and_then(serde_json::Value::as_bool),
            Some(true)
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/workspace/depth")
                .and_then(serde_json::Value::as_u64),
            Some(1)
        );
        assert!(!document.network_control_enabled());
        assert_eq!(
            document
                .resolved_value()
                .pointer("/capabilities/network/mode")
                .and_then(serde_json::Value::as_str),
            Some("default-allow")
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/capabilities/network/egress/default")
                .and_then(serde_json::Value::as_str),
            Some("allow")
        );
        assert_eq!(document.host_engine_access(), "raw");
        assert_eq!(
            document
                .resolved_value()
                .pointer("/environment/runtime/user")
                .and_then(serde_json::Value::as_str),
            Some("developer")
        );
        assert_eq!(
            document
                .codex_configuration()
                .and_then(|configuration| configuration["approval_policy"].as_str()),
            Some("never")
        );
        assert_eq!(
            document.radio_slack_credentials().unwrap().app_token,
            ConfiguredSecretValue::Environment("SPACESUIT_SLACK_APP_TOKEN".to_owned())
        );

        let canonical = String::from_utf8(document.canonical_bytes().unwrap()).unwrap();
        assert!(canonical.contains("schema_version"));
        assert!(!canonical.contains("SPACESUIT_SLACK_APP_TOKEN"));
        assert!(!canonical.contains("componentPlans"));
    }

    #[test]
    fn runtime_name_is_preserved_in_expansion_and_configuration_identity() {
        let source =
            "schema_version: '1'\nproject: {name: selection}\nworkspace: {mode: local-only}\n";
        let default = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        assert_eq!(default.runtime_name(), "docker");
        assert_eq!(default.resolved_value()["runtime"], "docker");
        let selected = ConfigurationDocument::from_yaml_bytes(
            format!("{source}runtime: team-cluster\n").as_bytes(),
        )
        .unwrap();
        assert_eq!(selected.runtime_name(), "team-cluster");
        assert_eq!(selected.resolved_value()["runtime"], "team-cluster");
        assert_ne!(
            default.configuration_digest(),
            selected.configuration_digest()
        );
        assert!(
            ConfigurationDocument::from_yaml_bytes(
                format!("{source}runtime: '../outside'\n").as_bytes(),
            )
            .is_err()
        );
    }

    #[test]
    fn container_runtime_settings_are_optional() {
        let source = r#"
schema_version: "1"
project:
  name: defaults
workspace:
  mode: local-only
"#;
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        assert_eq!(
            document
                .resolved_value()
                .pointer("/environment/runtime/user")
                .and_then(serde_json::Value::as_str),
            Some("developer")
        );
        assert!(
            document
                .resolved_value()
                .pointer("/environment/runtime/resources")
                .is_none()
        );
        assert!(!document.compose_build_enabled());
    }

    #[test]
    fn radio_owner_identity_expands_from_the_actual_project_without_selection() {
        let source = MINIMAL_PROJECT.replace(
            "    app_token:",
            "    owner_user_id: UOWNER\n    app_token:",
        );
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        assert_eq!(document.project_id(), "example-project");
        assert_eq!(
            document
                .radio_slack_credentials()
                .unwrap()
                .owner_user_id
                .as_deref(),
            Some("UOWNER")
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/capabilities/radio/slack/ownerUserId")
                .and_then(serde_json::Value::as_str),
            Some("UOWNER")
        );
        for invalid in ["owner@example.com", "owner with spaces", "../owner"] {
            assert!(
                ConfigurationDocument::from_yaml_bytes(
                    source.replace("UOWNER", invalid).as_bytes()
                )
                .is_err()
            );
        }
        assert!(
            ConfigurationDocument::from_yaml_bytes(MINIMAL_PROJECT.as_bytes())
                .unwrap()
                .radio_slack_credentials()
                .unwrap()
                .owner_user_id
                .is_none()
        );
    }

    // TC-CON-RADIO-004 / TC-SEC-RADIO-005: opt-in, parent suppression and closed permissions.
    #[test]
    fn collaboration_configuration_is_explicit_bounded_and_suppressed_by_radio() {
        let default = ConfigurationDocument::from_yaml_bytes(MINIMAL_PROJECT.as_bytes()).unwrap();
        assert!(!default.collaboration().enabled);
        let source = MINIMAL_PROJECT.replace("radio:\n  enabled: true", "radio:\n  enabled: true\n  collaboration:\n    enabled: true\n    instructions: Discuss the current project only.");
        let enabled = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        assert!(enabled.collaboration().enabled);
        assert_eq!(
            enabled.collaboration().instructions,
            "Discuss the current project only."
        );
        assert_ne!(
            enabled.configuration_digest(),
            default.configuration_digest()
        );
        let value: serde_json::Value = serde_yaml_ng::from_str(&source).unwrap();
        let mut disabled = value.clone();
        disabled["radio"]["enabled"] = serde_json::json!(false);
        disabled["radio"].as_object_mut().unwrap().remove("slack");
        let disabled =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&disabled).unwrap())
                .unwrap();
        assert!(!disabled.collaboration().enabled);
        let mut unknown = value.clone();
        unknown["radio"]["collaboration"]["cross_project"] = serde_json::json!(true);
        assert!(
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&unknown).unwrap()).is_err()
        );
        let mut oversized = value;
        oversized["radio"]["collaboration"]["instructions"] = serde_json::json!("é".repeat(2049));
        assert!(
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&oversized).unwrap())
                .is_err()
        );
    }

    // TC-ACC-RADIO-003: authored display names survive the closed configuration boundary.
    #[test]
    fn radio_channel_name_expands_without_changing_project_identity() {
        let source = MINIMAL_PROJECT.replace(
            "    app_token:",
            "    channel_name: Project Spacesuit & QA\n    app_token:",
        );
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        assert_eq!(document.project_id(), "example-project");
        assert_eq!(
            document
                .radio_slack_credentials()
                .unwrap()
                .channel_name
                .as_deref(),
            Some("Project Spacesuit & QA")
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/capabilities/radio/slack/channelName")
                .and_then(serde_json::Value::as_str),
            Some("Project Spacesuit & QA")
        );
        assert!(
            ConfigurationDocument::from_yaml_bytes(MINIMAL_PROJECT.as_bytes())
                .unwrap()
                .radio_slack_credentials()
                .unwrap()
                .channel_name
                .is_none()
        );
        for invalid in ["\"\"".to_owned(), "42".to_owned(), "a".repeat(257)] {
            assert!(
                ConfigurationDocument::from_yaml_bytes(
                    source
                        .replace("Project Spacesuit & QA", &invalid)
                        .as_bytes()
                )
                .is_err()
            );
        }
    }

    #[test]
    fn compose_build_is_an_explicit_public_launch_preference() {
        let source = r#"
schema_version: "1"
project:
  name: compose-build
workspace:
  mode: local-only
container:
  compose_build: true
"#;
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        assert!(document.compose_build_enabled());
        assert_eq!(document.project_id(), "compose-build");
    }

    /// TC-CON-CONFIGURATION-POLICY-001: omitted project settings use Codex defaults.
    #[test]
    fn codex_defaults_apply_through_optional_project_objects() {
        for agents in [
            "",
            "agents: {}",
            "agents:\n  codex: {}",
            "agents:\n  codex:\n    configuration: {}",
            "agents:\n  codex:\n    model: gpt-test",
        ] {
            let source = format!(
                "schema_version: '1'\nproject: {{name: defaults}}\nworkspace: {{mode: local-only}}\n{agents}\n"
            );
            let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
            let configuration = document.codex_configuration().unwrap();

            assert_eq!(configuration["approval_policy"], "never", "{agents}");
            assert_eq!(
                configuration["apps"][super::GITHUB_APP_ID]["enabled"],
                true,
                "{agents}"
            );
            assert_eq!(
                configuration["sandbox_mode"], "danger-full-access",
                "{agents}"
            );
            assert_eq!(
                configuration["features"]["default_mode_request_user_input"],
                true
            );
        }
    }

    /// TC-CON-CONFIGURATION-POLICY-001: the typed choice overrides only GitHub's enabled flag.
    #[test]
    fn github_connector_preserves_explicit_app_and_tool_settings() {
        use serde_json::json;

        for (typed, raw, expected) in [
            (None, None, true),
            (None, Some(true), true),
            (None, Some(false), false),
            (Some(false), Some(true), false),
            (Some(true), Some(false), true),
        ] {
            let mut apps = json!({
                "_default": {"enabled": true},
                "other": {"enabled": false},
                (super::GITHUB_APP_ID): {"tools": {"example": {"enabled": false}}}
            });
            if let Some(enabled) = raw {
                apps[super::GITHUB_APP_ID]["enabled"] = json!(enabled);
            }
            let mut source = json!({"agents": {"codex": {"configuration": {"apps": apps}}}});
            if let Some(enabled) = typed {
                source["agents"]["codex"]["github_connector"] = json!(enabled);
            }
            let expanded = super::expand_codex_configuration(&source).unwrap();
            apps[super::GITHUB_APP_ID]["enabled"] = json!(expected);
            assert_eq!(expanded["apps"], apps);
        }
    }

    /// TC-CON-CONFIGURATION-POLICY-001: verify the actual Codex setting in the managed file.
    #[test]
    fn github_connector_choice_reaches_codex_toml() {
        use crate::projections::{
            compile_projection_manifest, prepare_projection_set, projection_target_claims,
        };

        for (setting, expected) in [
            ("", true),
            ("github_connector: false", false),
            ("github_connector: true", true),
        ] {
            let source = format!(
                "schema_version: '1'\nproject: {{name: github}}\nworkspace: {{mode: local-only}}\n\
                 agents:\n  codex:\n    personal_instructions: false\n    {setting}\n"
            );
            let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
            let claims = projection_target_claims(&document).unwrap();
            let plan = super::super::compile_test_plan_with_claims(&document, &claims);
            let manifest = compile_projection_manifest(&document, &plan).unwrap();
            let prepared =
                prepare_projection_set(manifest, &std::env::current_dir().unwrap()).unwrap();
            let file = prepared
                .files
                .iter()
                .find(|file| file.target_path().ends_with("/.codex/config.toml"))
                .unwrap();
            file.content.expose(|bytes| {
                let toml = std::str::from_utf8(bytes).unwrap();
                assert!(toml.contains(&format!(
                    "[apps.connector_76869538009648d5b282a4bb21c3d157]\nenabled = {expected}\n"
                )));
            });
        }
    }

    /// TC-CON-CONFIGURATION-POLICY-001: reject malformed controls before provider access.
    #[test]
    fn github_connector_rejects_invalid_selections() {
        use serde_json::json;

        for codex in [
            json!({"github_connector": "true"}),
            json!({"configuration": {"apps": false}}),
            json!({"configuration": {"apps": {(super::GITHUB_APP_ID): false}}}),
            json!({"configuration": {"apps": {(super::GITHUB_APP_ID): {"enabled": 1}}}}),
        ] {
            let source = json!({
                "schema_version": "1",
                "project": {"name": "github"},
                "workspace": {"mode": "local-only"},
                "agents": {"codex": codex}
            });
            let err = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&source).unwrap())
                .unwrap_err();
            assert_eq!(err.code.as_str(), "CFG_SCHEMA_INVALID", "{codex}");
        }
    }

    /// TC-CON-CONFIGURATION-POLICY-001: each explicit permission overrides its default.
    #[test]
    fn codex_permission_defaults_preserve_independent_project_overrides() {
        for (settings, approval_policy, sandbox_mode) in [
            (
                "approval_policy: on-request",
                "on-request",
                "danger-full-access",
            ),
            ("sandbox_mode: workspace-write", "never", "workspace-write"),
            (
                "approval_policy: untrusted, sandbox_mode: read-only",
                "untrusted",
                "read-only",
            ),
        ] {
            let source = format!(
                "schema_version: '1'\nproject: {{name: overrides}}\nworkspace: {{mode: local-only}}\n\
                 agents:\n  codex:\n    configuration: {{{settings}, notify: [notify-owner], features: {{multi_agent: true}}}}\n"
            );
            let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
            let configuration = document.codex_configuration().unwrap();

            assert_eq!(
                configuration["approval_policy"], approval_policy,
                "{settings}"
            );
            assert_eq!(configuration["sandbox_mode"], sandbox_mode, "{settings}");
            assert_eq!(configuration["notify"], serde_json::json!(["notify-owner"]));
            assert_eq!(
                configuration["features"],
                serde_json::json!({"multi_agent": true, "default_mode_request_user_input": true})
            );
        }
    }

    #[test]
    fn codex_question_default_preserves_explicit_disable_and_rejects_nonobject_features() {
        let mut source: serde_json::Value = serde_json::json!({
            "agents": {"codex": {"configuration": {
                "features": {"default_mode_request_user_input": false, "multi_agent": true}
            }}}
        });
        let expanded = super::expand_codex_configuration(&source).unwrap();
        assert_eq!(
            expanded["features"]["default_mode_request_user_input"],
            false
        );
        assert_eq!(expanded["features"]["multi_agent"], true);
        source["agents"]["codex"]["configuration"]["features"] = serde_json::json!(false);
        assert!(super::expand_codex_configuration(&source).is_err());
    }

    #[test]
    fn codex_update_policy_preserves_explicit_disable_and_bounds_cadence() {
        let defaults = ConfigurationDocument::from_yaml_bytes(MINIMAL_PROJECT.as_bytes()).unwrap();
        assert!(defaults.codex_auto_update_enabled());
        assert_eq!(defaults.codex_update_interval_hours(), 24);
        assert_eq!(defaults.codex_update_idle_seconds(), 60);
        assert!(!defaults.codex_update_on_start());
        for hours in [1, 168] {
            let source = MINIMAL_PROJECT.replace("  codex:\n", &format!("  codex:\n    auto_update: false\n    update_interval_hours: {hours}\n    update_idle_seconds: 120\n    update_activation: on-start\n"));
            let configured = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
            assert!(!configured.codex_auto_update_enabled());
            assert_eq!(configured.codex_update_interval_hours(), hours);
            assert_eq!(configured.codex_update_idle_seconds(), 120);
            assert!(configured.codex_update_on_start());
            assert!(
                configured
                    .codex_configuration()
                    .unwrap()
                    .get("update_activation")
                    .is_none()
            );
        }
        for setting in [
            "update_interval_hours: 0",
            "update_interval_hours: 169",
            "update_idle_seconds: 0",
            "update_idle_seconds: 86401",
            "update_idle_seconds: 1.5",
            "update_activation: immediate",
        ] {
            let source =
                MINIMAL_PROJECT.replace("  codex:\n", &format!("  codex:\n    {setting}\n"));
            assert!(ConfigurationDocument::from_yaml_bytes(source.as_bytes()).is_err());
        }
    }

    #[test]
    fn typed_agent_defaults_overlay_the_complete_upstream_configuration() {
        let source = MINIMAL_PROJECT.replace(
            "agents:\n  codex:\n    configuration:\n      approval_policy: never\n      sandbox_mode: danger-full-access",
            r#"agents:
  codex:
    auto_update: true
    model: gpt-test
    reasoning_effort: high
    reasoning_summary: concise
    service_tier: priority
    commit_attribution: "Example Name <commits@example.com>"
    multi_agent: true
    statusline:
      items: [model-with-reasoning, current-dir]
    configuration:
      approval_policy: never
      sandbox_mode: danger-full-access
      model: overridden
      notify: [notify-owner]
      features:
        experimental_api: true"#,
        );
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        let configuration = document.codex_configuration().unwrap();

        assert!(document.codex_auto_update_enabled());
        assert_eq!(configuration["model"], "gpt-test");
        assert_eq!(configuration["model_reasoning_effort"], "high");
        assert_eq!(configuration["model_reasoning_summary"], "concise");
        assert_eq!(configuration["service_tier"], "priority");
        assert!(configuration.get("commit_attribution").is_none());
        assert_eq!(
            document.codex_commit_attribution(),
            Some("Example Name <commits@example.com>")
        );
        assert_eq!(configuration["features"]["multi_agent"], true);
        assert_eq!(configuration["features"]["experimental_api"], true);
        assert_eq!(
            configuration["tui"]["status_line"],
            serde_json::json!(["model-with-reasoning", "current-dir"])
        );
        assert_eq!(configuration["notify"], serde_json::json!(["notify-owner"]));
        assert_eq!(
            document.codex_statusline().unwrap().items.unwrap(),
            ["model-with-reasoning", "current-dir"]
        );
    }

    #[test]
    fn commit_attribution_cannot_be_nested_in_upstream_codex_configuration() {
        let source = MINIMAL_PROJECT.replace(
            "sandbox_mode: danger-full-access",
            "sandbox_mode: danger-full-access\n      commit_attribution: ignored",
        );
        let error = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap_err();
        assert_eq!(error.code.as_str(), "CFG_SCHEMA_INVALID");
        assert_eq!(error.path, "/agents/codex/configuration/commit_attribution");
    }

    #[test]
    fn public_commit_attribution_accepts_only_a_nonblank_control_free_identity() {
        for invalid in ["false", "null", "\"   \"", "\"bad\\nidentity\""] {
            let source = MINIMAL_PROJECT.replace(
                "codex:\n    configuration:",
                &format!("codex:\n    commit_attribution: {invalid}\n    configuration:"),
            );
            assert!(ConfigurationDocument::from_yaml_bytes(source.as_bytes()).is_err());
        }

        let source = MINIMAL_PROJECT.replace(
            "codex:\n    configuration:",
            "codex:\n    commit_attribution: \"Renée Example <commits@example.com>\"\n    configuration:",
        );
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        assert_eq!(
            document.codex_commit_attribution(),
            Some("Renée Example <commits@example.com>")
        );
    }

    #[test]
    fn public_network_mode_preserves_ordinary_access_and_selects_strong_control_explicitly() {
        let ordinary = ConfigurationDocument::from_yaml_bytes(MINIMAL_PROJECT.as_bytes()).unwrap();
        assert!(!ordinary.network_control_enabled());
        assert_eq!(
            ordinary
                .resolved_value()
                .pointer("/capabilities/network/egress/default")
                .and_then(serde_json::Value::as_str),
            Some("allow")
        );

        let strong_source = MINIMAL_PROJECT.replace("mode: default-allow", "mode: default-deny");
        let strong = ConfigurationDocument::from_yaml_bytes(strong_source.as_bytes()).unwrap();
        assert!(strong.network_control_enabled());
        assert_eq!(
            strong
                .resolved_value()
                .pointer("/capabilities/network/egress/default")
                .and_then(serde_json::Value::as_str),
            Some("deny")
        );
    }

    #[test]
    fn public_gpu_configuration_expands_to_one_typed_grant() {
        let source = MINIMAL_PROJECT.replace(
            "  engine:\n    host: raw",
            "  engine:\n    host: raw\n  gpu:\n    vendor: nvidia\n    devices: [GPU-a/b, \"0\"]\n    functions: [utility, compute]",
        );
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        let grants = document.gpu_grants();

        assert_eq!(grants.len(), 1);
        assert_eq!(grants[0].vendor, GpuVendorConfiguration::Nvidia);
        assert_eq!(
            grants[0].selection,
            GpuSelectionConfiguration::Specific {
                device_ids: ["0".to_owned(), "GPU-a/b".to_owned()].into_iter().collect()
            }
        );
        assert_eq!(
            grants[0].functions,
            [
                GpuFunctionConfiguration::Compute,
                GpuFunctionConfiguration::Utility,
            ]
            .into_iter()
            .collect()
        );
    }

    #[test]
    fn spacesuit_context_sources_remain_ordered_and_target_free() {
        let source = MINIMAL_PROJECT.replace(
            "agents:\n",
            "spacesuit_context:\n  injection:\n    files:\n      - .devcontainer/SPACESUIT_PROJECT.md\n      - .devcontainer/SECURITY_CONTEXT.md\nagents:\n",
        );
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        let sources = document.spacesuit_context_sources();

        assert_eq!(sources.len(), 2);
        assert_eq!(
            sources[0]
                .pointer("/source/path")
                .and_then(serde_json::Value::as_str),
            Some(".devcontainer/SPACESUIT_PROJECT.md")
        );
        assert_eq!(
            sources[1]
                .pointer("/source/path")
                .and_then(serde_json::Value::as_str),
            Some(".devcontainer/SECURITY_CONTEXT.md")
        );
        assert!(sources.iter().all(|source| source.get("target").is_none()));
    }

    #[test]
    fn host_token_is_forwarded_only_to_a_selected_https_fetch_consumer() {
        let authenticated = MINIMAL_PROJECT.replace(
            "network:\n  mode: default-allow",
            "authentication:\n  hosts:\n    github.com:\n      github_token: env://GH_TOKEN\nnetwork:\n  mode: default-allow",
        );
        let ssh = ConfigurationDocument::from_yaml_bytes(authenticated.as_bytes()).unwrap();
        let ssh_secrets = ssh
            .resolved_value()
            .pointer("/capabilities/credentials/secrets/items")
            .and_then(serde_json::Value::as_array)
            .unwrap();
        assert!(ssh_secrets.iter().all(|secret| {
            secret
                .pointer("/target/channel")
                .and_then(serde_json::Value::as_str)
                != Some("runtime-forward")
        }));
        assert!(ssh_secrets.iter().any(|secret| {
            secret
                .pointer("/target/name")
                .and_then(serde_json::Value::as_str)
                == Some("GH_TOKEN")
        }));

        let https = authenticated.replace(
            "git@github.com:example/example-project.git",
            "https://github.com/example/example-project.git",
        );
        let https = ConfigurationDocument::from_yaml_bytes(https.as_bytes()).unwrap();
        let https_secrets = https
            .resolved_value()
            .pointer("/capabilities/credentials/secrets/items")
            .and_then(serde_json::Value::as_array)
            .unwrap();
        assert!(https_secrets.iter().any(|secret| {
            secret
                .pointer("/target/channel")
                .and_then(serde_json::Value::as_str)
                == Some("runtime-forward")
                && secret
                    .pointer("/target/consumer")
                    .and_then(serde_json::Value::as_str)
                    == Some("github.com")
        }));
    }

    #[test]
    fn invocation_override_precedence_is_direct_then_assignment_then_overlay() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-configuration-override-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let configuration_path = root.join("spacesuit.yaml");
        let overlay_path = root.join("overlay.yaml");
        fs::write(&configuration_path, MINIMAL_PROJECT).unwrap();
        fs::write(
            &overlay_path,
            r#"
workspace:
  repository:
    url: https://github.com/overlay/project.git
    ref: branch:overlay
container:
  resources:
    cpu_milli: 2500
"#,
        )
        .unwrap();

        let document = ConfigurationDocument::from_path_with_overrides(
            &configuration_path,
            &ProjectConfigurationOverrides {
                overlay_path: Some(overlay_path),
                assignments: vec![
                    "container.resources.cpu_milli=3000".to_owned(),
                    "agents.codex.github_connector=false".to_owned(),
                ],
                repository: Some("https://github.com/direct/project.git".to_owned()),
                repository_ref: Some("tag:v2.0.0".to_owned()),
            },
        )
        .unwrap();

        assert_eq!(
            document
                .resolved_value()
                .pointer("/workspace/repository/remote/url")
                .and_then(serde_json::Value::as_str),
            Some("https://github.com/direct/project.git")
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/workspace/ref/kind")
                .and_then(serde_json::Value::as_str),
            Some("tag")
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/environment/runtime/resources/cpuMilli")
                .and_then(serde_json::Value::as_u64),
            Some(3000)
        );
        assert_eq!(
            document.codex_configuration().unwrap()["apps"][super::GITHUB_APP_ID]["enabled"],
            false
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dotenv_and_literal_tokens_are_private_typed_runtime_inputs() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-configuration-dotenv-{}-{nonce}",
            std::process::id()
        ));
        let config_root = root.join(".devcontainer");
        fs::create_dir_all(&config_root).unwrap();
        fs::write(root.join("project.env"), "DOTENV_TOKEN='private-value'\n").unwrap();
        let source = MINIMAL_PROJECT.replace(
            "network:\n  mode: default-allow",
            "authentication:\n  hosts:\n    github.com:\n      token: literal-workspace-token\nenvironment:\n  include: [project.env]\nnetwork:\n  mode: default-allow",
        );
        let path = config_root.join("spacesuit.yaml");
        fs::write(&path, source).unwrap();

        let document = ConfigurationDocument::from_path(&path).unwrap();
        let secrets = document
            .resolved_value()
            .pointer("/capabilities/credentials/secrets/items")
            .and_then(serde_json::Value::as_array)
            .unwrap();
        let dotenv = secrets
            .iter()
            .find(|secret| {
                secret
                    .pointer("/target/name")
                    .and_then(serde_json::Value::as_str)
                    == Some("DOTENV_TOKEN")
            })
            .unwrap();
        let entry_id = dotenv
            .pointer("/source/entryId")
            .and_then(serde_json::Value::as_str)
            .unwrap();
        assert_eq!(
            document.configured_secret(entry_id),
            Some(&ConfiguredSecretValue::Literal("private-value".to_owned()))
        );
        let canonical = String::from_utf8(document.canonical_bytes().unwrap()).unwrap();
        assert!(!canonical.contains("private-value"));
        assert!(!canonical.contains("literal-workspace-token"));
        fs::remove_dir_all(root).unwrap();
    }
}
