# Capability model

`spacesuit.yaml` is the only source that can grant authority. Repository files,
environment variables, command-line selectors, images, and runtime discovery
may influence an operation only within authority already declared there.

## Why a hierarchy

Independent boolean switches are easy to misread and hard to disable safely.
Spacesuit organizes grants into a closed tree:

```text
capabilities
├── hostInputs
│   ├── copied
│   ├── generated
│   ├── liveReadOnly
│   ├── liveWritable
│   └── environment
├── credentials
│   ├── codex
│   ├── git
│   │   └── hosts
│   │       ├── https
│   │       ├── ssh
│   │       └── providerCli
│   ├── contexts
│   │   ├── kubernetes
│   │   └── cloud
│   └── secrets
├── network
│   ├── dns
│   ├── egress
│   └── ingress
├── engines
│   ├── host
│   └── private
│       └── registries
├── privilege
├── devices
├── kubernetesIdentity
└── sharing
    ├── caches
    ├── buildCacheImports
    └── serviceNetworks
```

Disabling a parent makes every descendant effectively disabled. Descendant
configuration is still structurally validated and shown as suppressed, so it
can be reviewed or re-enabled later, but it performs no host read, secret
resolution, runtime discovery, or provider mutation.

An enabled capability that depends on a suppressed sibling or descendant is an
invalid configuration. Spacesuit does not guess whether to re-enable the
dependency or weaken the requested behavior.

## Omission and explicit decisions

The `capabilities` object is required. Its root `enabled` value defaults true
when omitted, which is why focused configuration fragments can begin directly
with one enabled family. Setting the root false suppresses every descendant;
it does not make malformed descendants valid.

Most omitted capability families resolve disabled. Host container-engine
access is intentionally different: `capabilities.engines.host.access` must be
explicitly `allow` or `deny`, even when an ancestor suppresses it. This
prevents the most consequential local grant from changing because of an image,
runtime, or platform default.

The environment-private engine is a separate decision. It can be enabled while
host-engine access remains denied, disabled while host access is allowed, or
combined with either choice. Each outcome has its own reachability and
ownership proof. `private` describes ownership and scope, not the daemon's
privilege level: a request selects either a supported rootless mechanism or a
privileged mechanism backed by a separate privilege grant and explicit
acknowledgement of outer privilege. A runtime cannot silently substitute
between them.

## From configuration to proof

For each capability Spacesuit records distinct stages:

| Stage | Meaning |
| --- | --- |
| Configured | The owner-authored value and its position in the hierarchy |
| Requested | The authority needed by the selected operation |
| Effective | The request after ancestor suppression, defaults, and conflicts |
| Realized | The exact resource, rule, path, endpoint, or identity created by the runtime |
| Verified | Current inspection and active-probe evidence for the claim |
| Residual | Authority or uncertainty that remains even when behavior is correct |

The persisted plan contains public codes, canonical capability paths, typed
component digests, and redacted or digest-only identities. Raw secrets, secret
hashes, host-private paths, generated content, and credential values are not
part of the plan fingerprint.

## Global target claims

Capabilities often converge on the same concrete target: a path, port, socket,
namespace, resource name, or service. Spacesuit normalizes all claims together
and rejects exact duplicates, case-equivalent collisions, ancestor/descendant
path overlaps, reserved targets, and incompatible automatic allocations.

This check is independent of YAML ordering. Moving two conflicting entries
around cannot change the result.

## Sharing without hidden authority

Caches, build-cache imports, and service networks are private unless the
environment record references a named active leaf under `capabilities.sharing`.
The cache or service definition cannot create the grant itself and cannot carry
a raw provider share identifier. Disabling `sharing` suppresses all referenced
leaves and creates no provider effect.

## Runtime feasibility

Runtime and target observations are facts, not authority. The compiler compares
the effective request with fresh typed observations before mutation. Missing,
stale, contradictory, unsupported, or unverifiable facts reject the operation.

A runtime cannot satisfy a denied host engine by substituting a proxy, private
engine, alternate socket, or credential. A network adapter cannot satisfy a
route denial with documentation. A target adapter cannot select an ambient
context when an explicit identity is missing.

## Briefing without authority

The optional `environment.briefing` record controls delivery of redacted
environment context; it is not a capability leaf. Spacesuit derives human- and
machine-readable manifests from the resolved plan after validation. They
identify the environment, workspace and resolved ref, tool-check results,
services, durability, and effective capability summary without credential or
secret source names, secret values, or host paths.

Environment-side CLIs discover the controller-owned human and machine
manifests through `SPACESUIT_CONTEXT` and `SPACESUIT_CONTEXT_JSON`. Native
Codex receives a short pointer through an official supported
additional-instructions or configuration surface; Spacesuit does not edit
repository `AGENTS.md`. A required delivery fails closed when the selected
Codex release has no recognized compatible surface. Best-effort delivery
reports that omission without failing the otherwise valid environment.
Neither mode can add a grant or weaken the authority report.

## External target declarations

`targets` is a separate top-level, closed configuration subtree. It describes
external systems by stable identity; it does not grant access to them. V1
accepts typed entries under `targets.kubernetes`. Each entry names the exact
server and cluster identity, namespace boundary, controller RBAC contract, and
network-enforcement requirements.

Using a declared target still requires the matching credential-context,
network, and Kubernetes-identity leaves in the capability tree. An unused
target declaration performs no source read, credential projection, route
creation, or target API call. No target entry can select a backend or move the
environment, workspace, Codex harness, or session out of the local Docker
environment.

## Live writable host inputs

`hostInputs.liveWritable` is the explicit high-risk exception to the normal
one-way input model. Each item names one exact host source, one environment
target, and `acknowledgeHostMutation: true`. A process in any governed workload
origin that receives the item can create, modify, rename, or delete host
content inside that source.

The resolved plan and authority report identify the writable grant, its
redacted source identity, environment target, lifetime, runtime mechanism, and
residual authority. The backend must prove that the realized mapping is no
broader than the configured source. Admission includes negative write probes
against controller-owned undeclared, adjacent, and live-read-only canaries from
every applicable workload origin. If exact scope, read-only neighbors, or
origin coverage cannot be inspected and proved, the request fails closed
before attachment or credential delivery.

The host checkout cannot be mapped as `/workspace`, even through this leaf.
Writable inputs are for deliberately selected exchange or output locations,
not a way to replace the managed durable workspace.

## Changing authority

A plan diff classifies changes before apply:

- no-effect and metadata-only changes;
- additive grants or broader targets;
- revocations and narrower targets;
- recreate or migration requirements;
- destructive state effects; and
- unsupported or unverifiable transitions.

New credentials and work remain gated until the changed plan is realized and
verified. Revoked authority is removed before the environment resumes.

See the [configuration reference](../reference/configuration.md),
[host integration](../guides/host-integration.md), and
[security model](../security/model.md).
