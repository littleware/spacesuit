use serde_json::{Value, json};
use serde_yaml_ng::{Mapping, Value as YamlValue};

use crate::configuration::Digest;

use super::{ProjectionError, ProjectionFile, SecretBytes};

pub(crate) const KUBECONFIG_PROJECTION_ID: &str = "kubeconfig-seed";

pub(crate) fn copied_declaration(configuration: &Value) -> Result<Option<Value>, ProjectionError> {
    let Some(seed) = configuration.get("seed") else {
        return Ok(None);
    };
    if seed.get("enabled").and_then(Value::as_bool) != Some(true) {
        return Ok(None);
    }

    let directory = match seed.get("mode").and_then(Value::as_str).unwrap_or("config") {
        "config" | "file" => false,
        "dir" | "directory" => true,
        _ => {
            return Err(ProjectionError::contract(
                "kubeconfig seed mode is unsupported",
            ));
        }
    };
    let source = seed.get("source").cloned().unwrap_or_else(|| {
        json!({
            "base": "host-home",
            "path": if directory { ".kube" } else { ".kube/config" }
        })
    });
    let target = seed.get("target").cloned().unwrap_or_else(|| {
        json!({
            "base": "environment-home",
            "path": if directory { ".kube" } else { ".kube/config" }
        })
    });
    Ok(Some(json!({
        "id": KUBECONFIG_PROJECTION_ID,
        "source": source,
        "target": target,
        "required": true,
        "permissions": "0600"
    })))
}

pub(crate) fn transform(
    configuration: &Value,
    file: &mut ProjectionFile,
) -> Result<(), ProjectionError> {
    let context = configuration.get("context").and_then(Value::as_str);
    let rewrite = configuration
        .get("rewriteLoopback")
        .filter(|value| value.get("enabled").and_then(Value::as_bool) == Some(true));
    if context.is_none() && rewrite.is_none() {
        return Ok(());
    }

    let mut document: YamlValue = file.content.expose(|bytes| {
        serde_yaml_ng::from_slice(bytes)
            .map_err(|_| ProjectionError::context("seeded kubeconfig is not valid YAML"))
    })?;
    let root = document
        .as_mapping_mut()
        .ok_or_else(|| ProjectionError::context("seeded kubeconfig root is not a mapping"))?;

    if let Some(context) = context {
        select_context(root, context)?;
    }
    if let Some(rewrite) = rewrite {
        let host = rewrite
            .get("host")
            .and_then(Value::as_str)
            .unwrap_or("host.docker.internal");
        let tls_server_name = rewrite.get("tlsServerName").and_then(Value::as_str);
        rewrite_loopback_servers(root, host, tls_server_name)?;
    }

    let rendered = serde_yaml_ng::to_string(&document)
        .map_err(|_| ProjectionError::context("seeded kubeconfig cannot be serialized"))?;
    file.content = SecretBytes::new(rendered.into_bytes())?;
    file.integrity_digest = file.content.expose(Digest::of_bytes);
    Ok(())
}

fn select_context(root: &mut Mapping, selected: &str) -> Result<(), ProjectionError> {
    let contexts = root
        .get(YamlValue::String("contexts".to_owned()))
        .and_then(YamlValue::as_sequence)
        .ok_or_else(|| ProjectionError::context("seeded kubeconfig has no context list"))?;
    let found = contexts.iter().any(|entry| {
        entry
            .as_mapping()
            .and_then(|entry| entry.get(YamlValue::String("name".to_owned())))
            .and_then(YamlValue::as_str)
            == Some(selected)
    });
    if !found {
        return Err(ProjectionError::context(
            "configured kubeconfig context is absent from the seeded file",
        ));
    }
    root.insert(
        YamlValue::String("current-context".to_owned()),
        YamlValue::String(selected.to_owned()),
    );
    Ok(())
}

