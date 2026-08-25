use std::{
    collections::{BTreeMap, BTreeSet},
    net::IpAddr,
};

use serde_json::{Map, Value};

use super::ConfigurationError;

pub(crate) fn validate_configuration(value: &Value) -> Result<(), ConfigurationError> {
    walk(value, "")?;
    validate_sharing(value)?;
    validate_context_precedence(value)?;
    validate_git_context_refs(value)?;
    validate_git_context_authentication(value)?;
    validate_ssh_workspace_context(value)?;
    validate_kubernetes_targets(value)?;
    Ok(())
}

fn walk(value: &Value, pointer: &str) -> Result<(), ConfigurationError> {
    match value {
        Value::Array(values) => {
            let mut ids = BTreeSet::new();
            for (index, value) in values.iter().enumerate() {
                if let Some(id) = value.get("id").and_then(Value::as_str)
                    && !ids.insert(id)
                {
                    return Err(ConfigurationError::schema(
                        format!("{pointer}/{index}/id"),
                        "identifiers in one declaration list must be unique",
                    ));
                }
                walk(value, &format!("{pointer}/{index}"))?;
            }
        }
        Value::Object(values) => {
            validate_ip_or_network(values, pointer)?;
            validate_linux_capabilities(values, pointer)?;
            for (name, value) in values {
                let name = name.replace('~', "~0").replace('/', "~1");
                walk(value, &format!("{pointer}/{name}"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_ip_or_network(
    object: &Map<String, Value>,
    pointer: &str,
) -> Result<(), ConfigurationError> {
    let (Some(family), Some(address)) = (
        object.get("family").and_then(Value::as_str),
        object.get("address").and_then(Value::as_str),
    ) else {
        return Ok(());
    };

    let parsed: IpAddr = address.parse().map_err(|_| {
        ConfigurationError::schema(
            format!("{pointer}/address"),
            "address is not a semantically valid IP address",
        )
    })?;
    if !matches!(
        (family, parsed),
        ("ipv4", IpAddr::V4(_)) | ("ipv6", IpAddr::V6(_))
    ) {
        return Err(ConfigurationError::schema(
            format!("{pointer}/family"),
            "address family does not match the address",
        ));
    }

    let Some(prefix) = object.get("prefixLength").and_then(Value::as_u64) else {
        return Ok(());
    };
    let host_bits_clear = match parsed {
        IpAddr::V4(address) => {
            let prefix = u32::try_from(prefix).unwrap_or(u32::MAX);
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX << (32 - prefix)
            };
            u32::from(address) & !mask == 0
        }
        IpAddr::V6(address) => {
            let prefix = u32::try_from(prefix).unwrap_or(u32::MAX);
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX << (128 - prefix)
            };
            u128::from(address) & !mask == 0
        }
    };
    if !host_bits_clear {
        return Err(ConfigurationError::schema(
            pointer,
            "CIDR address contains host bits",
        ));
    }
    Ok(())
}

fn validate_linux_capabilities(
    object: &Map<String, Value>,
    pointer: &str,
) -> Result<(), ConfigurationError> {
    let Some(configuration) = object.get("linuxCapabilities").and_then(Value::as_object) else {
        return Ok(());
    };
    let add = strings(configuration.get("add"));
    let drop = strings(configuration.get("drop"));
    if let Some(overlap) = add.keys().find(|name| drop.contains_key(*name)) {
        return Err(ConfigurationError::capability(
            format!("{pointer}/linuxCapabilities"),
            format!("Linux capability {overlap} appears in both add and drop"),
        ));
    }
    Ok(())
}

fn strings(value: Option<&Value>) -> BTreeMap<&str, ()> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|value| (value, ()))
        .collect()
}

fn validate_sharing(value: &Value) -> Result<(), ConfigurationError> {
    let sharing = value.pointer("/capabilities/sharing");
    let cache_grants = declared_grant_ids(sharing, "caches");
    let build_grants = declared_grant_ids(sharing, "buildCacheImports");
    let network_grants = declared_grant_ids(sharing, "serviceNetworks");

    for (index, cache) in value
        .pointer("/environment/caches")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        validate_grant_reference(
            cache,
            &cache_grants,
            &format!("/environment/caches/{index}"),
        )?;
    }

    for (index, service) in value
        .pointer("/environment/services")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        validate_grant_reference(
            service,
            &network_grants,
            &format!("/environment/services/{index}"),
        )?;
    }

    for (index, endpoint) in value
        .pointer("/environment/image/cache/imports")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        validate_grant_reference(
            endpoint,
            &build_grants,
            &format!("/environment/image/cache/imports/{index}"),
        )?;
    }
    Ok(())
}

