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
│   ├── environment
│   └── contexts
├── credentials
│   ├── secrets
│   └── authentication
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

Most omitted capability families resolve disabled. Host container-engine
access is intentionally different: `capabilities.engines.host.access` must be
explicitly `allow` or `deny`. This prevents the most consequential local grant
from changing because of an image, runtime, or platform default.

The environment-private engine is a separate decision. It can be enabled while
host-engine access remains denied, disabled while host access is allowed, or
combined with either choice. Each outcome has its own reachability and
ownership proof.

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
