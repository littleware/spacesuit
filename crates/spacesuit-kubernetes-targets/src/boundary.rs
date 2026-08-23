use serde_json::{Value, json};
use spacesuit_core::{
    configuration::Digest,
    host_control::Id,
    kubernetes_targets::{
        KubernetesBoundaryKind, KubernetesBoundaryResourceHandle, KubernetesTargetDeclaration,
        KubernetesTargetError,
    },
    network_control::CidrNetwork,
};

pub(crate) struct BoundaryManifest {
    pub kind: KubernetesBoundaryKind,
    pub resource: &'static str,
    pub name: String,
    pub namespace: Option<String>,
    pub value: Value,
}

pub(crate) struct ObservedBoundaryResource {
    pub handle: KubernetesBoundaryResourceHandle,
    pub resource: &'static str,
    pub name: String,
    pub namespace: Option<String>,
    pub uid: String,
}

pub(crate) fn manifests(
    declaration: &KubernetesTargetDeclaration,
    operation_id: &str,
) -> Result<Vec<BoundaryManifest>, KubernetesTargetError> {
    let suffix = &declaration.plan_fingerprint.as_str()[7..31];
    let principal = format!("spacesuit-{suffix}");
    let namespace = declaration.namespace.clone();
    let rules = declaration
        .boundary
        .rules
        .iter()
        .map(|rule| {
            json!({
                "apiGroups": [if rule.api_group == "core" { "" } else { &rule.api_group }],
                "resources": rule.resources,
                "verbs": rule.verbs,
            })
        })
        .collect::<Vec<_>>();
    let quota = &declaration.boundary.quota;
    let limits = &declaration.boundary.limits;

    let mut values = vec![
        manifest(
            declaration,
            operation_id,
            KubernetesBoundaryKind::Namespace,
            "namespaces",
            "v1",
            "Namespace",
            namespace.clone(),
            None,
            None,
        )?,
        manifest(
            declaration,
            operation_id,
            KubernetesBoundaryKind::ServiceAccount,
            "serviceaccounts",
            "v1",
            "ServiceAccount",
            principal.clone(),
            Some(namespace.clone()),
            Some(json!({"automountServiceAccountToken": false})),
        )?,
        manifest(
            declaration,
            operation_id,
            KubernetesBoundaryKind::Role,
            "roles.rbac.authorization.k8s.io",
            "rbac.authorization.k8s.io/v1",
            "Role",
            principal.clone(),
            Some(namespace.clone()),
            Some(json!({"rules": rules})),
        )?,
        manifest(
            declaration,
            operation_id,
            KubernetesBoundaryKind::RoleBinding,
            "rolebindings.rbac.authorization.k8s.io",
            "rbac.authorization.k8s.io/v1",
            "RoleBinding",
            principal.clone(),
            Some(namespace.clone()),
            Some(json!({
                "roleRef": {"apiGroup": "rbac.authorization.k8s.io", "kind": "Role", "name": principal},
                "subjects": [{"kind": "ServiceAccount", "name": principal, "namespace": namespace}],
            })),
        )?,
        manifest(
            declaration,
            operation_id,
            KubernetesBoundaryKind::ResourceQuota,
            "resourcequotas",
            "v1",
            "ResourceQuota",
            principal.clone(),
            Some(namespace.clone()),
            Some(json!({"spec": {"hard": {
                "pods": quota.pods.to_string(),
                "requests.cpu": cpu_quantity(quota.requests_cpu_milli),
                "limits.cpu": cpu_quantity(quota.limits_cpu_milli),
                "requests.memory": quota.requests_memory_bytes.to_string(),
                "limits.memory": quota.limits_memory_bytes.to_string(),
                "persistentvolumeclaims": quota.persistent_volume_claims.to_string(),
                "requests.storage": quota.requests_storage_bytes.to_string(),
            }}})),
        )?,
        manifest(
            declaration,
            operation_id,
            KubernetesBoundaryKind::LimitRange,
            "limitranges",
            "v1",
            "LimitRange",
            principal.clone(),
            Some(namespace.clone()),
            Some(json!({"spec": {"limits": [{
                "type": "Container",
                "defaultRequest": {
                    "cpu": cpu_quantity(limits.default_request_cpu_milli),
                    "memory": limits.default_request_memory_bytes.to_string(),
                    "ephemeral-storage": limits.default_ephemeral_storage_bytes.to_string(),
                },
                "default": {
                    "cpu": cpu_quantity(limits.default_limit_cpu_milli),
                    "memory": limits.default_limit_memory_bytes.to_string(),
                },
                "max": {
                    "cpu": cpu_quantity(limits.maximum_cpu_milli),
                    "memory": limits.maximum_memory_bytes.to_string(),
                    "ephemeral-storage": limits.maximum_ephemeral_storage_bytes.to_string(),
                },
            }]}})),
        )?,
        manifest(
            declaration,
            operation_id,
            KubernetesBoundaryKind::NetworkPolicy,
            "networkpolicies.networking.k8s.io",
            "networking.k8s.io/v1",
            "NetworkPolicy",
            format!("{principal}-deny"),
            Some(namespace.clone()),
            Some(json!({"spec": {
                "podSelector": {},
                "policyTypes": ["Ingress", "Egress"],
            }})),
        )?,
    ];

    let network = &declaration.boundary.network;
    let mut ingress = Vec::new();
    if network.allow_same_namespace_ingress {
        ingress.push(json!({"from": [{"podSelector": {}}]}));
    }
    let mut egress = Vec::new();
    if network.allow_same_namespace_egress {
        egress.push(json!({"to": [{"podSelector": {}}]}));
    }
    if network.allow_cluster_dns {
        egress.push(json!({
            "to": [{
                "namespaceSelector": {"matchLabels": {
                    "kubernetes.io/metadata.name": "kube-system",
                }},
                "podSelector": {"matchLabels": {"k8s-app": "kube-dns"}},
            }],
            "ports": [
                {"protocol": "UDP", "port": 53},
                {"protocol": "TCP", "port": 53},
            ],
        }));
    }
    for cidr in &network.egress_cidrs {
        egress.push(json!({"to": [{"ipBlock": {"cidr": cidr_text(cidr)}}]}));
    }
    if !ingress.is_empty() || !egress.is_empty() {
        let mut spec = json!({"podSelector": {}, "policyTypes": ["Ingress", "Egress"]});
        spec["ingress"] = Value::Array(ingress);
        spec["egress"] = Value::Array(egress);
        values.push(manifest(
            declaration,
            operation_id,
            KubernetesBoundaryKind::NetworkPolicy,
            "networkpolicies.networking.k8s.io",
            "networking.k8s.io/v1",
            "NetworkPolicy",
            format!("{principal}-allow"),
            Some(namespace),
            Some(json!({"spec": spec})),
        )?);
    }
    Ok(values)
}