fn validate_context_precedence(value: &Value) -> Result<(), ConfigurationError> {
    let Some(contexts) = value
        .pointer("/capabilities/hostInputs/contexts/items")
        .and_then(Value::as_array)
    else {
        return Ok(());
    };
    let mut owners = BTreeMap::new();
    for (index, context) in contexts.iter().enumerate() {
        let Some(precedence) = context.get("precedence").and_then(Value::as_i64) else {
            continue;
        };
        insert_precedence(
            &mut owners,
            precedence,
            format!("/capabilities/hostInputs/contexts/items/{index}/precedence"),
        )?;
        for (overlay_index, overlay) in context
            .get("localOverlays")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Some(precedence) = overlay.get("precedence").and_then(Value::as_i64) else {
                continue;
            };
            insert_precedence(
                &mut owners,
                precedence,
                format!(
                    "/capabilities/hostInputs/contexts/items/{index}/localOverlays/{overlay_index}/precedence"
                ),
            )?;
        }
    }
    Ok(())
}

fn insert_precedence(
    owners: &mut BTreeMap<i64, String>,
    precedence: i64,
    pointer: String,
) -> Result<(), ConfigurationError> {
    if owners.insert(precedence, pointer.clone()).is_some() {
        return Err(ConfigurationError::capability(
            pointer,
            "context and overlay precedence values must be globally unique",
        ));
    }
    Ok(())
}

fn validate_git_context_refs(value: &Value) -> Result<(), ConfigurationError> {
    for (index, context) in value
        .pointer("/capabilities/hostInputs/contexts/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some(exact_ref) = context.get("exactRef") else {
            continue;
        };
        let kind = exact_ref
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let reference = exact_ref
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let valid = if kind == "commit" {
            matches!(reference.len(), 40 | 64)
                && reference
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        } else {
            valid_git_ref_name(reference, kind == "branch")
        };
        if !valid {
            return Err(ConfigurationError::schema(
                format!("/capabilities/hostInputs/contexts/items/{index}/exactRef/value"),
                "exact Git reference is not a canonical branch, tag, or commit",
            ));
        }
    }
    Ok(())
}

fn valid_git_ref_name(value: &str, branch: bool) -> bool {
    if value.is_empty()
        || value == "@"
        || (branch && value.starts_with('-'))
        || value.starts_with('/')
        || value.ends_with(['/', '.'])
        || value.contains("..")
        || value.contains("//")
        || value.contains("@{")
    {
        return false;
    }
    value
        .split('/')
        .all(|segment| !segment.starts_with('.') && !segment.ends_with(".lock"))
}

