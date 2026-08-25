use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::{
    configuration::{
        CaseMode, ConfigurationDocument, Digest, ResolvedPlan, TargetAccess, TargetClaim,
        TargetKind as ClaimTargetKind, compile_target_claims,
    },
    host_control::Id,
};

use super::{
    AksAccessPlan, AksAuthenticationPath, AksEndpointMode, AksRegistryPath, CredentialProvider,
    HostPathSelection, KubernetesBoundaryPlan, KubernetesCredentialBinding,
    KubernetesCredentialMechanism, KubernetesServerIdentity, KubernetesTargetDeclaration,
    KubernetesTargetError, KubernetesTargetKind, KubernetesToolKind, KubernetesToolOperation,
    KubernetesToolSelection, KubernetesVersion, KubernetesVersionRange, OpaqueCredentialHandle,
};

const OWNER_MODULE: &str = "kubernetes-targets";

pub fn kubernetes_target_claims(
    configuration: &ConfigurationDocument,
) -> Result<Vec<TargetClaim>, KubernetesTargetError> {
    Ok(derive(configuration, None)?.1)
}

pub fn compile_kubernetes_targets(
    configuration: &ConfigurationDocument,
    plan: &ResolvedPlan,
) -> Result<Vec<KubernetesTargetDeclaration>, KubernetesTargetError> {
    if !plan.binds_configuration(configuration) {
        return Err(KubernetesTargetError::contract(
            "accepted plan does not bind the Kubernetes target configuration",
        ));
    }
    let (targets, claims) = derive(configuration, Some(plan.fingerprint().clone()))?;
    let expected = compile_target_claims(&claims, &[]).map_err(|_| {
        KubernetesTargetError::contract("Kubernetes target claims are not collision-free")
    })?;
    if expected
        .iter()
        .any(|claim| !plan.target_claims().contains(claim))
    {
        return Err(KubernetesTargetError::contract(
            "accepted plan is missing an exact Kubernetes target claim",
        ));
    }
    Ok(targets)
}

