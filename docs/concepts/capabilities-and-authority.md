# Capabilities and authority

`spacesuit.yaml` is the only source that can grant authority. Repository files,
environment variables, command-line selectors, images, Dev Container and
Compose metadata, runtime discovery, Slack messages, and model output can act
only within the already accepted plan.

## One closed hierarchy

Capabilities form a typed tree:

```text
capabilities
|-- hostInputs
|   |-- copied
|   |-- generated
|   |-- liveReadOnly
|   |-- environment
|   `-- contexts
|-- credentials
|   |-- secrets
|   `-- authentication
|-- network
|   |-- dns
|   |-- egress
|   `-- ingress
|-- engines
|   |-- host
|   `-- private
|-- privilege
|   |-- mode
|   `-- runtime
|-- devices
|   |-- items
|   `-- gpus
|-- kubernetesIdentity
|   `-- contexts
|-- sharing
|   |-- caches
|   |-- buildCacheImports
|   `-- serviceNetworks
`-- radio
```

Every capability object declares `enabled`. A disabled ancestor makes its
complete subtree ineffective. Descendant syntax is still validated and shown
as suppressed, but Spacesuit performs no host read, secret resolution, network
discovery, provider mutation, or credential delivery for it.

An active capability that depends on a disabled or missing sibling is invalid.
Spacesuit does not re-enable a dependency or approximate the request.

## Explicit consequential decisions

Omitted optional families add no authority. Host-engine access is always an
explicit `deny`, `mediated`, or `raw` when the engine family is active. A mounted socket,
Docker environment variable, installed client, selected runtime, or ambient
context cannot make that decision.

The generated initialization file itself explicitly selects raw access to the selected host
container engine. It is an authored broad grant, not an ambient default, and
the authority report identifies its source and host-administrative residual
authority. A strict configuration explicitly denies host access and carries no
host endpoint. `mediated` is a separate closed native Spacesuit interface, not
a Docker API or socket proxy. It validates and enrolls each child before start
while every raw engine transport remains unreachable. A denial is verified
against every applicable workload origin before Spacesuit makes a containment
claim.

The environment-private engine is separate. Its rootless or privileged
realization, storage driver and snapshotter, resources, registries, durability,
and outer privilege are typed and reported. A backend cannot silently
substitute between mechanisms.

Radio is also an explicit opt-in leaf. Enabling it permits the trusted host
Radio controller's native Rust client to use the pinned environment
app-server's closed accepted surface. It does not add a Slack route or token
to the environment and does not grant policy, lifecycle, outer approval,
secret, engine, or Kubernetes authority.

## From configuration to proof

Spacesuit keeps these states distinct:

| State | Meaning |
| --- | --- |
| Configured | The exact owner-authored value in the hierarchy |
| Requested | The subset required by the selected operation |
| Effective | The request after ancestor suppression, defaults, and conflict checks |
| Realized | The exact path, rule, endpoint, identity, or resource created by the provider |
| Verified | Current inspection and active-probe evidence |
| Residual | Authority or uncertainty that still exists when realization is correct |

The persisted resolved plan uses canonical paths, typed component identities,
public codes, and redacted references. It does not contain secret values,
secret hashes, private file contents, Slack tokens, or unbounded user content.

## Collisions and ownership

Capabilities can converge on the same concrete target: a path, port, socket,
namespace, service, device, cache, or provider resource. Spacesuit normalizes
the complete request and rejects duplicates, case-equivalent collisions,
ancestor/descendant path overlaps, reserved targets, and incompatible automatic
allocations independent of YAML order.

Caches, build-cache imports, and service networks remain private unless both
the consumer and an enabled named sharing grant agree. Matching names or
repository URLs never create sharing. A managed shared registry is not part of
the first-version contract.

## Host inputs

V1 permits copied, generated, context-derived, environment-derived, and live
read-only inputs. It has no live writable host projection. `/workspace` is
always managed durable state, never a host-checkout bind, copy, import, or
synchronization path.

A live read-only input is accepted only when the selected runtime proves the
exact source cannot be written from every governed workload origin. Otherwise
the request fails before attachment or sensitive delivery.

## Credentials and routes

Credentials declare their source, exact consumer, delivery channel, and
lifetime. Network access declares its destination and applicable workload
origins. One never implies the other: a credential without its route is
unusable, and a route without a credential remains unauthenticated.

Host-side Git and context acquisition, command-backed secrets, credential
managers, standard input, opaque files, environment delivery, and forwarding
all retain distinct behavior. Literal plaintext secrets in configuration are
invalid.

## Runtime feasibility and enforcement health

Discovery returns facts, not grants. The compiler compares the effective plan
with fresh host, runtime, and target observations before mutation. Missing,
stale, contradictory, unsupported, or unverifiable facts fail closed.

For every denial claim, Spacesuit tests all applicable workload origins: the
main runtime, project services, builds, private-engine containers, registry
clients, and owned external-target probes. If enforcement later becomes
unhealthy, affected work is quiesced and new sensitive delivery stops until
the unchanged plan is realized and verified again.

For a verified restricted local project, one persistent primary environment
container runs behind an externally installed kernel guard. A pinned temporary
helper installs and proves that guard while project execution and credentials
remain blocked, then exits and is removed. The admitted environment has no
capability, device, engine endpoint, writable state, or namespace operation
that can change it. Policy DNS and the pass-through gateway stay in the native
host controller, so no persistent firewall sidecar is required.

## Changing authority

Before a change applies, the policy diff classifies no-effect metadata,
additive or broadened grants, revocations, recreate and migration requirements,
destructive state effects, and unsupported transitions. New authority and
credentials remain gated until the new plan is proven. Revoked authority is
removed before work resumes.

See the [configuration reference](../reference/configuration.md), [host
integration](../guides/host-integration.md), [authority
guarantees](../security/authority-guarantees.md), and [security
model](../security/model.md).
