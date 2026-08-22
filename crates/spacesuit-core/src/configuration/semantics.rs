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
    let cache_grants = grant_ids(sharing.and_then(|v| v.get("caches")));
    let build_grants = grant_ids(sharing.and_then(|v| v.get("buildCacheImports")));
    let network_grants = grant_ids(sharing.and_then(|v| v.get("serviceNetworks")));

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

fn grant_ids(value: Option<&Value>) -> BTreeMap<&str, ()> {
    value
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
