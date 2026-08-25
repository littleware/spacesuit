# External Kubernetes targets

Spacesuit lets tools in a local Docker-backed environment work against an
external k3d or AKS development target. The managed workspace, official Codex
app-server/runtime, and primary environment remain local. Kubernetes is not a Spacesuit
environment backend, and Spacesuit does not create an internal cluster.

## Bind one exact target

An external target record binds all of the identity needed to prevent ambient
selection:

- exact API endpoint, TLS server name, CA digest, and cluster identity digest;
- one namespace and opaque credential handle;
- supported Kubernetes version range;
- exact in-environment tool paths, versions, executable digests, and allowed
  operations; and
- for AKS, one authentication path, registry path, public/private endpoint
  mode, and compatible token-refresh path.

The host's current kubeconfig context is never an implicit selector. A context
name alone is insufficient because it can be rebound to another server.
Spacesuit compares the complete target identity before every mutation.

## Project the narrow context

Each authored context entry is the complete external-target declaration. Tool
IDs refer to requirements declared once under `environment.tools`; preflight
resolves and verifies their exact in-environment path, version, and executable
digest.

```yaml
# Schema 1 excerpt; environment and capability fields from one file
environment:
  runtime:
    user: developer
  tools:
    - id: kubectl
      kind: infrastructure
      version: 1.32.2
      check: [/usr/local/bin/kubectl, version, --client, --output=json]
capabilities:
  enabled: true
  privilege:
    enabled: false
    mode: none
  kubernetesIdentity:
    enabled: true
    contexts:
      - id: development
        kind: external-k3d
        source:
          base: host-home
          path: .kube/config
        context: acme-development
        namespace: spacesuit-development
        allowedReferencedRoots:
          - base: host-home
            path: .kube
        credential:
          kind: token
          credential:
            kind: credential
            id: acme-kubernetes-development
        target:
          path:
            base: environment-home
            path: .kube/config
          server: https://k8s.dev.example.test
          tlsServerName: k8s.dev.example.test
          caDigest: sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
          clusterIdentityDigest: sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
        version:
          minimum: 1.30.0
          maximum: 1.32.0
        tools:
          - toolId: kubectl
            kind: kubectl
            operations: [api, apply, exec, logs, port-forward]
        boundary:
          probeImage:
            reference: registry.example.test/development/network-probe
            digest: sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc
          serviceAccountTokenTtlSeconds: 900
          rules:
            - apiGroup: core
              resources: [pods, pods/exec, pods/log, pods/portforward, services, configmaps]
              verbs: [get, list, watch, create, update, patch, delete]
            - apiGroup: apps
              resources: [deployments, replicasets, statefulsets]
              verbs: [get, list, watch, create, update, patch, delete]
          quota:
            pods: 8
            requestsCpuMilli: 2000
            limitsCpuMilli: 4000
            requestsMemoryBytes: 4294967296
            limitsMemoryBytes: 8589934592
            persistentVolumeClaims: 0
            requestsStorageBytes: 0
          limits:
            defaultRequestCpuMilli: 100
            defaultLimitCpuMilli: 500
            maximumCpuMilli: 2000
            defaultRequestMemoryBytes: 134217728
            defaultLimitMemoryBytes: 536870912
            maximumMemoryBytes: 4294967296
            defaultEphemeralStorageBytes: 268435456
            maximumEphemeralStorageBytes: 2147483648
          network:
            default: deny
            allowSameNamespaceIngress: true
            allowSameNamespaceEgress: true
            allowClusterDns: true
            egressCidrs: []
        refresh: explicit
  engines:
    enabled: false
    host:
      access: deny
```

An AKS entry additionally declares `aksAccess`: exactly one authentication
path, registry path, endpoint mode, and matching token-refresh path. A private
endpoint names an existing network-egress route; an opaque registry credential
names a credential reference. These conditional fields are invalid on an
external-k3d entry.

