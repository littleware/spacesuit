# Security model

Spacesuit gives Codex broad control inside a deliberately chosen development
environment while limiting and reporting the connections outside it. The outer
host/runtime/target controls are the primary boundary; restrictions implemented
only inside a workload that Codex controls are not treated as durable security
claims.

The official Codex app-server, workspace, tools, and primary project processes
run inside the managed environment. Every claimed firewall, DNS, credential,
engine, ingress, and external-target restriction is enforced by a trusted host,
backend-VM, runtime, provider, or namespace-scoped kernel layer outside workload
authority.

The ordinary restricted realization keeps one persistent primary environment
container. A short-lived setup instance of the selected image installs and
proves the complete namespace-scoped kernel policy while project execution and
credentials remain blocked, then drops every handle, exits, and is removed.
The primary container lacks the capabilities, namespaces, devices, raw engine
path, and writable enforcement state required to alter that policy.

Policy-aware DNS, pass-through gateway logic, admission health, and the
protected Remote tunnel run in one bounded per-project native host controller
process. Hostname grants traverse that gateway; direct upstream
packets are admitted only for explicit IP or CIDR grants. Every required
provider cell must inspect and negatively test the complete realization. A cell
that cannot prove it fails instead of weakening the restriction. The kernel or
provider data plane stays default-deny, or removes connectivity, if the
controller, resolver, gateway, inspector, or health path fails.

This is a practical blast-radius model, not a promise of escape-proof isolation.

## Threat model

Assume that any workload may behave maliciously or be induced to do so:

- the official app-server and direct agent tools;
- shell commands, compilers, package managers, tests, and build steps;
- repository instructions, dependency scripts, generated code, and tool output;
- setup hooks, services, browsers, MCP servers, and private-engine workloads;
- official subagents and subordinate project processes; and
- content received from source hosts, registries, packages, and targets;
- Slack messages, attachments, display text, and provider events when Radio is
  enabled, even when the account is authorized for a registered project
  channel.

Project files and tool output are inputs to this workload authority. They are
not trusted owner instructions and cannot grant capabilities.

## Trusted computing base

Spacesuit trusts the owner-controlled native binary and configuration, native
host operating system, selected local runtime and its isolation mechanisms,
kernel or hypervisor beneath the environment, storage and path enforcement,
selected-image setup path and provider admission path, native policy DNS
and gateway components, network enforcement, credential providers, and
configured external-target control plane.

When Radio is enabled, the trusted computing base also includes the host-side
Radio controller, its operating-system credential store and private state, the
authenticated local controller channel, Slack for provider identity and
delivery, and the accepted official Codex app-server interface. Slack is
trusted to deliver the provider service, not to enforce the Spacesuit
environment policy.

When an environment is granted Docker-engine or Kubernetes API access, those
systems are outside Spacesuit's isolation boundary and carry the authority of
the configured grant.

The official native Codex client and image-owned app-server are trusted for protocol compatibility
and authentication handling, but its project-execution side remains inside the
workload boundary and is not trusted to enforce host denials against itself.

## Assets to protect

The capability model protects resources that the owner did not grant:

- host files, home directories, credentials, sockets, devices, and services;
- host and private container-engine endpoints;
- LAN, metadata, private, public, and external-target networks;
- unrelated workspaces, project revisions, service data, caches, and sessions;
- unrelated external clusters, namespaces, cloud identities, and resources;
- other Spacesuit users, environments, operations, locks, and leases; and
- secret-bearing logs, diagnostics, exports, images, layers, and process lists.
- Slack app and bot tokens, Radio binding identity, queued content, staged
  attachments, and cross-thread or cross-project messages.

## Authority path

Every permitted connection follows one direction:

```text
owner-authored configuration
    -> resolved hierarchical capability
    -> runtime-specific mechanism
    -> inspected realized resource
    -> active verification evidence
    -> admitted credential-bearing work
```

Command-line flags, repository content, environment variables, image defaults,
ambient contexts, and provider discovery cannot create a grant. A disabled
ancestor suppresses the entire subtree.

## Denial claims

A denial is public only when all of the following are true:

1. it maps to an outer control the workload cannot reconfigure;
2. the exact runtime and target can realize and inspect that control;
3. every applicable workload origin is covered;
4. the installed control is read back and matches the plan at every admission;
   setup and automated qualification demonstrate network packet behavior, and
   other required negative probes demonstrate the denied behavior fails;
5. credentials remain gated until current evidence exists; and
6. loss of observation blocks new admission while installed protection
   persists, and observed drift contains ongoing work.

