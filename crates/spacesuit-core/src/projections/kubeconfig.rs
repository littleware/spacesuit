use std::{
    collections::BTreeSet,
    fmt,
    path::{Component, Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Map, Value, json};
use zeroize::{Zeroize as _, Zeroizing};

use crate::{
    configuration::Digest,
    kubernetes_targets::{
        KubernetesCredentialMechanism, KubernetesTargetDeclaration, KubernetesToolKind,
    },
};

use super::{ProjectionError, SecretBytes, source::read_stable};

pub struct KubeconfigSnapshot {
    target_id: crate::host_control::Id,
    target_path: String,
    context_digest: Digest,
    secret: SecretBytes,
    project_template: ProjectKubeconfigTemplate,
}

#[derive(Clone, Eq, PartialEq)]
pub struct ProjectKubeconfigTemplate {
    value: Value,
}

impl ProjectKubeconfigTemplate {
    pub fn render_service_account_token(
        &self,
        token: SecretBytes,
    ) -> Result<SecretBytes, ProjectionError> {
        let token = token.expose(|bytes| {
            let value = std::str::from_utf8(bytes)
                .map_err(|_| ProjectionError::context("service-account token is malformed"))?
                .trim();
            if value.is_empty() {
                Err(ProjectionError::context(
                    "service-account token is malformed",
                ))
            } else {
                Ok(value.to_owned())
            }
        })?;
        let mut output = SensitiveJson(self.value.clone());
        output.0["users"][0]["user"] = json!({"token": token});
        let bytes = serde_json::to_vec(&output.0)
            .map_err(|_| ProjectionError::context("project kubeconfig cannot be serialized"))?;
        SecretBytes::new(bytes)
            .map_err(|_| ProjectionError::source("project kubeconfig is outside its byte bound"))
    }
}

impl fmt::Debug for ProjectKubeconfigTemplate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ProjectKubeconfigTemplate([REDACTED])")
    }
}

impl KubeconfigSnapshot {
    #[must_use]
    pub fn target_id(&self) -> &str {
        self.target_id.as_str()
    }

    #[must_use]
    pub fn target_path(&self) -> &str {
        &self.target_path
    }

    #[must_use]
    pub fn context_digest(&self) -> &Digest {
        &self.context_digest
    }

    pub fn expose<T>(&self, consumer: impl FnOnce(&[u8]) -> T) -> T {
        self.secret.expose(consumer)
    }

    pub fn into_parts(
        self,
    ) -> (
        crate::host_control::Id,
        String,
        Digest,
        SecretBytes,
        ProjectKubeconfigTemplate,
    ) {
        (
            self.target_id,
            self.target_path,
            self.context_digest,
            self.secret,
            self.project_template,
        )
    }
}

impl fmt::Debug for KubeconfigSnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("KubeconfigSnapshot")
            .field("target_id", &self.target_id)
            .field("target_path", &self.target_path)
            .field("context_digest", &self.context_digest)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}