fn derive(
    configuration: &ConfigurationDocument,
    plan_fingerprint: Option<Digest>,
) -> Result<(Vec<KubernetesTargetDeclaration>, Vec<TargetClaim>), KubernetesTargetError> {
    let value = configuration.resolved_value();
    if !enabled(value.pointer("/capabilities"))
        || !enabled(value.pointer("/capabilities/kubernetesIdentity"))
    {
        return Ok((Vec::new(), Vec::new()));
    }

    let capability: RawCapability = serde_json::from_value(
        value
            .pointer("/capabilities/kubernetesIdentity")
            .cloned()
            .ok_or_else(|| KubernetesTargetError::contract("Kubernetes capability is missing"))?,
    )
    .map_err(|_| KubernetesTargetError::contract("Kubernetes capability cannot be compiled"))?;
    let environment_tools = raw_environment_tools(value)?;
    let runtime_user = value
        .pointer("/environment/runtime/user")
        .and_then(Value::as_str)
        .ok_or_else(|| KubernetesTargetError::contract("environment runtime user is missing"))?;
    let plan_fingerprint = plan_fingerprint.unwrap_or_else(|| Digest::of_text("unbound"));

    let mut targets = Vec::with_capacity(capability.contexts.len());
    let mut claims = Vec::with_capacity(capability.contexts.len() * 2);
    for target in capability.contexts {
        let target_id = Id::new(target.id.clone())
            .map_err(|_| KubernetesTargetError::contract("Kubernetes target ID is invalid"))?;
        let target_path = target.target.path.normalized(runtime_user)?;
        let path_claim_id = format!("kubernetes-target:{}:kubeconfig", target_id.as_str());
        claims.push(TargetClaim {
            claim_id: path_claim_id.clone(),
            owner_module: OWNER_MODULE.to_owned(),
            target_kind: ClaimTargetKind::Path,
            normalized_target: target_path.clone(),
            access: TargetAccess::Create,
            case_mode: Some(CaseMode::Sensitive),
        });
        claims.push(TargetClaim {
            claim_id: format!("kubernetes-target:{}:namespace", target_id.as_str()),
            owner_module: OWNER_MODULE.to_owned(),
            target_kind: ClaimTargetKind::Namespace,
            normalized_target: format!(
                "kubernetes:{}:{}",
                target.target.cluster_identity_digest, target.namespace
            ),
            access: TargetAccess::Exclusive,
            case_mode: Some(CaseMode::Sensitive),
        });

        let credential = compile_credential(&target.credential)?;
        let tools = target
            .tools
            .into_iter()
            .map(|selection| {
                let requirement = environment_tools.get(&selection.tool_id).ok_or_else(|| {
                    KubernetesTargetError::tool(
                        "Kubernetes target references an undeclared environment tool",
                    )
                })?;
                Ok(KubernetesToolSelection {
                    tool_id: Id::new(selection.tool_id).map_err(|_| {
                        KubernetesTargetError::tool("Kubernetes tool ID is invalid")
                    })?,
                    kind: selection.kind,
                    expected_version: KubernetesVersion::new(requirement.version.clone())?,
                    check_argv: requirement.check.clone(),
                    operations: selection.operations,
                })
            })
            .collect::<Result<Vec<_>, KubernetesTargetError>>()?;
        let aks_access = target
            .aks_access
            .map(|access| compile_aks_access(access, &credential.handle))
            .transpose()?;
        let version = KubernetesVersionRange::new(
            KubernetesVersion::new(target.version.minimum)?,
            KubernetesVersion::new(target.version.maximum)?,
        )?;
        targets.push(KubernetesTargetDeclaration {
            target_id,
            kind: target.kind,
            source: target.source,
            allowed_referenced_roots: target.allowed_referenced_roots,
            context: target.context,
            namespace: target.namespace,
            target_path,
            server: KubernetesServerIdentity {
                endpoint: target.target.server,
                tls_server_name: target.target.tls_server_name,
                ca_digest: digest(target.target.ca_digest)?,
            },
            cluster_identity_digest: digest(target.target.cluster_identity_digest)?,
            credential,
            version,
            tools,
            boundary: target.boundary,
            aks_access,
            refresh: target.refresh,
            plan_fingerprint: plan_fingerprint.clone(),
            target_claim_id_digest: Digest::of_text(&path_claim_id),
        });
    }
    Ok((targets, claims))
}

fn enabled(value: Option<&Value>) -> bool {
    value
        .and_then(|value| value.get("enabled"))
        .and_then(Value::as_bool)
        == Some(true)
}

fn raw_environment_tools(
    value: &Value,
) -> Result<BTreeMap<String, RawEnvironmentTool>, KubernetesTargetError> {
    value
        .pointer("/environment/tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|tool| {
            let tool: RawEnvironmentTool = serde_json::from_value(tool.clone()).map_err(|_| {
                KubernetesTargetError::contract("environment tool cannot be compiled")
            })?;
            Ok((tool.id.clone(), tool))
        })
        .collect()
}

fn compile_credential(
    raw: &RawCredential,
) -> Result<KubernetesCredentialBinding, KubernetesTargetError> {
    let (mechanism, provider, reference) = match raw {
        RawCredential::Token { credential } => (
            KubernetesCredentialMechanism::Token,
            CredentialProvider::HostSecretStore,
            credential,
        ),
        RawCredential::ClientCertificate { credential } => (
            KubernetesCredentialMechanism::ClientCertificate,
            CredentialProvider::CertificateStore,
            credential,
        ),
        RawCredential::Cloud { credential } => (
            KubernetesCredentialMechanism::Cloud,
            CredentialProvider::CloudIdentity,
            credential,
        ),
        RawCredential::Exec { argv, credential } => (
            KubernetesCredentialMechanism::Exec { argv: argv.clone() },
            CredentialProvider::HostSecretStore,
            credential,
        ),
    };
    Ok(KubernetesCredentialBinding {
        mechanism,
        handle: opaque_handle(reference, provider)?,
    })
}

