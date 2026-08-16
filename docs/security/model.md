# Security model

Spacesuit gives Codex broad control inside a deliberately chosen development
environment while limiting and reporting the connections outside it. The outer
host/runtime/target controls are the primary boundary; restrictions implemented
only inside a workload that Codex controls are not treated as durable security
claims.

This is a practical blast-radius model, not a promise of escape-proof isolation.

## Threat model

Assume that any workload may behave maliciously or be induced to do so:

- the official harness and direct agent tools;
- shell commands, compilers, package managers, tests, and build steps;
- repository instructions, dependency scripts, generated code, and tool output;
- setup hooks, services, browsers, MCP servers, and private-engine workloads;
- official subagents and subordinate project processes; and
- content received from source hosts, registries, packages, and targets; and
- Slack messages, attachments, display text, and provider events when Radio is
  enabled, even when the paired account is authorized.

Project files and tool output are inputs to this workload authority. They are
not trusted owner instructions and cannot grant capabilities.

## Trusted computing base

Spacesuit trusts the owner-controlled native binary and configuration, native
host operating system, selected local runtime and its isolation mechanisms,
kernel or hypervisor beneath the environment, storage and path enforcement,
network enforcement, credential providers, and configured external-target
control plane.

When Radio is enabled, the trusted computing base also includes the host-side
Radio controller, its operating-system credential store and private state, the
authenticated local controller channel, Slack for provider identity and
delivery, and the accepted official Codex SDK interface. Slack is trusted to
deliver the provider service, not to enforce the Spacesuit environment policy.

For a Kubernetes target, relevant API, admission, RBAC, identity, CNI, and
route enforcement are also trusted. A compromise or defect in these components
may invalidate the boundary.

The official Codex client/harness pair is trusted for protocol compatibility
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
4. required negative probes demonstrate the denied behavior fails;
5. credentials remain gated until current evidence exists; and
6. enforcement-health loss closes admission and contains ongoing work.

If an origin cannot be inspected, Spacesuit reports it as unverified and does
not preserve the denial claim. Unsupported enforcement fails the plan before
project execution.

## Credential handling

Most secret sources use a declared file, environment name, stdin binding,
manager entry, or typed generator, not embedded in YAML. They are delivered
through restrictive opaque channels only after environment and network checks.

A registered owner-local command is also an explicit secret source. It runs
only in the trusted host controller as typed argv without a shell, after local
preview and one-use owner consent. It requires zero exit, enforces positive
timeout and output bounds, uses bounded stdout without transformation, and
discards stderr.

Secret values and low-entropy secret hashes are excluded from plans, command
arguments, logs, metrics, traces, images, build caches, provenance, generated
project files, diagnostic bundles, and default exports. Refresh is one-way and
atomic. The workload may use a granted secret, so destination and identity
scope still matter.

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
driver/projection path; it receives no Slack token, provider URL, private file
identifier, or Radio control IPC.

See [limitations](limitations.md), [authority guarantees](authority-guarantees.md),
[capabilities and authority](../concepts/capabilities-and-authority.md),
and [network control](../guides/network-control.md).