fn validate_git_context_authentication(value: &Value) -> Result<(), ConfigurationError> {
    let Some(contexts) = value
        .pointer("/capabilities/hostInputs/contexts/items")
        .and_then(Value::as_array)
    else {
        return Ok(());
    };
    for (index, context) in contexts.iter().enumerate() {
        let is_git_context = context
            .get("kind")
            .and_then(Value::as_str)
            .is_some_and(|kind| kind.starts_with("git-"));
        let is_ssh_remote = context
            .get("remoteUrl")
            .and_then(Value::as_str)
            .is_some_and(|remote| remote.starts_with("ssh://"));
        if !is_git_context || !is_ssh_remote {
            continue;
        }
        let handle = context
            .pointer("/hostFetchAuthentication/credential/id")
            .and_then(Value::as_str);
        let selected = handle.and_then(|handle| {
            contexts
                .iter()
                .find(|candidate| candidate.get("id").and_then(Value::as_str) == Some(handle))
        });
        let valid = selected.is_some_and(|selected| {
            selected.get("kind").and_then(Value::as_str) == Some("ssh")
                && selected.pointer("/target/base").and_then(Value::as_str)
                    == Some("environment-home")
                && selected.pointer("/target/path").and_then(Value::as_str) == Some(".ssh")
                && selected.get("permissions").and_then(Value::as_str) == Some("0400")
        });
        if !valid {
            return Err(ConfigurationError::capability(
                format!("/capabilities/hostInputs/contexts/items/{index}/hostFetchAuthentication"),
                "an SSH Git context must name one read-only .ssh context",
            ));
        }
    }
    Ok(())
}