/// Select and transform exactly one kubeconfig context without consulting the
/// ambient current context or executing a credential helper.
pub fn capture_kubeconfig(
    declaration: &KubernetesTargetDeclaration,
    project_root: &Path,
    host_home: &Path,
) -> Result<KubeconfigSnapshot, ProjectionError> {
    let source_path = normalize_host_path(
        declaration
            .source
            .resolve(project_root, host_home)
            .map_err(|_| ProjectionError::source("configured kubeconfig source is unavailable"))?,
    )?;
    let allowed_roots = declaration
        .allowed_referenced_roots
        .iter()
        .map(|root| {
            root.resolve(project_root, host_home)
                .map(normalize_host_path)
                .map_err(|_| {
                    ProjectionError::source("configured kubeconfig reference root is unavailable")
                })?
        })
        .collect::<Result<Vec<_>, _>>()?;
    let source = read_stable(&source_path)
        .map_err(|_| ProjectionError::source("configured kubeconfig source is unavailable"))?;
    let mut input = SensitiveJson(source.expose(|bytes| {
        serde_yaml_ng::from_slice::<Value>(bytes)
            .map_err(|_| ProjectionError::source("configured kubeconfig is malformed"))
    })?);

    let root = object(&input.0, "kubeconfig root is not an object")?;
    ensure_keys(
        root,
        &[
            "apiVersion",
            "kind",
            "preferences",
            "clusters",
            "contexts",
            "users",
            "current-context",
        ],
    )?;
    if text(root.get("apiVersion"), "kubeconfig apiVersion is missing")? != "v1"
        || text(root.get("kind"), "kubeconfig kind is missing")? != "Config"
    {
        return Err(ProjectionError::context(
            "kubeconfig is not the supported v1 Config contract",
        ));
    }

    let selected_context = named_entry(root.get("contexts"), &declaration.context, "context")?;
    ensure_keys(selected_context, &["cluster", "user", "namespace"])?;
    let cluster_name = text(
        selected_context.get("cluster"),
        "selected kubeconfig context has no cluster",
    )?;
    let user_name = text(
        selected_context.get("user"),
        "selected kubeconfig context has no user",
    )?;
    if selected_context
        .get("namespace")
        .and_then(Value::as_str)
        .is_some_and(|namespace| namespace != declaration.namespace)
    {
        return Err(ProjectionError::context(
            "selected kubeconfig context names a different namespace",
        ));
    }

    let selected_cluster = named_entry(root.get("clusters"), cluster_name, "cluster")?;
    ensure_keys(
        selected_cluster,
        &[
            "server",
            "tls-server-name",
            "certificate-authority",
            "certificate-authority-data",
            "insecure-skip-tls-verify",
        ],
    )?;
    let source_server = text(
        selected_cluster.get("server"),
        "selected kubeconfig cluster has no server",
    )?;
    if !source_server.starts_with("https://")
        || !declaration.server.endpoint.starts_with("https://")
    {
        return Err(ProjectionError::context(
            "selected Kubernetes API endpoint must use TLS",
        ));
    }
    if selected_cluster
        .get("insecure-skip-tls-verify")
        .and_then(Value::as_bool)
        == Some(true)
    {
        return Err(ProjectionError::context(
            "selected kubeconfig disables TLS verification",
        ));
    }
    if selected_cluster
        .get("tls-server-name")
        .and_then(Value::as_str)
        .is_some_and(|name| name != declaration.server.tls_server_name)
    {
        return Err(ProjectionError::context(
            "selected kubeconfig TLS server name does not match configuration",
        ));
    }
    let ca = data_or_file(
        selected_cluster,
        "certificate-authority-data",
        "certificate-authority",
        &source_path,
        &allowed_roots,
    )?;
    if Digest::of_bytes(&ca) != declaration.server.ca_digest {
        return Err(ProjectionError::context(
            "selected kubeconfig CA does not match configured identity",
        ));
    }
    let expected_cluster_identity = Digest::of_json(&json!({
        "tlsServerName": declaration.server.tls_server_name,
        "caDigest": declaration.server.ca_digest,
    }))
    .map_err(|_| ProjectionError::context("cluster identity is not canonical"))?;
    if expected_cluster_identity != declaration.cluster_identity_digest {
        return Err(ProjectionError::context(
            "configured Kubernetes cluster identity digest is inconsistent",
        ));
    }

    let selected_user = named_entry(root.get("users"), user_name, "user")?;
    let output_user = transform_user(selected_user, declaration, &source_path, &allowed_roots)?;
    let context_digest = Digest::of_json(&json!({
        "context": declaration.context,
        "cluster": cluster_name,
        "user": user_name,
        "namespace": declaration.namespace,
        "server": declaration.server,
        "clusterIdentityDigest": declaration.cluster_identity_digest,
        "credentialIdentityDigest": declaration.credential.handle.identity_digest,
    }))
    .map_err(|_| ProjectionError::context("selected context identity is not canonical"))?;

    let mut output = SensitiveJson(json!({
        "apiVersion": "v1",
        "kind": "Config",
        "preferences": {},
        "clusters": [{
            "name": cluster_name,
            "cluster": {
                "server": declaration.server.endpoint,
                "tls-server-name": declaration.server.tls_server_name,
                "certificate-authority-data": STANDARD.encode(&ca),
            }
        }],
        "contexts": [{
            "name": declaration.context,
            "context": {
                "cluster": cluster_name,
                "user": user_name,
                "namespace": declaration.namespace,
            }
        }],
        "users": [{"name": user_name, "user": output_user}],
        "current-context": declaration.context,
    }));
    let project_user_name = format!("spacesuit-{}", declaration.target_id.as_str());
    let project_template = ProjectKubeconfigTemplate {
        value: json!({
            "apiVersion": "v1",
            "kind": "Config",
            "preferences": {},
            "clusters": [{
                "name": cluster_name,
                "cluster": {
                    "server": declaration.server.endpoint,
                    "tls-server-name": declaration.server.tls_server_name,
                    "certificate-authority-data": STANDARD.encode(&ca),
                }
            }],
            "contexts": [{
                "name": declaration.context,
                "context": {
                    "cluster": cluster_name,
                    "user": project_user_name,
                    "namespace": declaration.namespace,
                }
            }],
            "users": [{"name": project_user_name, "user": {}}],
            "current-context": declaration.context,
        }),
    };
    let bytes = serde_json::to_vec(&output.0)
        .map_err(|_| ProjectionError::context("selected kubeconfig cannot be serialized"))?;
    let secret = SecretBytes::new(bytes)
        .map_err(|_| ProjectionError::source("selected kubeconfig is outside its byte bound"))?;
    zeroize_value(&mut input.0);
    zeroize_value(&mut output.0);
    Ok(KubeconfigSnapshot {
        target_id: declaration.target_id.clone(),
        target_path: declaration.target_path.clone(),
        context_digest,
        secret,
        project_template,
    })
}

