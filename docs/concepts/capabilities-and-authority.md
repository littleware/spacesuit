# Capabilities and authority

`.devcontainer/spacesuit.yaml` is the project's durable authority source.
Explicit `launch` overrides are owner-authored changes for one
invocation and pass through the same schema and policy compiler. Repository
instructions, images, Dev Containers metadata, runtime discovery, Slack
messages, and model output cannot grant anything beyond that accepted input.

## User-facing choices

The project file keeps authority close to the feature that needs it:

- `mounts`, `seed`, `environment`, `spacesuit_context.injection`, and `skills`
  select project or host inputs;
- `authentication`, `git`, and token references select identity material;
- `network` selects ordinary connectivity or an exact default-deny program;
- `container.engine` selects raw, denied, and optional private-engine access;
- `container.gpu` selects an explicit device grant;
- `kubeconfig` selects one host-cluster projection; and
- `radio` opts the project into the host-side Radio transport.

Omitted optional sections add no authority except documented ordinary defaults:
networking is `default-allow` and host-engine access is `raw`. Both defaults
are visible in the resolved policy. A restricted project explicitly selects
`network.mode: default-deny` and `container.engine.host: deny`.

Host-engine access applies to Docker runtimes. Kubernetes provides no
container-engine access and reports normal-mode engine requests as ineffective.

The compiler expands these settings into the typed internal plan used by every
runtime path. Users do not maintain a second capability tree or provider
schema.

## From configuration to proof

Spacesuit keeps these states distinct:

| State | Meaning |
| --- | --- |
| Configured | The exact project value and invocation override |
| Requested | The subset needed by the selected operation |
| Effective | The request after defaults, dependencies, and conflicts |
| Realized | What the selected provider reports it created or denied |
| Verified | Current inspection and active-probe results |
| Residual | Authority or uncertainty that remains |

Missing, stale, contradictory, unsupported, or unverifiable provider facts
stop work before sensitive delivery. A requested denial alone is never
reported as enforced.

The persisted plan uses typed identities and redacted references. It does not
contain secret values, secret hashes, private file contents, Slack tokens, or
unbounded user content.

## Consequential decisions

Raw host-engine access is broad host-administrative authority. A process that
controls it can create workloads with other mounts, networks, and privileges,
so Spacesuit makes no containment claim for that configuration. `deny`
provides no host endpoint. An optional private engine is independent and has
its own durability and resource limits.

GPU access is also independent. A supported project must name its vendor and
devices; Spacesuit never infers a device grant merely because hardware exists.

`default-deny` networking retains the exact required model endpoint and any
enabled Radio route, then adds only configured DNS, egress, and ingress. A
configuration that prevents the agent from reaching its selected model is not
accepted as a useful successful environment.

Radio runs in the trusted installation-scoped Hub container. Its Slack
credentials and connection do not become project-container secrets or a
general Slack egress route.

## Host inputs and credentials

Copied and generated inputs are one-way snapshots. Read-only and read-write
mounts are distinct explicit grants to exact normalized host paths. Workspace
state remains a managed volume rather than an implicit bind of the host
checkout.

Credentials declare their source and consumer. Network routes declare their
destination. One never implies the other. A credential without its route is
unusable; a route without a credential remains unauthenticated.

Targets are normalized before publication. Duplicate, case-equivalent,
ancestor/descendant, reserved, or otherwise conflicting paths fail independent
of YAML order.

## Changing authority

A changed project file or invocation override produces a deterministic plan.
If it removes or changes realized authority, new work remains closed until the
old effect is withdrawn and the new plan is realized and verified. Spacesuit
does not silently preserve a broader previous grant.

Use `spacesuit policy` for the redacted configured/effective/realized view and
`spacesuit status --format json` for current environment and enforcement
state.

See the [configuration reference](../reference/configuration.md), [host
integration](../guides/host-integration.md), [authority
guarantees](../security/authority-guarantees.md), and [security
model](../security/model.md).