The projected kubeconfig contains only the selected cluster, user, context,
namespace, and permitted referenced material. Paths are relocated into owned
credential storage. Unrelated contexts, users, extensions, and ambient plugin
configuration are excluded. Exec authentication is supported only as a typed
argv plus opaque credential reference; host-resolved or undeclared helpers are
rejected.

The configured kubeconfig or AKS identity is placed only in a root-owned
controller directory inside the selected environment and every controller
command runs as that separate user. Kubernetes target access therefore
requires a non-root project runtime with elevation disabled; configurations
that would let Codex read controller state are rejected. After the boundary,
impersonated RBAC checks, and negative probes pass, Spacesuit requests the
configured short-lived token for its controller-created service account and
publishes a second minimal kubeconfig containing only that namespace-bound
identity. The controller credential is removed rather than exposed to Codex.
Rules contain exact namespaced API groups, resources, and safe verbs; wildcard,
cluster-scoped, boundary-management, bind, escalate, and impersonate authority
are not representable or are rejected during discovery.

`clusterIdentityDigest` is the canonical SHA-256 digest of the configured
`tlsServerName` and `caDigest`; the environment-reachable endpoint remains a
separate exact field so an explicit loopback-to-container endpoint rewrite
does not change cluster identity.

A loopback API endpoint still needs an explicit reachable mechanism from the
environment. Spacesuit never rewrites `127.0.0.1` to a guessed host gateway.
Context refresh is atomic and one-way.

## Preflight before credentials

Ordinary `spacesuit start` completes target preflight and realization before
it reports the environment ready. Preflight verifies:

1. exact target and server identity;
2. API and Kubernetes version compatibility;
3. every selected environment-side tool and executable digest;
4. authentication and token-refresh behavior without exposing secret content;
5. namespace RBAC, admission behavior, and required boundary operations;
6. route, registry, and private-endpoint connectivity;
7. active CNI enforcement and required negative probes; and
8. cleanup support using immutable UID and ownership evidence.

Missing authority is reported as the exact RBAC operation. Spacesuit does not
request cluster administrator as a generic repair. An unsupported CNI,
unverifiable route, changed helper, or ambiguous target closes credential and
work gates.

## Least privilege at the target

The adapter derives a closed set of controller-owned boundary resources from
the accepted plan: namespace, service account, Role, RoleBinding,
ResourceQuota, LimitRange, NetworkPolicy, and bounded probe workload. Project
configuration cannot inject provider-native RBAC, service-account tokens,
privilege, or security-context authority.

Project tools may use kubectl, Helm, kustomize, declared exec-auth helpers,
logs, loopback-only port forwarding, and explicitly selected project tools.
Their effective access is the intersection of projected identity, target RBAC,
admission, namespace, and network policy. Spacesuit cannot make an already
overprivileged external credential least-privileged after delivery.

The adapter does not create a project Pod or Job, PVC, workspace, Codex
app-server/runtime, or session in the target. Its bounded probe workloads exist only to
verify the declared boundary.

## Enforcement, ownership, and cleanup

Target-side probes are governed origins. If RBAC, CNI, route, identity, or tool
evidence becomes unhealthy or uninspectable, new work and credential delivery
close, Codex disconnects, and recovery requires fresh evidence under the same
plan.

Every created boundary object is recorded with exact target, namespace, kind,
name, UID, owner, and plan identities. A replacement object with the same name
is not the owned object. Cleanup requires separate exact authorization and
refuses namespace deletion while any unowned or mismatched object remains.

Ordinary `spacesuit stop` removes the exact recorded Kubernetes resources
before stopping the primary container. Use `spacesuit policy` for effective
authority, `spacesuit status --format json` for environment health, and
`spacesuit doctor inspect` for host and tool prerequisites.

See [network control](network-control.md),
[authentication, secrets, and Git](auth-and-git.md), and
[security limitations](../security/limitations.md).