fn rewrite_loopback_servers(
    root: &mut Mapping,
    host: &str,
    tls_server_name: Option<&str>,
) -> Result<(), ProjectionError> {
    let clusters = root
        .get_mut(YamlValue::String("clusters".to_owned()))
        .and_then(YamlValue::as_sequence_mut)
        .ok_or_else(|| ProjectionError::context("seeded kubeconfig has no cluster list"))?;
    for entry in clusters {
        let Some(cluster) = entry
            .as_mapping_mut()
            .and_then(|entry| entry.get_mut(YamlValue::String("cluster".to_owned())))
            .and_then(YamlValue::as_mapping_mut)
        else {
            continue;
        };
        let Some(server) = cluster
            .get(YamlValue::String("server".to_owned()))
            .and_then(YamlValue::as_str)
        else {
            continue;
        };
        let Some(rewritten) = rewrite_loopback_url(server, host) else {
            continue;
        };
        cluster.insert(
            YamlValue::String("server".to_owned()),
            YamlValue::String(rewritten),
        );
        if let Some(tls_server_name) = tls_server_name {
            cluster.insert(
                YamlValue::String("tls-server-name".to_owned()),
                YamlValue::String(tls_server_name.to_owned()),
            );
        }
    }
    Ok(())
}

fn rewrite_loopback_url(server: &str, replacement: &str) -> Option<String> {
    let (scheme, remainder) = server.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let suffix_start = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
    let authority = &remainder[..suffix_start];
    let suffix = &remainder[suffix_start..];
    let (host, port) = if authority.starts_with('[') {
        let closing = authority.find(']')?;
        let host = &authority[..=closing];
        let port = &authority[closing + 1..];
        if !port.is_empty()
            && (!port.starts_with(':') || !port[1..].bytes().all(|byte| byte.is_ascii_digit()))
        {
            return None;
        }
        (host, port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if host.contains(':') || port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        (host, &authority[host.len()..])
    } else {
        (authority, "")
    };
    if !matches!(
        host.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "0.0.0.0" | "localhost" | "[::1]"
    ) {
        return None;
    }
    Some(format!("{scheme}://{replacement}{port}{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::super::SourceVersion;
    use super::*;
    use crate::{configuration::Digest, host_control::Id};

    fn file(contents: &str) -> ProjectionFile {
        let content = SecretBytes::new(contents.as_bytes().to_vec()).unwrap();
        ProjectionFile {
            projection_id: Id::new(KUBECONFIG_PROJECTION_ID).unwrap(),
            target_claim_id_digest: Digest::of_text("claim"),
            target_path: "/home/developer/.kube/config".to_owned(),
            permissions: 0o600,
            source_version: SourceVersion::random().unwrap(),
            integrity_digest: content.expose(Digest::of_bytes),
            content,
        }
    }

    #[test]
    fn declaration_defaults_to_the_host_and_environment_config_file() {
        let declaration = copied_declaration(&json!({
            "seed": {"enabled": true}
        }))
        .unwrap()
        .unwrap();
        assert_eq!(declaration["source"]["base"], "host-home");
        assert_eq!(declaration["source"]["path"], ".kube/config");
        assert_eq!(declaration["target"]["base"], "environment-home");
        assert_eq!(declaration["target"]["path"], ".kube/config");
        assert_eq!(declaration["permissions"], "0600");
    }

    #[test]
    fn selected_context_and_loopback_server_are_transformed_without_touching_remote_servers() {
        let mut file = file(
            "apiVersion: v1\nkind: Config\ncurrent-context: old\ncontexts:\n  - name: old\n    context: {cluster: local, user: local}\n  - name: dev\n    context: {cluster: local, user: local}\nclusters:\n  - name: local\n    cluster:\n      server: https://127.0.0.1:6443\n  - name: remote\n    cluster:\n      server: https://example.test:6443\nusers:\n  - name: local\n    user:\n      token: secret-value\n",
        );
        transform(
            &json!({
                "context": "dev",
                "seed": {"enabled": true},
                "rewriteLoopback": {
                    "enabled": true,
                    "host": "host.docker.internal",
                    "tlsServerName": "127.0.0.1"
                }
            }),
            &mut file,
        )
        .unwrap();
        let rendered = file
            .content
            .expose(|bytes| String::from_utf8(bytes.to_vec()).unwrap());
        assert!(rendered.contains("current-context: dev"));
        assert!(rendered.contains("https://host.docker.internal:6443"));
        assert!(rendered.contains("tls-server-name: 127.0.0.1"));
        assert!(rendered.contains("https://example.test:6443"));
        assert!(rendered.contains("secret-value"));
    }

    #[test]
    fn missing_selected_context_is_rejected() {
        let mut file = file("apiVersion: v1\ncontexts: []\nclusters: []\n");
        let error = transform(
            &json!({"context": "missing", "seed": {"enabled": true}}),
            &mut file,
        )
        .unwrap_err();
        assert_eq!(
            error.message,
            "configured kubeconfig context is absent from the seeded file"
        );
    }
}