fn validate_ssh_workspace_context(value: &Value) -> Result<(), ConfigurationError> {
    if value
        .pointer("/workspace/repository/remote/kind")
        .and_then(Value::as_str)
        != Some("ssh")
    {
        return Ok(());
    }
    let Some(handle) = value
        .pointer("/workspace/repository/credential/id")
        .and_then(Value::as_str)
    else {
        // `spacesuit init` may render an SSH remote before the owner selects
        // authentication. The provider still refuses acquisition until an
        // exact credential is configured.
        return Ok(());
    };
    let context = value
        .pointer("/capabilities/hostInputs/contexts/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|context| context.get("id").and_then(Value::as_str) == Some(handle));
    let valid = context.is_some_and(|context| {
        context.get("kind").and_then(Value::as_str) == Some("ssh")
            && context.pointer("/target/base").and_then(Value::as_str) == Some("environment-home")
            && context.pointer("/target/path").and_then(Value::as_str) == Some(".ssh")
            && context.get("permissions").and_then(Value::as_str) == Some("0400")
    });
    if valid {
        Ok(())
    } else {
        Err(ConfigurationError::capability(
            "/workspace/repository/credential/id",
            "the SSH workspace credential must name a read-only .ssh context",
        ))
    }
}

fn validate_kubernetes_targets(value: &Value) -> Result<(), ConfigurationError> {
    let targets = value
        .pointer("/capabilities/kubernetesIdentity/contexts")
        .and_then(Value::as_array);
    if targets.is_some_and(|targets| !targets.is_empty()) {
        let runtime_user = value
            .pointer("/environment/runtime/user")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let elevation = value
            .pointer("/capabilities/privilege/mode")
            .and_then(Value::as_str)
            .unwrap_or("none");
        if matches!(runtime_user, "root" | "0") || elevation != "none" {
            return Err(ConfigurationError::capability(
                "/capabilities/kubernetesIdentity/contexts",
                "Kubernetes controller credentials require a non-root project with no elevation",
            ));
        }
    }
    let environment_tools: BTreeMap<_, _> = value
        .pointer("/environment/tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|tool| tool.get("id").and_then(Value::as_str).map(|id| (id, tool)))
        .collect();
    let network_routes: BTreeSet<_> = value
        .pointer("/capabilities/network/egress/routes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|route| route.get("id").and_then(Value::as_str))
        .collect();

    for (target_index, target) in targets.into_iter().flatten().enumerate() {
        let pointer = format!("/capabilities/kubernetesIdentity/contexts/{target_index}");
        let minimum = target
            .pointer("/version/minimum")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let maximum = target
            .pointer("/version/maximum")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if semver_triplet(minimum) > semver_triplet(maximum) {
            return Err(ConfigurationError::schema(
                format!("{pointer}/version"),
                "Kubernetes minimum version must not exceed maximum version",
            ));
        }

        let mut selected_tool_ids = BTreeSet::new();
        let mut has_api_tool = false;
        let mut has_exec_auth_tool = false;
        let mut requested_operations = BTreeSet::new();
        for (tool_index, tool) in target
            .get("tools")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let tool_id = tool
                .get("toolId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !selected_tool_ids.insert(tool_id) {
                return Err(ConfigurationError::schema(
                    format!("{pointer}/tools/{tool_index}/toolId"),
                    "a Kubernetes target may select an environment tool only once",
                ));
            }
            let Some(requirement) = environment_tools.get(tool_id) else {
                return Err(ConfigurationError::capability(
                    format!("{pointer}/tools/{tool_index}/toolId"),
                    "Kubernetes target references an undeclared environment tool",
                ));
            };
            let executable = requirement
                .pointer("/check/0")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !executable.starts_with('/')
                || executable.split('/').any(|component| component == "..")
            {
                return Err(ConfigurationError::capability(
                    format!("/environment/tools/{tool_id}/check/0"),
                    "a Kubernetes-selected tool check must name its absolute environment executable",
                ));
            }
            if semver_triplet(
                requirement
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            )
            .is_none()
            {
                return Err(ConfigurationError::capability(
                    format!("/environment/tools/{tool_id}/version"),
                    "a Kubernetes-selected tool requires one exact semantic version",
                ));
            }
            let operations = tool
                .get("operations")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<BTreeSet<_>>();
            requested_operations.extend(operations.iter().copied());
            has_api_tool |= tool.get("kind").and_then(Value::as_str) == Some("kubectl")
                && operations.contains("api");
            has_exec_auth_tool |= tool.get("kind").and_then(Value::as_str)
                == Some("exec-auth-helper")
                && operations.contains("exec-auth");
        }
        if !has_api_tool {
            return Err(ConfigurationError::capability(
                format!("{pointer}/tools"),
                "Kubernetes target requires an environment kubectl tool authorized for API access",
            ));
        }

        let credential_uses_exec =
            target.pointer("/credential/kind").and_then(Value::as_str) == Some("exec");
        let aks_auth_uses_helper = matches!(
            target
                .pointer("/aksAccess/authenticationPath")
                .and_then(Value::as_str),
            Some("azure-cli" | "kubelogin")
        );
        if (credential_uses_exec || aks_auth_uses_helper) && !has_exec_auth_tool {
            return Err(ConfigurationError::capability(
                format!("{pointer}/tools"),
                "configured Kubernetes authentication requires an environment exec-auth helper",
            ));
        }

        if let Some(route_id) = target
            .pointer("/aksAccess/privateEndpointRouteId")
            .and_then(Value::as_str)
            && !network_routes.contains(route_id)
        {
            return Err(ConfigurationError::capability(
                format!("{pointer}/aksAccess/privateEndpointRouteId"),
                "private AKS endpoint references an undeclared network egress route",
            ));
        }
        validate_kubernetes_boundary(target, &pointer, &requested_operations)?;
    }
    Ok(())
}

fn validate_kubernetes_boundary(
    target: &Value,
    pointer: &str,
    requested_operations: &BTreeSet<&str>,
) -> Result<(), ConfigurationError> {
    let boundary = target
        .get("boundary")
        .expect("schema-validated Kubernetes target has boundary");
    let mut grants = BTreeSet::new();
    for (rule_index, rule) in boundary
        .get("rules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let api_group = rule
            .get("apiGroup")
            .and_then(Value::as_str)
            .unwrap_or_default();
        for resource in rule
            .get("resources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if boundary_owned_resource(api_group, resource) {
                return Err(ConfigurationError::capability(
                    format!("{pointer}/boundary/rules/{rule_index}/resources"),
                    "project Kubernetes authority cannot modify the controller-owned boundary",
                ));
            }
            for verb in rule
                .get("verbs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if !grants.insert((api_group, resource, verb)) {
                    return Err(ConfigurationError::schema(
                        format!("{pointer}/boundary/rules/{rule_index}"),
                        "Kubernetes boundary repeats an API group resource and verb grant",
                    ));
                }
            }
        }
    }

    for (operation, resource, verb) in [
        ("exec", "pods/exec", "create"),
        ("logs", "pods/log", "get"),
        ("port-forward", "pods/portforward", "create"),
    ] {
        if requested_operations.contains(operation) && !grants.contains(&("core", resource, verb)) {
            return Err(ConfigurationError::capability(
                format!("{pointer}/boundary/rules"),
                "Kubernetes tool operation is not granted by the namespace boundary",
            ));
        }
    }
    if requested_operations.contains("apply")
        && !grants
            .iter()
            .any(|(_, _, verb)| matches!(*verb, "create" | "update" | "patch"))
    {
        return Err(ConfigurationError::capability(
            format!("{pointer}/boundary/rules"),
            "Kubernetes apply requires at least one explicit write grant",
        ));
    }

    let quota = &boundary["quota"];
    let limits = &boundary["limits"];
    let number = |value: &Value, name: &str| value.get(name).and_then(Value::as_u64).unwrap_or(0);
    if number(quota, "pods") < 2
        || number(quota, "requestsCpuMilli") > number(quota, "limitsCpuMilli")
        || number(quota, "requestsMemoryBytes") > number(quota, "limitsMemoryBytes")
        || number(limits, "defaultRequestCpuMilli") > number(limits, "defaultLimitCpuMilli")
        || number(limits, "defaultLimitCpuMilli") > number(limits, "maximumCpuMilli")
        || number(limits, "defaultRequestMemoryBytes") > number(limits, "defaultLimitMemoryBytes")
        || number(limits, "defaultLimitMemoryBytes") > number(limits, "maximumMemoryBytes")
        || number(limits, "defaultEphemeralStorageBytes")
            > number(limits, "maximumEphemeralStorageBytes")
        || number(limits, "maximumCpuMilli") > number(quota, "limitsCpuMilli")
        || number(limits, "maximumMemoryBytes") > number(quota, "limitsMemoryBytes")
    {
        return Err(ConfigurationError::capability(
            format!("{pointer}/boundary"),
            "Kubernetes quota and per-container limits are inconsistent",
        ));
    }
    Ok(())
}