fn compile_aks_access(
    raw: RawAksAccess,
    credential_handle: &OpaqueCredentialHandle,
) -> Result<AksAccessPlan, KubernetesTargetError> {
    if raw.authentication_path != raw.token_refresh {
        return Err(KubernetesTargetError::auth(
            "AKS token refresh does not match its authentication path",
        ));
    }
    let registry_credential_handle = raw
        .registry_credential
        .as_ref()
        .map(|reference| opaque_handle(reference, CredentialProvider::HostSecretStore))
        .transpose()?;
    let private_endpoint_route_id = raw
        .private_endpoint_route_id
        .map(Id::new)
        .transpose()
        .map_err(|_| KubernetesTargetError::auth("AKS private route ID is invalid"))?;
    Ok(AksAccessPlan {
        authentication_path: raw.authentication_path,
        credential_handle: credential_handle.clone(),
        registry_path: raw.registry_path,
        registry_credential_handle,
        endpoint_mode: raw.endpoint_mode,
        private_endpoint_route_id,
        token_refresh: raw.token_refresh,
    })
}

fn opaque_handle(
    reference: &RawCredentialRef,
    provider: CredentialProvider,
) -> Result<OpaqueCredentialHandle, KubernetesTargetError> {
    let identity_digest = Digest::of_json(&serde_json::json!({
        "kind": reference.kind,
        "id": reference.id,
    }))
    .map_err(|_| KubernetesTargetError::contract("credential identity is not canonical"))?;
    let handle_id = Id::new(format!(
        "k8s-credential-{}",
        &identity_digest.as_str()[7..31]
    ))
    .map_err(|_| KubernetesTargetError::contract("credential handle ID is invalid"))?;
    Ok(OpaqueCredentialHandle {
        handle_id,
        provider,
        identity_digest,
    })
}