pub(crate) fn probe_manifests(
    declaration: &KubernetesTargetDeclaration,
    operation_id: &str,
    service_account: &str,
    image: &str,
) -> Result<Vec<BoundaryManifest>, KubernetesTargetError> {
    let suffix = &operation_id[operation_id.len().saturating_sub(16)..];
    ["source", "peer"]
        .into_iter()
        .map(|role| {
            manifest(
                declaration,
                operation_id,
                KubernetesBoundaryKind::ProbeWorkload,
                "pods",
                "v1",
                "Pod",
                format!("spacesuit-probe-{role}-{suffix}"),
                Some(declaration.namespace.clone()),
                Some(json!({"spec": {
                    "automountServiceAccountToken": false,
                    "serviceAccountName": service_account,
                    "restartPolicy": "Never",
                    "containers": [{
                        "name": "probe",
                        "image": image,
                        "imagePullPolicy": "IfNotPresent",
                        "command": ["/usr/bin/sleep"],
                        "args": ["300"],
                        "securityContext": {
                            "allowPrivilegeEscalation": false,
                            "capabilities": {"drop": ["ALL"], "add": ["NET_RAW"]},
                            "runAsNonRoot": true,
                            "runAsUser": 1000,
                            "runAsGroup": 1000,
                            "readOnlyRootFilesystem": true,
                            "seccompProfile": {"type": "RuntimeDefault"},
                        },
                    }],
                }})),
            )
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn manifest(
    declaration: &KubernetesTargetDeclaration,
    operation_id: &str,
    boundary_kind: KubernetesBoundaryKind,
    resource: &'static str,
    api_version: &'static str,
    kubernetes_kind: &'static str,
    name: String,
    namespace: Option<String>,
    body: Option<Value>,
) -> Result<BoundaryManifest, KubernetesTargetError> {
    let body = body.unwrap_or_else(|| json!({}));
    let spec_digest = Digest::of_json(&body)
        .map_err(|_| KubernetesTargetError::contract("boundary object is not canonical"))?;
    let mut value = json!({
        "apiVersion": api_version,
        "kind": kubernetes_kind,
        "metadata": {
            "name": name,
            "annotations": {
                "dev.spacesuit.io/owner": declaration.target_claim_id_digest,
                "dev.spacesuit.io/plan": declaration.plan_fingerprint,
                "dev.spacesuit.io/target": declaration.target_id,
                "dev.spacesuit.io/operation": operation_id,
                "dev.spacesuit.io/spec": spec_digest,
            },
            "labels": {"app.kubernetes.io/managed-by": "spacesuit"},
        },
    });
    if let Some(namespace) = &namespace {
        value["metadata"]["namespace"] = json!(namespace);
    }
    merge_object(&mut value, body)?;
    Ok(BoundaryManifest {
        kind: boundary_kind,
        resource,
        name,
        namespace,
        value,
    })
}

fn merge_object(target: &mut Value, source: Value) -> Result<(), KubernetesTargetError> {
    let target = target
        .as_object_mut()
        .ok_or_else(|| KubernetesTargetError::contract("boundary object is malformed"))?;
    let source = source
        .as_object()
        .ok_or_else(|| KubernetesTargetError::contract("boundary body is malformed"))?;
    target.extend(
        source
            .iter()
            .map(|(key, value)| (key.clone(), value.clone())),
    );
    Ok(())
}

pub(crate) fn observe(
    declaration: &KubernetesTargetDeclaration,
    manifest: &BoundaryManifest,
    observed: &Value,
) -> Result<ObservedBoundaryResource, KubernetesTargetError> {
    if !contains(observed, &manifest.value) {
        return Err(KubernetesTargetError::boundary(
            "admission changed a required Kubernetes boundary semantic",
        ));
    }
    let uid = observed
        .pointer("/metadata/uid")
        .and_then(Value::as_str)
        .filter(|uid| !uid.is_empty())
        .ok_or_else(|| KubernetesTargetError::partial("created boundary object has no UID"))?
        .to_owned();
    let receipt_digest = Digest::of_json(&json!({
        "target": declaration.target_id,
        "namespace": manifest.namespace,
        "resource": manifest.resource,
        "name": manifest.name,
        "uid": uid,
        "owner": declaration.target_claim_id_digest,
        "plan": declaration.plan_fingerprint,
    }))
    .map_err(|_| KubernetesTargetError::contract("boundary receipt is not canonical"))?;
    let resource_id = Id::new(format!("k8s-resource-{}", &receipt_digest.as_str()[7..31]))
        .map_err(|_| KubernetesTargetError::contract("boundary receipt ID is invalid"))?;
    Ok(ObservedBoundaryResource {
        handle: KubernetesBoundaryResourceHandle {
            resource_id,
            target_id: declaration.target_id.clone(),
            namespace_digest: Digest::of_text(
                manifest
                    .namespace
                    .as_deref()
                    .unwrap_or(&declaration.namespace),
            ),
            api_version: manifest
                .value
                .get("apiVersion")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            kind: manifest.kind,
            name_digest: Digest::of_text(&manifest.name),
            uid_digest: Digest::of_text(&uid),
            owner_digest: declaration.target_claim_id_digest.clone(),
            plan_fingerprint: declaration.plan_fingerprint.clone(),
            receipt_digest,
        },
        resource: manifest.resource,
        name: manifest.name.clone(),
        namespace: manifest.namespace.clone(),
        uid,
    })
}

fn contains(observed: &Value, expected: &Value) -> bool {
    match (observed, expected) {
        (Value::Object(observed), Value::Object(expected)) => expected
            .iter()
            .all(|(key, value)| observed.get(key).is_some_and(|item| contains(item, value))),
        (Value::Array(observed), Value::Array(expected)) => {
            observed.len() == expected.len()
                && observed
                    .iter()
                    .zip(expected)
                    .all(|(left, right)| contains(left, right))
        }
        _ => observed == expected,
    }
}

fn cidr_text(cidr: &CidrNetwork) -> String {
    match cidr {
        CidrNetwork::Ipv4 {
            address,
            prefix_length,
        } => format!("{address}/{prefix_length}"),
        CidrNetwork::Ipv6 {
            address,
            prefix_length,
        } => format!("{address}/{prefix_length}"),
    }
}

fn cpu_quantity(milli: u64) -> String {
    if milli.is_multiple_of(1000) {
        (milli / 1000).to_string()
    } else {
        format!("{milli}m")
    }
}