fn boundary_owned_resource(api_group: &str, resource: &str) -> bool {
    matches!(
        (api_group, resource),
        (
            "core",
            "namespaces" | "serviceaccounts" | "resourcequotas" | "limitranges"
        ) | ("rbac.authorization.k8s.io", "roles" | "rolebindings")
            | ("networking.k8s.io", "networkpolicies")
    )
}

fn semver_triplet(value: &str) -> Option<(u64, u64, u64)> {
    let mut parts = value.split('.');
    let version = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(version)
}

fn declared_grant_ids<'a>(sharing: Option<&'a Value>, capability: &str) -> BTreeMap<&'a str, ()> {
    sharing
        .and_then(|value| value.get(capability))
        .and_then(|value| value.get("grants"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|grant| grant.get("id").and_then(Value::as_str))
        .map(|id| (id, ()))
        .collect()
}

fn validate_grant_reference(
    value: &Value,
    available: &BTreeMap<&str, ()>,
    pointer: &str,
) -> Result<(), ConfigurationError> {
    if value.get("scope").and_then(Value::as_str) != Some("shared-capability") {
        return Ok(());
    }
    let Some(reference) = value.get("capabilityGrant").and_then(Value::as_str) else {
        return Ok(());
    };
    if available.contains_key(reference) {
        Ok(())
    } else {
        Err(ConfigurationError::capability(
            format!("{pointer}/capabilityGrant"),
            "shared resource references a missing or wrong-kind capability grant",
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        validate_git_context_authentication, validate_git_context_refs,
        validate_kubernetes_targets, validate_sharing, validate_ssh_workspace_context,
    };
    use crate::configuration::ErrorCode;

    fn cache_reference(sharing_enabled: bool, caches_enabled: bool) -> serde_json::Value {
        json!({
            "capabilities": {
                "sharing": {
                    "enabled": sharing_enabled,
                    "caches": {
                        "enabled": caches_enabled,
                        "grants": [{"id": "shared-cache"}]
                    }
                }
            },
            "environment": {
                "caches": [{
                    "scope": "shared-capability",
                    "capabilityGrant": "shared-cache"
                }]
            }
        })
    }

    #[test]
    fn reference_to_active_sharing_grant_is_valid() {
        validate_sharing(&cache_reference(true, true)).unwrap();
    }

    #[test]
    fn reference_to_grant_under_disabled_sharing_parent_remains_valid_intent() {
        validate_sharing(&cache_reference(false, true)).unwrap();
    }

    #[test]
    fn reference_to_grant_under_disabled_sharing_leaf_remains_valid_intent() {
        validate_sharing(&cache_reference(true, false)).unwrap();
    }

    #[test]
    fn missing_or_wrong_kind_sharing_grant_is_rejected() {
        let mut value = cache_reference(true, true);
        value["environment"]["caches"][0]["capabilityGrant"] = json!("missing");
        let error = validate_sharing(&value).expect_err("missing grant must fail");
        assert_eq!(error.code, ErrorCode::CapabilityConflict);
    }

    #[test]
    fn canonical_git_context_refs_are_accepted() {
        let value = json!({
            "capabilities": {"hostInputs": {"contexts": {"items": [
                {"exactRef": {"kind": "branch", "value": "feature/work"}},
                {"exactRef": {"kind": "tag", "value": "v1.2.3"}},
                {"exactRef": {"kind": "commit", "value": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}
            ]}}}
        });
        validate_git_context_refs(&value).unwrap();
    }

    #[test]
    fn ambiguous_or_noncanonical_git_context_refs_are_rejected() {
        for (kind, reference) in [
            ("branch", "feature..work"),
            ("tag", "release@{1}"),
            ("commit", "main"),
        ] {
            let value = json!({
                "capabilities": {"hostInputs": {"contexts": {"items": [{
                    "exactRef": {"kind": kind, "value": reference}
                }]}}}
            });
            assert!(
                validate_git_context_refs(&value).is_err(),
                "{kind}:{reference}"
            );
        }
    }

    #[test]
    fn ssh_git_context_names_one_read_only_ssh_context() {
        let value = json!({
            "capabilities": {"hostInputs": {"contexts": {"items": [
                {
                    "id": "owner-skills",
                    "kind": "git-skills",
                    "remoteUrl": "ssh://git@example.test/owner/skills.git",
                    "hostFetchAuthentication": {
                        "credential": {"kind": "credential", "id": "skills-ssh"},
                        "scope": "host-fetch-only"
                    }
                },
                {
                    "id": "skills-ssh",
                    "kind": "ssh",
                    "target": {"base": "environment-home", "path": ".ssh"},
                    "permissions": "0400"
                }
            ]}}}
        });
        validate_git_context_authentication(&value).unwrap();

        let mut missing = value.clone();
        missing["capabilities"]["hostInputs"]["contexts"]["items"][0]
            .as_object_mut()
            .unwrap()
            .remove("hostFetchAuthentication");
        assert!(validate_git_context_authentication(&missing).is_err());

        let mut writable = value;
        writable["capabilities"]["hostInputs"]["contexts"]["items"][1]["permissions"] =
            json!("0600");
        assert!(validate_git_context_authentication(&writable).is_err());
    }

    #[test]
    fn ssh_workspace_credential_names_one_read_only_ssh_context() {
        let value = json!({
            "workspace": {
                "repository": {
                    "remote": {"kind": "ssh"},
                    "credential": {"kind": "credential", "id": "workspace-ssh"}
                }
            },
            "capabilities": {"hostInputs": {"contexts": {"items": [{
                "id": "workspace-ssh",
                "kind": "ssh",
                "target": {"base": "environment-home", "path": ".ssh"},
                "permissions": "0400"
            }]}}}
        });
        validate_ssh_workspace_context(&value).unwrap();

        let mut unbound = value.clone();
        unbound["workspace"]["repository"]
            .as_object_mut()
            .unwrap()
            .remove("credential");
        validate_ssh_workspace_context(&unbound).unwrap();

        let mut writable = value.clone();
        writable["capabilities"]["hostInputs"]["contexts"]["items"][0]["permissions"] =
            json!("0600");
        assert!(validate_ssh_workspace_context(&writable).is_err());

        let mut mismatched = value;
        mismatched["workspace"]["repository"]["credential"]["id"] = json!("other");
        assert!(validate_ssh_workspace_context(&mismatched).is_err());
    }

    fn kubernetes_configuration() -> serde_json::Value {
        json!({
            "environment": {
                "runtime": {"user": "developer"},
                "tools": [
                    {"id": "kubectl", "version": "1.32.2", "check": ["/usr/local/bin/kubectl", "version"]},
                    {"id": "kubelogin", "version": "0.2.10", "check": ["/usr/local/bin/kubelogin", "--version"]}
                ]
            },
            "capabilities": {
                "privilege": {"mode": "none"},
                "network": {
                    "egress": {"routes": [{"id": "aks-private"}]}
                },
                "kubernetesIdentity": {
                    "contexts": [{
                        "id": "target",
                        "version": {"minimum": "1.30.0", "maximum": "1.32.0"},
                        "credential": {"kind": "exec"},
                        "tools": [
                            {"toolId": "kubectl", "kind": "kubectl", "operations": ["api"]},
                            {"toolId": "kubelogin", "kind": "exec-auth-helper", "operations": ["exec-auth"]}
                        ],
                        "boundary": {
                            "serviceAccountTokenTtlSeconds": 900,
                            "rules": [{"apiGroup": "core", "resources": ["pods"], "verbs": ["get", "list"]}],
                            "quota": {
                                "pods": 4, "requestsCpuMilli": 1000, "limitsCpuMilli": 2000,
                            "requestsMemoryBytes": 1073741824_u64, "limitsMemoryBytes": 2147483648_u64,
                                "persistentVolumeClaims": 0, "requestsStorageBytes": 0
                            },
                            "limits": {
                                "defaultRequestCpuMilli": 100, "defaultLimitCpuMilli": 500, "maximumCpuMilli": 1000,
                                "defaultRequestMemoryBytes": 134217728, "defaultLimitMemoryBytes": 536870912,
                                "maximumMemoryBytes": 1073741824, "defaultEphemeralStorageBytes": 268435456,
                                "maximumEphemeralStorageBytes": 1073741824
                            },
                            "network": {
                                "default": "deny", "allowSameNamespaceIngress": true,
                                "allowSameNamespaceEgress": true, "allowClusterDns": true, "egressCidrs": []
                            }
                        },
                        "aksAccess": {
                            "authenticationPath": "kubelogin",
                            "privateEndpointRouteId": "aks-private"
                        }
                    }]
                }
            }
        })
    }

    #[test]
    fn complete_kubernetes_tool_and_route_references_are_valid() {
        validate_kubernetes_targets(&kubernetes_configuration()).unwrap();
    }

    #[test]
    fn missing_kubernetes_tool_reference_is_rejected() {
        let mut value = kubernetes_configuration();
        value["capabilities"]["kubernetesIdentity"]["contexts"][0]["tools"][0]["toolId"] =
            json!("missing");
        assert!(validate_kubernetes_targets(&value).is_err());
    }

    #[test]
    fn inverted_kubernetes_version_range_is_rejected() {
        let mut value = kubernetes_configuration();
        value["capabilities"]["kubernetesIdentity"]["contexts"][0]["version"] =
            json!({"minimum": "1.33.0", "maximum": "1.32.0"});
        assert!(validate_kubernetes_targets(&value).is_err());
    }

    #[test]
    fn kubernetes_controller_credentials_reject_project_root_authority() {
        let mut value = kubernetes_configuration();
        value["capabilities"]["privilege"]["mode"] = json!("passwordless");
        assert!(validate_kubernetes_targets(&value).is_err());
        value["capabilities"]["privilege"]["mode"] = json!("none");
        value["environment"]["runtime"]["user"] = json!("root");
        assert!(validate_kubernetes_targets(&value).is_err());
    }
}