fn digest(value: String) -> Result<Digest, KubernetesTargetError> {
    Digest::try_from(value)
        .map_err(|_| KubernetesTargetError::contract("configured digest is invalid"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawCapability {
    #[serde(rename = "enabled")]
    _enabled: bool,
    contexts: Vec<RawTarget>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawTarget {
    id: String,
    kind: KubernetesTargetKind,
    source: HostPathSelection,
    context: String,
    namespace: String,
    allowed_referenced_roots: Vec<HostPathSelection>,
    credential: RawCredential,
    target: RawTargetIdentity,
    version: RawVersionRange,
    tools: Vec<RawToolSelection>,
    boundary: KubernetesBoundaryPlan,
    aks_access: Option<RawAksAccess>,
    refresh: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawTargetIdentity {
    path: RawEnvironmentPath,
    server: String,
    tls_server_name: String,
    ca_digest: String,
    cluster_identity_digest: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawVersionRange {
    minimum: String,
    maximum: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawToolSelection {
    tool_id: String,
    kind: KubernetesToolKind,
    operations: Vec<KubernetesToolOperation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawEnvironmentTool {
    id: String,
    #[serde(rename = "kind")]
    _kind: String,
    version: String,
    check: Vec<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum RawCredential {
    Token {
        credential: RawCredentialRef,
    },
    ClientCertificate {
        credential: RawCredentialRef,
    },
    Cloud {
        credential: RawCredentialRef,
    },
    Exec {
        argv: Vec<String>,
        credential: RawCredentialRef,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawCredentialRef {
    kind: String,
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawAksAccess {
    authentication_path: AksAuthenticationPath,
    registry_path: AksRegistryPath,
    registry_credential: Option<RawCredentialRef>,
    endpoint_mode: AksEndpointMode,
    private_endpoint_route_id: Option<String>,
    token_refresh: AksAuthenticationPath,
}

#[derive(Deserialize)]
#[serde(tag = "base", rename_all = "kebab-case", deny_unknown_fields)]
enum RawEnvironmentPath {
    Workspace { path: String },
    EnvironmentHome { path: String },
    Absolute { path: String },
}

impl RawEnvironmentPath {
    fn normalized(&self, runtime_user: &str) -> Result<String, KubernetesTargetError> {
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

fn join_environment_path(base: &str, path: &str) -> Result<String, KubernetesTargetError> {
    let path = path.replace('\\', "/");
    let mut components = Vec::new();
    for component in path.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                return Err(KubernetesTargetError::contract(
                    "Kubernetes target path contains parent traversal",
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
    if result.starts_with('/') && result != "/" {
        Ok(result)
    } else {
        Err(KubernetesTargetError::contract(
            "Kubernetes target path is not an absolute environment file",
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{compile_kubernetes_targets, kubernetes_target_claims};
    use crate::configuration::{
        ConfigurationDocument, PUBLIC_SCHEMA, compile_test_plan_with_claims,
    };

    fn value() -> Value {
        let schema: Value = serde_json::from_str(PUBLIC_SCHEMA).unwrap();
        let mut value = schema["$defs"]["ConfigurationDocument"]["examples"][0].clone();
        value["environment"]["tools"] = json!([{
            "id": "kubectl",
            "kind": "infrastructure",
            "version": "1.32.2",
            "check": ["/usr/local/bin/kubectl", "version", "--client", "--output=json"]
        }]);
        value["capabilities"]["kubernetesIdentity"] = json!({
            "enabled": true,
            "contexts": [{
                "id": "development",
                "kind": "external-k3d",
                "source": {"base": "project", "path": ".kube/config"},
                "context": "k3d-development",
                "namespace": "spacesuit-development",
                "allowedReferencedRoots": [{"base": "project", "path": ".kube"}],
                "credential": {
                    "kind": "token",
                    "credential": {"kind": "credential", "id": "development-token"}
                },
                "target": {
                    "path": {"base": "environment-home", "path": ".kube/config"},
                    "server": "https://k3d.example.test:6443",
                    "tlsServerName": "k3d.example.test",
                    "caDigest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "clusterIdentityDigest": "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                },
                "version": {"minimum": "1.30.0", "maximum": "1.32.9"},
                "tools": [{"toolId": "kubectl", "kind": "kubectl", "operations": ["api", "apply"]}],
                "boundary": {
                    "probeImage": {
                        "reference": "example.test/spacesuit-kubernetes-probe",
                        "digest": "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
                    },
                    "serviceAccountTokenTtlSeconds": 900,
                    "rules": [{
                        "apiGroup": "core", "resources": ["pods", "services", "configmaps"],
                        "verbs": ["get", "list", "watch", "create", "update", "patch", "delete"]
                    }],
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
                "refresh": "explicit"
            }]
        });
        value
    }

    fn document(value: &Value) -> ConfigurationDocument {
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(value).unwrap()).unwrap()
    }

    #[test]
    fn one_authored_entry_compiles_to_one_exact_target_and_two_claims() {
        let configuration = document(&value());
        let claims = kubernetes_target_claims(&configuration).unwrap();
        assert_eq!(claims.len(), 2);
        let plan = compile_test_plan_with_claims(&configuration, &claims);
        let targets = compile_kubernetes_targets(&configuration, &plan).unwrap();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].target_id.as_str(), "development");
        assert_eq!(targets[0].target_path, "/home/developer/.kube/config");
        assert_eq!(targets[0].tools[0].check_argv[0], "/usr/local/bin/kubectl");
        assert!(format!("{:?}", targets[0]).contains("source: \"[REDACTED]\""));
    }

    #[test]
    fn accepted_plan_must_contain_the_target_claims() {
        let configuration = document(&value());
        let plan = compile_test_plan_with_claims(&configuration, &[]);
        assert!(compile_kubernetes_targets(&configuration, &plan).is_err());
    }

    #[test]
    fn disabled_kubernetes_parent_has_no_effective_target() {
        let mut value = value();
        value["capabilities"]["kubernetesIdentity"]["enabled"] = json!(false);
        let configuration = document(&value);
        assert!(kubernetes_target_claims(&configuration).unwrap().is_empty());
    }
}
