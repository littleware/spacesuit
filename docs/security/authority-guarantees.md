# Authority guarantees

This page states what an accepted Spacesuit plan means. The guarantees apply
only to supported host, runtime, image, Codex, and target combinations whose
required verification is current.

## The only grant source

One strictly validated `.devcontainer/spacesuit.yaml` document plus explicit
typed invocation overrides is the source of outer
authority. A CLI option, environment variable, repository file, instruction,
hook, image default, Dev Container or Compose field, discovered context, Slack
message, model response, or provider event cannot create or broaden a grant.

Disabled ancestors make all descendants ineffective. Unknown fields,
duplicate keys, ambiguous identities, conflicting targets, unsupported
requests, and unverifiable denials fail before sensitive work is admitted.

## Requested is not enforced

Spacesuit distinguishes configured, requested, effective, realized, verified,
and residual authority. A request is never called enforced merely because it
appears in configuration or because a provider accepted a create call.

For a denial claim, trusted outer controls must:

1. represent the exact request without silent substitution;
2. expose enough state to inspect the realized result;
3. cover every applicable workload origin;
4. pass required allow and negative probes; and
5. remain healthy while protected work and credentials are active.

Loss of enforcement health closes new admission and sensitive delivery and
quiesces affected work until the unchanged plan is proven again.

## One persistent environment, outer enforcement

The ordinary restricted realization contains one persistent primary project
environment container. No persistent controller, firewall, DNS, gateway, or
engine mediation sidecar container is part of that control plane.

On a required local backend, the primary container is created with project
execution blocked. A short-lived setup instance of the selected project image joins its network
namespace, installs and verifies the complete namespace-scoped kernel policy,
drops every handle, exits, and is removed before Codex, project code, or
credentials are admitted. The environment has no `NET_ADMIN`, `NET_RAW`, BPF,
`SYS_ADMIN`, namespace-entry authority, TUN/TAP device, raw engine endpoint,
writable enforcement state, or inherited helper handle that could alter the
result.

Policy-aware DNS, any pass-through gateway, admission health, and the protected
Remote tunnel run in one bounded per-project native host controller process or
provider-plane facilities. Hostname routes traverse
that policy gateway. Direct upstream packets are allowed only for explicit IP
or CIDR grants. Every restart or recreated namespace returns to closed
admission and repeats the setup and proof transaction. A required provider
cell that cannot prove this boundary fails. Loss of a controller, resolver,
gateway, inspector, or health path leaves the packet data plane default-deny or
removes connectivity.

## Workspace and host separation

`/workspace` is Spacesuit-owned managed state. It is never the host checkout,
a host bind, a copied checkout, or a live writable projection. Other exact host
paths may be explicitly mounted read-only or read-write. Copied, generated,
context-derived, and environment-derived inputs remain one-way. Results also
leave through explicit owned export or result-delivery operations.

## Credentials and network

Every credential has an exact source, consumer, delivery channel, and lifetime.
Every route has an exact destination and applicable origins. A credential does
not create a route, and a route does not select a credential. Literal token
settings are allowed where the schema names them, though interpolated
references are recommended. Resolved secret values are excluded from canonical
configuration, plans, arguments, logs, diagnostics, evidence, images, layers,
build caches, and default exports.

## Engines, devices, and privilege

Raw host-engine access is an explicit broad grant to one exact endpoint and is
reported with its real residual authority. Private engines, devices, root
behavior, Linux capabilities, seccomp, user namespaces, host namespaces, and
`SYS_PTRACE` are separate choices. One does not imply another, and a backend
cannot replace an unsupported mechanism silently. Mediated host-engine access
remains deferred. GPU assignment requires an explicit grant, supports only a
discovered Windows Docker Desktop NVIDIA runtime, and is inspected against the
exact requested vendor, device selection, and functions. Unsupported GPU
vendors and runtimes fail before project mutation. Spacesuit-managed registries
are outside the base product.

The generated initialization configuration explicitly selects raw access to
the selected host container engine by default. Because engine control can
create workloads with host mounts, alternate networking, and additional
privilege, Spacesuit does not describe that default environment as isolated. A
strict configuration can explicitly deny host-engine access. That denial is a
product guarantee only when the selected outer enforcement blocks every
equivalent socket, named pipe, TCP endpoint, vsock path, runtime API, proxy,
endpoint credential, environment indirection, and alternate control path from
every applicable workload origin, and current negative tests prove it. Missing
or unhealthy enforcement blocks work instead of weakening the denial.

An unrestricted raw engine endpoint is always reported as expanded authority
and voids a verified policy-containment verdict. A mediated engine path is
eligible for a narrower containment claim only when a closed typed native host
interface constrains every exposed operation, governs every created workload
before start, and passes current inspection and negative probes. A raw socket,
generic authorization plugin, or proxy label proves nothing.
The current provider has no qualifying mediated path and reports that selection
as unsupported.

## Ownership and destructive operations

Every mutable resource has a stable owner identity and provider receipt.
Reset, recreate, export, garbage collection, removal, and uninstall preview
their exact state scopes. Spacesuit mutates only resources whose ownership it
can prove; ambiguous or changed candidates remain untouched.

## Codex boundary

The official native Codex Remote client owns the terminal experience, and a
behavior-compatible official app-server executes inside the selected environment.
Radio and other controller operations use the accepted public app-server
contract directly from native Rust. Spacesuit does not implement a replacement
TUI, private Codex protocol, or model API and never falls back to a host-side
app-server. Model-launched tools inherit only the admitted environment
authority.

Radio-only operation drives the app-server through standard input and output
over backend exec/attach and creates no listener. Official Codex Remote is
optional. When enabled, a controller-owned authenticated backend raw tunnel
exposes its high-entropy app-server WebSocket only on host loopback, with no
container port publication or general forwarding path.

## Radio boundary

Radio binds one exact Slack owner and private thread to one selected environment
and plan fingerprint. The host controller keeps Slack tokens and provider
connectivity outside the environment; the official app-server remains inside.

The Slack thread maps to the same canonical app-server thread used by official
Codex Remote. One fenced controller lease and generation serialize active
turns, supported app-server questions and inner approvals, steer, interrupt,
cancellation, and handoff. Slack is a provider projection, while the app-server
thread and host Radio journal retain conversation and delivery authority
respectively. Handoff is accepted only with no active turn or pending
app-server request.

Remote actions are closed to ordinary turns, bounded attachments, status,
steer, interrupt, named-job cancellation, required native inner approvals, and
experimental `requestUserInput` only when the exact pinned operation passes its
G1R fixtures. Server requests use signed controller-authored Slack actions or
modals bound to the frozen plan. Ordinary text never approves anything. Radio
cannot change configuration, grant capabilities, approve escalation, manage
secrets, authorize lifecycle or destructive host action, select or mutate
environments, or run arbitrary host commands. Slack sees plaintext Radio
content and metadata; no E2EE guarantee is claimed.

## Explicit non-guarantees

Spacesuit does not claim VM-grade isolation, protection from compromise of the
trusted host/runtime stack, hostile multi-tenant security, semantic DLP,
deterministic model obedience, safe use of deliberately broad grants, or
automatic idempotence of external side effects.

Read the [security model](model.md), [limitations](limitations.md), and
[capabilities and authority](../concepts/capabilities-and-authority.md).