fn transform_user(
    user: &Map<String, Value>,
    declaration: &KubernetesTargetDeclaration,
    source_path: &Path,
    allowed_roots: &[PathBuf],
) -> Result<Value, ProjectionError> {
    match &declaration.credential.mechanism {
        KubernetesCredentialMechanism::Token => {
            ensure_keys(user, &["token", "tokenFile"])?;
            match (user.get("token"), user.get("tokenFile")) {
                (Some(Value::String(token)), None) if !token.is_empty() => {
                    Ok(json!({"token": token}))
                }
                (None, Some(Value::String(path))) => {
                    let token = read_reference(path, source_path, allowed_roots)?;
                    let token = std::str::from_utf8(&token)
                        .map_err(|_| ProjectionError::source("token file is not UTF-8"))?
                        .trim();
                    if token.is_empty() {
                        return Err(ProjectionError::source("token file is empty"));
                    }
                    Ok(json!({"token": token}))
                }
                _ => Err(ProjectionError::context(
                    "selected token credential is ambiguous or missing",
                )),
            }
        }
        KubernetesCredentialMechanism::ClientCertificate => {
            ensure_keys(
                user,
                &[
                    "client-certificate",
                    "client-certificate-data",
                    "client-key",
                    "client-key-data",
                ],
            )?;
            let certificate = data_or_file(
                user,
                "client-certificate-data",
                "client-certificate",
                source_path,
                allowed_roots,
            )?;
            let key = data_or_file(
                user,
                "client-key-data",
                "client-key",
                source_path,
                allowed_roots,
            )?;
            Ok(json!({
                "client-certificate-data": STANDARD.encode(certificate),
                "client-key-data": STANDARD.encode(key),
            }))
        }
        KubernetesCredentialMechanism::Exec { argv } => {
            ensure_keys(user, &["exec"])?;
            transform_exec(user.get("exec"), Some(argv), declaration)
        }
        KubernetesCredentialMechanism::Cloud => {
            ensure_keys(user, &["exec"])?;
            transform_exec(user.get("exec"), None, declaration)
        }
    }
}

