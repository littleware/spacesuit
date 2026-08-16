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

The authored capability selects the kubeconfig source, one named context,
allowed roots for referenced files, one credential mechanism, the exact
environment destination, expected server and TLS name, and refresh trigger:

```yaml
# Schema 1 excerpt: $defs/CapabilitiesTree
capabilities:
  enabled: true
  kubernetesIdentity:
    enabled: true
    contexts:
      - id: development
        source:
          base: host-home
          path: .kube/config
        context: acme-development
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
        refresh: explicit
  engines:
    enabled: false
    host:
      access: deny
```

The projected kubeconfig contains only the selected cluster, user, context,
namespace, and permitted referenced material. Paths are relocated into owned
credential storage. Unrelated contexts, users, extensions, and ambient plugin
configuration are excluded. Exec authentication is supported only as a typed
argv plus opaque credential reference; host-resolved or undeclared helpers are
rejected.

A loopback API endpoint still needs an explicit reachable mechanism from the
environment. Spacesuit never rewrites `127.0.0.1` to a guessed host gateway.
Context refresh is atomic and one-way.

## Preflight before credentials

Run the `spacesuit k8s-target preflight` operation before target access.
Preflight verifies:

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

The closed operation family is `spacesuit k8s-target` with `preflight`,
`status`, `reconcile`, `inspect`, and `remove`. Use `spacesuit policy` for
effective authority, `spacesuit status --format json` for environment health,
and `spacesuit doctor inspect` for host and tool prerequisites.

See [network control](network-control.md),
[authentication, secrets, and Git](auth-and-git.md), and
[security limitations](../security/limitations.md).
