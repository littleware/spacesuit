use serde_json::{Value, json};

pub fn deployment() -> Value {
    let digest = format!("sha256:{}", "a".repeat(64));
    let image = format!("registry.example.test/spacesuit@{digest}");
    let resources = |cpu_request, cpu_limit, memory_request, memory_limit, scratch| {
        json!({
            "cpuRequestMilli": cpu_request, "cpuLimitMilli": cpu_limit,
            "memoryRequestMiB": memory_request, "memoryLimitMiB": memory_limit,
            "ephemeralLimitMiB": scratch,
        })
    };
    json!({
        "schemaVersion": "spacesuit.kubernetes-deployment/v1",
        "runtimeId": "qualification-runtime",
        "systemNamespace": {"name": "spacesuit-system", "uid": "00000000-0000-0000-0000-000000000001"},
        "workloadNamespace": {"name": "spacesuit-workloads", "uid": "00000000-0000-0000-0000-000000000002"},
        "radioEnabled": false,
        "images": {"controller": image},
        "storage": {"className": "qualified-storage", "controllerGiB": 1, "environmentGiB": 1, "sourcesGiB": 1, "reclaimPolicy": "Delete"},
        "network": {
            "ipFamily": "IPv4",
            "podCidrs": [{"family": "ipv4", "address": "10.42.0.0", "prefixLength": 16}],
            "serviceCidrs": [{"family": "ipv4", "address": "10.43.0.0", "prefixLength": 16}],
            "nodeInfrastructureCidrs": [{"family": "ipv4", "address": "172.18.0.0", "prefixLength": 16}],
            "dnsServiceIps": [{"family": "ipv4", "address": "10.43.0.10"}],
            "apiEndpointIps": [{"family": "ipv4", "address": "10.43.0.1"}],
            "metadataIps": []
        },
        "resources": {
            "controller": resources(200, 1000, 256, 1024, 512),
            "environment": resources(500, 2000, 1024, 4096, 2048),
        },
        "quotas": {"maxEnvironments": 32, "maxRunningEnvironments": 16},
        "networkEngine": {
            "namespace": {"name": "spacesuit-engine", "uid": "00000000-0000-0000-0000-000000000003"},
            "image": image, "policyImage": image,
            "namespaceDirectory": "/run/netns", "profileDirectory": "/var/lib/kubelet/seccomp",
            "resources": resources(100, 500, 128, 256, 16),
            "policyResources": resources(50, 250, 64, 128, 16),
            "serviceAccountName": "network-engine"
        },
        "defaultRuntime": {
            "qualificationDigest": digest, "hostUsers": false,
            "seccomp": {"type": "Localhost", "profileName": "spacesuit/codex.json", "profileDigest": digest}
        },
        "workloadServiceAccountName": "environment"
    })
}

pub fn network_request() -> Value {
    let digest = spacesuit_core::configuration::Digest::of_text("test-network-facts");
    let network = deployment()["network"].clone();
    json!({
        "schemaVersion": "spacesuit.namespace-engine/v1", "kind": "request",
        "requestId": "network-request", "runtimeId": "qualification-runtime",
        "workloadNamespaceUid": "00000000-0000-0000-0000-000000000002",
        "engine": {
            "namespaceUid": "00000000-0000-0000-0000-000000000003",
            "podUid": "00000000-0000-0000-0000-000000000004",
            "containerId": "containerd://engine", "incarnationDigest": digest, "nodeName": "node-1"
        },
        "operation": "apply", "desired": {
            "target": {
                "runtimeId": "qualification-runtime", "environmentId": "environment",
                "workloadNamespaceUid": "00000000-0000-0000-0000-000000000002",
                "nodeName": "node-1", "podUid": "00000000-0000-0000-0000-000000000005",
                "containerId": "containerd://environment", "restartCount": 0,
                "admissionNonceDigest": digest, "supervisorIdentityDigest": digest,
                "networkNamespaceIdentityDigest": digest, "interfaceInventoryDigest": digest,
                "podAddresses": [{"family": "ipv4", "address": "10.42.0.5"}], "role": "environment"
            },
            "planFingerprint": digest,
            "plan": {
                "kind": "baseline-isolation", "policyId": "baseline", "provider": "kubernetes-hosting",
                "workloadNamespaceUid": "00000000-0000-0000-0000-000000000002",
                "systemNamespaceUid": "00000000-0000-0000-0000-000000000001",
                "engineNamespaceUid": "00000000-0000-0000-0000-000000000003",
                "origins": [{"originId": "primary", "class": "primary-runtime", "provider": "kubernetes-hosting", "ownershipId": "owner", "controlHandle": "primary-pod"}],
                "protectedAddresses": network["apiEndpointIps"],
                "protectedCidrs": [network["podCidrs"][0], network["serviceCidrs"][0], network["nodeInfrastructureCidrs"][0]],
                "selectedDnsAddresses": network["dnsServiceIps"],
                "privateControlIngress": [], "effectivePolicyDigest": digest, "interfaceInventoryDigest": digest,
                "defaultEgress": "allow-except-protected-targets", "containmentClaim": "none",
                "observationFailure": "block-new-admission-preserve-healthy-work"
            },
            "bindings": {"privateControlIngress": []}, "expectedProgramDigest": digest
        }
    })
}