fn transform_exec(
    value: Option<&Value>,
    exact_argv: Option<&Vec<String>>,
    declaration: &KubernetesTargetDeclaration,
) -> Result<Value, ProjectionError> {
    let exec = object(
        value.ok_or_else(|| {
            ProjectionError::context("selected exec credential has no exec configuration")
        })?,
        "selected exec credential is malformed",
    )?;
    ensure_keys(
        exec,
        &[
            "apiVersion",
            "command",
            "args",
            "env",
            "interactiveMode",
            "provideClusterInfo",
            "installHint",
        ],
    )?;
    if exec
        .get("env")
        .and_then(Value::as_array)
        .is_some_and(|env| !env.is_empty())
        || exec.get("interactiveMode").and_then(Value::as_str) == Some("Always")
    {
        return Err(ProjectionError::context(
            "exec credential requests undeclared environment or interaction",
        ));
    }
    let command = text(exec.get("command"), "exec credential command is missing")?;
    if !command.starts_with('/') || command.split('/').any(|part| part == "..") {
        return Err(ProjectionError::context(
            "exec credential command is not an absolute environment tool",
        ));
    }
    let args = exec
        .get("args")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| ProjectionError::context("exec credential argument is not text"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut observed_argv = Vec::with_capacity(args.len() + 1);
    observed_argv.push(command.to_owned());
    observed_argv.extend(args.iter().cloned());
    if let Some(exact_argv) = exact_argv {
        if &observed_argv != exact_argv {
            return Err(ProjectionError::context(
                "exec credential does not match the configured literal argv",
            ));
        }
    } else {
        let helpers: BTreeSet<_> = declaration
            .tools
            .iter()
            .filter(|tool| tool.kind == KubernetesToolKind::ExecAuthHelper)
            .filter_map(|tool| tool.check_argv.first().map(String::as_str))
            .collect();
        if !helpers.contains(command) {
            return Err(ProjectionError::context(
                "cloud credential invokes an undeclared exec-auth helper",
            ));
        }
    }
    Ok(json!({
        "apiVersion": text(exec.get("apiVersion"), "exec credential apiVersion is missing")?,
        "command": command,
        "args": args,
        "interactiveMode": "Never",
        "provideClusterInfo": exec.get("provideClusterInfo").and_then(Value::as_bool).unwrap_or(false),
    }))
}

fn named_entry<'a>(
    value: Option<&'a Value>,
    name: &str,
    kind: &'static str,
) -> Result<&'a Map<String, Value>, ProjectionError> {
    let entries = value
        .and_then(Value::as_array)
        .ok_or_else(|| ProjectionError::context("kubeconfig named-entry list is missing"))?;
    let mut matches = entries.iter().filter_map(|entry| {
        let entry = entry.as_object()?;
        (entry.get("name").and_then(Value::as_str) == Some(name)).then_some(entry)
    });
    let entry = matches
        .next()
        .ok_or_else(|| ProjectionError::context("selected kubeconfig entry is missing"))?;
    if matches.next().is_some() {
        return Err(ProjectionError::context(
            "selected kubeconfig entry name is ambiguous",
        ));
    }
    ensure_keys(entry, &["name", kind])?;
    object(
        entry
            .get(kind)
            .ok_or_else(|| ProjectionError::context("selected kubeconfig entry is malformed"))?,
        "selected kubeconfig entry is malformed",
    )
}

fn data_or_file(
    object: &Map<String, Value>,
    data_key: &str,
    file_key: &str,
    source_path: &Path,
    allowed_roots: &[PathBuf],
) -> Result<Zeroizing<Vec<u8>>, ProjectionError> {
    match (object.get(data_key), object.get(file_key)) {
        (Some(Value::String(data)), None) => {
            let bytes = STANDARD
                .decode(data)
                .map_err(|_| ProjectionError::source("kubeconfig inline data is not base64"))?;
            if bytes.is_empty() {
                return Err(ProjectionError::source("kubeconfig inline data is empty"));
            }
            Ok(Zeroizing::new(bytes))
        }
        (None, Some(Value::String(path))) => read_reference(path, source_path, allowed_roots),
        _ => Err(ProjectionError::context(
            "kubeconfig file and inline data selection is ambiguous or missing",
        )),
    }
}

fn read_reference(
    reference: &str,
    source_path: &Path,
    allowed_roots: &[PathBuf],
) -> Result<Zeroizing<Vec<u8>>, ProjectionError> {
    let reference = PathBuf::from(reference);
    let selected = if reference.is_absolute() {
        reference
    } else {
        source_path
            .parent()
            .ok_or_else(|| ProjectionError::source("kubeconfig source has no parent"))?
            .join(reference)
    };
    let selected = normalize_host_path(selected)?;
    if !allowed_roots.iter().any(|root| selected.starts_with(root)) {
        return Err(ProjectionError::source(
            "kubeconfig referenced file escapes its allowed roots",
        ));
    }
    let secret = read_stable(&selected)
        .map_err(|_| ProjectionError::source("kubeconfig referenced file is unavailable"))?;
    Ok(Zeroizing::new(secret.expose(<[u8]>::to_vec)))
}

fn normalize_host_path(path: PathBuf) -> Result<PathBuf, ProjectionError> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return Err(ProjectionError::source(
                        "host path escapes its selected root",
                    ));
                }
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                normalized.push(component.as_os_str());
            }
        }
    }
    if normalized.is_absolute() {
        Ok(normalized)
    } else {
        Err(ProjectionError::source("host path is not absolute"))
    }
}

fn object<'a>(
    value: &'a Value,
    message: &'static str,
) -> Result<&'a Map<String, Value>, ProjectionError> {
    value
        .as_object()
        .ok_or_else(|| ProjectionError::context(message))
}