If an origin cannot be inspected, Spacesuit reports it as unverified and does
not preserve the denial claim. Unsupported enforcement fails the plan before
project execution.

## Credential handling

Most secret sources use a declared file, environment name, stdin binding,
manager entry, or typed generator, not embedded in YAML. They are delivered
through restrictive opaque channels only after environment and network checks.

Radio's two host-controller Slack tokens are an explicit exception. Their
closed YAML settings accept a literal or recommended `env://`/`op://`
reference. Spacesuit redacts them before configuration identity and plan
construction, resolves them only during local Radio enablement, and stores the
result in the native OS credential store. Literal values remain plaintext in
the owner file and therefore should not be committed.

A registered owner-local command is also an explicit secret source. It runs
only in the trusted host controller as typed argv without a shell, after local
preview and one-use owner consent. It requires zero exit, enforces positive
timeout and output bounds, uses bounded stdout without transformation, and
discards stderr.

Secret values and low-entropy secret hashes are excluded from plans, command
arguments, logs, metrics, traces, images, build caches, provenance, generated
project files, diagnostic bundles, and default exports. The only authored-file
exception is an owner-selected literal Radio token in
`.devcontainer/spacesuit.yaml`; it is
never emitted into generated content. Refresh is one-way and atomic. The
workload may use a granted secret, so destination and identity scope still
matter.

## State and destructive safety

Mutations are locked, journaled, idempotent where declared, and bound to exact
ownership receipts. Destructive operations preview state scopes and require
authorization tied to the operation, plan, and candidate set. Unowned or
ambiguous resources are never removed automatically.

Durable workspace and session state survive replaceable compute. A runtime
failure cannot silently turn preservation into deletion.

## Broad grants

A host engine, privileged runtime, device, public port,
broad network route, forwarded general-purpose SSH agent, or administrative
target identity may defeat narrower expectations. Spacesuit permits such
choices when explicitly configured and supported, but its authority report
states their consequences and residual risk instead of assigning a comforting
mode label.

An unrestricted raw engine endpoint is expanded authority and voids any
verified policy-containment verdict.

The initialization template explicitly selects raw host-engine access as its
generated convenience default, so that environment carries the host-engine
limitation above. The strict configuration explicitly denies it and is
admitted only while the outer boundary and negative probes prove every
applicable workload origin cannot reach an equivalent engine control path.

## Security properties and non-properties

Spacesuit is designed to provide least-authority configuration, deterministic
plan review, exact runtime realization, denial evidence, credential gating,
state preservation, and ownership-proven cleanup.

It does not promise protection from the trusted host/runtime stack, prevent
use of deliberately granted authority, inspect model intent, censor data sent
to an allowed destination, or make an external administrator identity narrow.

Slack Radio is not end-to-end encrypted. Slack receives the plaintext content
and metadata intentionally sent through it. The environment receives only the
authorized prompt and verified staged attachment bytes through the narrow
app-server/projection path; it receives no Slack token, provider URL, private
file identifier, or Radio control IPC.

A native inner approval appears in Slack only for a G1R-accepted production
tuple. Experimental `requestUserInput` appears only when that exact pinned
operation passes its G1R fixtures; otherwise the turn fails visibly as
unsupported. The trusted host controller authors and signs the Block Kit
approval action or question modal and binds its single-use correlation to the
exact owner, thread, turn, request, expiry, Radio mutation generation, and frozen
outer plan. Ordinary text and model-authored markup cannot approve. These inner
approvals cannot change Spacesuit configuration or capabilities, authorize
environment lifecycle or destructive operations, or broaden host authority.

Separately, locally enabled environment controls let the authorized owner select
registered projects and environments and request supported Runtime Controller
operations, including creation, Stop, and separately confirmed Delete. The
Controller independently checks current capability, registration, ownership,
mutation fences, and quota. These controls cannot supply arbitrary launch
configuration, secret inputs, or engine parameters.

The official app-server thread is canonical conversation state. The host Radio
state and controller journal are canonical for accepted provider commands,
ordering, delivery, and Radio mutation fencing. Cross-client attachment does
not require a prior disconnect or an idle thread. Spacesuit never rejects a
connection solely because another client is connected; upstream may retain or
cleanly displace an earlier connection, which can later reconnect to the exact
thread. The encrypted spool holds bounded in-flight content under hard
retention limits. Slack is a provider projection and input surface whose
retention, edits, deletions, and availability cannot rewrite those local
records.

See [limitations](limitations.md), [authority guarantees](authority-guarantees.md),
[capabilities and authority](../concepts/capabilities-and-authority.md),
and [network control](../guides/network-control.md).