fn text<'a>(value: Option<&'a Value>, message: &'static str) -> Result<&'a str, ProjectionError> {
    value
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ProjectionError::context(message))
}

fn ensure_keys(object: &Map<String, Value>, allowed: &[&str]) -> Result<(), ProjectionError> {
    let allowed: BTreeSet<_> = allowed.iter().copied().collect();
    if object.keys().any(|key| !allowed.contains(key.as_str())) {
        Err(ProjectionError::context(
            "selected kubeconfig entry contains undeclared behavior",
        ))
    } else {
        Ok(())
    }
}

struct SensitiveJson(Value);

impl Drop for SensitiveJson {
    fn drop(&mut self) {
        zeroize_value(&mut self.0);
    }
}

fn zeroize_value(value: &mut Value) {
    match value {
        Value::String(value) => value.zeroize(),
        Value::Array(values) => values.iter_mut().for_each(zeroize_value),
        Value::Object(values) => values.values_mut().for_each(zeroize_value),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use serde_json::json;

    use super::capture_kubeconfig;
    use crate::{
        configuration::Digest,
        host_control::{Id, test_support::TestDirectory},
        kubernetes_targets::{
            CredentialProvider, HostPathBase, HostPathSelection, KubernetesBoundaryLimits,
            KubernetesBoundaryNetwork, KubernetesBoundaryPlan, KubernetesBoundaryQuota,
            KubernetesBoundaryRule, KubernetesBoundaryVerb, KubernetesCredentialBinding,
            KubernetesCredentialMechanism, KubernetesProbeImage, KubernetesServerIdentity,
            KubernetesTargetDeclaration, KubernetesTargetKind, KubernetesToolKind,
            KubernetesToolOperation, KubernetesToolSelection, KubernetesVersion,
            KubernetesVersionRange, OpaqueCredentialHandle,
        },
    };

    fn declaration(
        source: &std::path::Path,
        root: &std::path::Path,
    ) -> KubernetesTargetDeclaration {
        let ca_digest = Digest::of_bytes(b"test-ca");
        let tls_server_name = "k3d.example.test".to_owned();
        let cluster_identity_digest = Digest::of_json(&json!({
            "tlsServerName": tls_server_name,
            "caDigest": ca_digest,
        }))
        .unwrap();
        KubernetesTargetDeclaration {
            target_id: Id::new("development").unwrap(),
            kind: KubernetesTargetKind::ExternalK3d,
            source: HostPathSelection {
                base: HostPathBase::Absolute,
                path: source.to_string_lossy().into_owned(),
            },
            allowed_referenced_roots: vec![HostPathSelection {
                base: HostPathBase::Absolute,
                path: root.to_string_lossy().into_owned(),
            }],
            context: "selected".to_owned(),
            namespace: "spacesuit-development".to_owned(),
            target_path: "/home/developer/.kube/config".to_owned(),
            server: KubernetesServerIdentity {
                endpoint: "https://host.docker.internal:6443".to_owned(),
                tls_server_name,
                ca_digest,
            },
            cluster_identity_digest,
            credential: KubernetesCredentialBinding {
                mechanism: KubernetesCredentialMechanism::Token,
                handle: OpaqueCredentialHandle {
                    handle_id: Id::new("credential").unwrap(),
                    provider: CredentialProvider::HostSecretStore,
                    identity_digest: Digest::of_text("credential"),
                },
            },
            version: KubernetesVersionRange::new(
                KubernetesVersion::new("1.30.0").unwrap(),
                KubernetesVersion::new("1.34.0").unwrap(),
            )
            .unwrap(),
            tools: vec![KubernetesToolSelection {
                tool_id: Id::new("kubectl").unwrap(),
                kind: KubernetesToolKind::Kubectl,
                expected_version: KubernetesVersion::new("1.34.1").unwrap(),
                check_argv: vec!["/usr/local/bin/kubectl".to_owned()],
                operations: vec![KubernetesToolOperation::Api],
            }],
            boundary: KubernetesBoundaryPlan {
                probe_image: KubernetesProbeImage {
                    reference: "example.test/spacesuit-kubernetes-probe".to_owned(),
                    digest: Digest::of_text("probe-image"),
                },
                service_account_token_ttl_seconds: 900,
                rules: vec![KubernetesBoundaryRule {
                    api_group: "core".to_owned(),
                    resources: vec!["pods".to_owned()],
                    verbs: vec![KubernetesBoundaryVerb::Get],
                }],
                quota: KubernetesBoundaryQuota {
                    pods: 4,
                    requests_cpu_milli: 1000,
                    limits_cpu_milli: 2000,
                    requests_memory_bytes: 1_073_741_824,
                    limits_memory_bytes: 2_147_483_648,
                    persistent_volume_claims: 0,
                    requests_storage_bytes: 0,
                },
                limits: KubernetesBoundaryLimits {
                    default_request_cpu_milli: 100,
                    default_limit_cpu_milli: 500,
                    maximum_cpu_milli: 1000,
                    default_request_memory_bytes: 134_217_728,
                    default_limit_memory_bytes: 536_870_912,
                    maximum_memory_bytes: 1_073_741_824,
                    default_ephemeral_storage_bytes: 268_435_456,
                    maximum_ephemeral_storage_bytes: 1_073_741_824,
                },
                network: KubernetesBoundaryNetwork {
                    default: "deny".to_owned(),
                    allow_same_namespace_ingress: true,
                    allow_same_namespace_egress: true,
                    allow_cluster_dns: true,
                    egress_cidrs: Vec::new(),
                },
            },
            aks_access: None,
            refresh: "explicit".to_owned(),
            plan_fingerprint: Digest::of_text("plan"),
            target_claim_id_digest: Digest::of_text("claim"),
        }
    }

    fn kubeconfig(ca: serde_json::Value) -> serde_json::Value {
        json!({
            "apiVersion": "v1",
            "kind": "Config",
            "preferences": {},
            "clusters": [
                {"name": "selected-cluster", "cluster": {
                    "server": "https://127.0.0.1:6443",
                    "tls-server-name": "k3d.example.test",
                    "certificate-authority-data": ca
                }},
                {"name": "ambient", "cluster": {
                    "server": "https://ambient.invalid",
                    "certificate-authority-data": STANDARD.encode(b"ambient-ca")
                }}
            ],
            "contexts": [
                {"name": "selected", "context": {
                    "cluster": "selected-cluster",
                    "user": "selected-user",
                    "namespace": "spacesuit-development"
                }},
                {"name": "ambient", "context": {"cluster": "ambient", "user": "ambient"}}
            ],
            "users": [
                {"name": "selected-user", "user": {"token": "selected-token"}},
                {"name": "ambient", "user": {"token": "AMBIENT-SENTINEL"}}
            ],
            "current-context": "ambient"
        })
    }

    #[test]
    fn exact_context_is_narrowed_and_endpoint_is_explicitly_rewritten() {
        let directory = TestDirectory::new();
        let source = directory.path().join("config");
        fs::write(
            &source,
            serde_json::to_vec(&kubeconfig(json!(STANDARD.encode(b"test-ca")))).unwrap(),
        )
        .unwrap();
        let declaration = declaration(&source, directory.path());
        let snapshot =
            capture_kubeconfig(&declaration, directory.path(), directory.path()).unwrap();
        let rendered = snapshot.expose(|bytes| String::from_utf8(bytes.to_vec()).unwrap());
        assert!(rendered.contains("selected-token"));
        assert!(rendered.contains("host.docker.internal:6443"));
        assert!(!rendered.contains("AMBIENT-SENTINEL"));
        assert!(!rendered.contains("ambient.invalid"));
        assert_eq!(snapshot.target_path(), "/home/developer/.kube/config");
        assert!(format!("{snapshot:?}").contains("[REDACTED]"));
    }

    #[test]
    fn referenced_file_escape_is_rejected() {
        let directory = TestDirectory::new();
        let allowed = directory.path().join("allowed");
        fs::create_dir(&allowed).unwrap();
        let source = allowed.join("config");
        let mut config = kubeconfig(json!(STANDARD.encode(b"test-ca")));
        let cluster = &mut config["clusters"][0]["cluster"];
        cluster
            .as_object_mut()
            .unwrap()
            .remove("certificate-authority-data");
        cluster["certificate-authority"] = json!("../outside-ca");
        fs::write(&source, serde_json::to_vec(&config).unwrap()).unwrap();
        fs::write(directory.path().join("outside-ca"), b"test-ca").unwrap();
        let declaration = declaration(&source, &allowed);
        assert!(capture_kubeconfig(&declaration, directory.path(), directory.path()).is_err());
    }
}
