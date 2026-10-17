# How Spacesuit works

Spacesuit separates four concerns that are often collapsed into one agent
container:

1. **Mission Control** is the owner’s experience of defining, observing, and
   directing work.
2. **Interaction surfaces** are the official native Codex TUI, standard VS
   Code Dev Container attachment, bounded headless operations, and optional
   Slack Radio.
3. **Project execution** happens inside one primary managed Linux container
   with the workspace, official Codex app-server, tools, builds, tests, and
   services.
4. **Outer authority** comes only from owner-authored configuration. Trusted
   host, backend-VM, and provider controls enforce every claimed denial outside
   the primary container and outside agent authority.

That separation lets Spacesuit add a complete workstation, durable lifecycle,
and verifiable authority without becoming a replacement Codex client, editor,
model gateway, or hosted control plane.

## System topology

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="../assets/spacesuit-architecture-vertical.svg">
    <img src="../assets/spacesuit-architecture.svg" width="1280" alt="Spacesuit architecture: each agent harness has its own direct clients. The official Codex app-server serves Codex Desktop over SSH or Codex Remote, the Codex CLI over a host-loopback tunnel, and a paired phone via an OpenAI relay the environment dials out to. A planned Claude Agent SDK harness serves Claude Code and Claude Desktop, a planned Pi harness serves Pi clients, and optional Slack Radio works with any harness through the installation-scoped Radio Hub. The Rust controller compiles the project config into a plan enforced by explicit authority gates">
  </picture>
</div>

Slack is a provider boundary, not a direct route into the environment. The
Radio connector retains Slack credentials on the trusted host and talks
directly to the official Codex app-server inside the selected environment.
With Radio alone, that connection uses app-server standard input and output
through backend exec/attach and creates no listener. When the owner also
enables official Codex Remote, a controller-owned authenticated backend raw
tunnel exposes one app-server WebSocket endpoint only on host loopback, with no
container port publication or general forwarding path. Neither mode gives the
environment a Slack credential or an outer policy decision.

The ordinary restricted realization has one persistent primary environment
container. A pinned short-lived setup instance installs and
proves the namespace-scoped kernel policy before Codex, project code, or
credentials are admitted, then drops every handle, exits, and is removed.
The environment receives none of the capabilities, namespaces, devices,
engine paths, or writable enforcement state needed to alter that policy.

Policy-aware DNS and pass-through routing are bounded native host-controller
components. Hostname grants traverse the policy gateway; explicit IP and CIDR
grants may use direct packets. Optional project workloads, including service
and engine-created containers, are admitted only after their outer controls
are realized and verified. A required provider cell that cannot prove this
design fails instead of adding a control-plane sidecar or weakening policy.

## Core components

- The **native controller** resolves project identity, loads one stable
  configuration snapshot, compiles policy, owns resource identities, locks and
  journals operations, and renders human or machine output.
- The **configuration compiler** rejects unknown or ambiguous input, resolves
  the hierarchy from parent to child, distinguishes configured values from
  effective grants, compares requested behavior with backend support, and
  emits a deterministic fingerprint.
- The **environment seam** selects and verifies the Compose-owned immutable
  image, derives one stable project environment identity, and validates the
  runtime user and optional resource limits. In the single two-level image
  model, the published Spacesuit base owns Codex and generic utilities while
  the project Dockerfile owns all language, compiler, Docker/Kubernetes client,
  and project tooling. One stable project image is shared by its default and
  named sessions.
- The **workspace manager** creates and preserves `/workspace` independently
  from the host checkout.
- **Projection adapters** fetch or materialize only configured files, Git
  context, credentials, identities, and other inputs through their typed
  channels.
- **Network and resource adapters** use provider controls, a departed setup
  helper, and native host DNS and gateway components to enforce exact DNS,
  egress, ingress, engine, device, privilege, and external-target grants
  outside agent authority and report what the backend actually realized.
- The **Codex bridge** launches the exact official environment-side app-server.
  It uses backend exec/attach to reach standard input and output for local
  controller operations, and opens the controller-owned authenticated raw
  tunnel only when official Codex Remote is requested.
- **Radio** authenticates one exact Slack owner and thread, persists ordered
  delivery, and drives the official app-server directly without exposing
  provider credentials to the workload.

## Opening a project

Bare `spacesuit` and `spacesuit launch` follow the same non-attaching path.
`spacesuit launch --connect` follows that path and then opens the installed
official native Codex client:

1. Resolve the project and read one stable
   `.devcontainer/spacesuit.yaml` snapshot.
2. Reject duplicate keys, unknown fields, invalid types, ambiguous selectors,
   and authority-bearing command-line overrides.
3. Compile the requested capability tree and its effective descendants.
4. Discover the host, selected runtime, image-owned Codex identity, installed
   native client, and declared external targets without changing them.
5. Refuse any requested behavior that cannot be represented, enforced,
   inspected, and verified exactly.
6. Lock the minimum owned scope and journal the operation intent.
7. Create or reconcile the managed workspace, storage, and primary container
   with project execution still blocked.
8. Run the pinned setup instance, install and inspect the namespace-scoped kernel
   policy, prove the helper has exited and its handles are gone, then remove it.
9. Compare the inspected policy with the compiled program and keep the
   environment closed unless they match exactly. Launch sends no packet probes;
   setup and automated qualification prove packet behavior.
10. Admit optional governed workloads only after their own controls pass.
11. Deliver only the credentials needed by admitted interfaces after the
    boundary is healthy.
12. Publish the redacted environment briefing and, only when `--connect` was
    requested, launch the official native Codex TUI.

A failure before provider mutation creates nothing. A later failure leaves an
inspectable journal and owned receipts; it is never reported as success.

## Several surfaces, one environment

- **Official native Codex Remote** optionally connects to the compatible
  official app-server inside the environment. Its terminal behavior remains
  upstream, and its WebSocket is authenticated and bound only to host loopback.
- **VS Code** uses the standard Dev Containers workflow to attach its
  environment-side server and extensions to `/workspace`.
- **Headless Codex** performs bounded foreground work through the accepted
  official machine interface, with structured output, timeout and process
  supervision, and the same policy.
- **Radio** starts or resumes the bound app-server thread directly. It does not
  require Codex Remote or a WebSocket listener. Ordinary messages are turns;
  exact controls provide status, steer, interrupt, and named-job cancellation.
  Required native inner approvals, plus experimental `requestUserInput` when
  its exact pinned G1R fixtures pass, use signed controller-authored Slack
  actions bound to the frozen plan.

These surfaces do not copy files among themselves. They operate on the same
managed filesystem, so editor changes, Codex changes, the Git index, tools,
services, and tests are immediately consistent.

Slack and official Codex clients can also attach to and continue the same
app-server thread at any time. The Radio Hub records the provider-thread
attachment and fences Radio turns, steering, interruption, and cancellation.
It never requires a prior disconnect or rejects a connection because another
client is present. Upstream may preserve both connections or displace an
earlier client; the displaced client can later reconnect to the exact thread.
V1 does not guarantee simultaneous client presence.

## Policy and proof

`.devcontainer/spacesuit.yaml` and explicit typed invocation overrides are the
owner grant sources. Referenced environment values can supply configured
inputs. Dev Container metadata, Compose files, repository content, Slack
messages, and model output cannot broaden the accepted plan.

The resolved plan reports:

- configured, effective, suppressed, denied, unsupported, and unverified
  values separately;
- the selected backend and compatibility facts;
- exact resource identities and durability;
- every sensitive projection and intended consumer without secret content;
- the network rules that launch installs, reads back, and compares; and
- an immutable fingerprint used to fence sessions and Radio bindings.

If the Controller or its inspection cannot be observed, the installed rules
stay in place and admitted work and remote control of that same boot continue;
new boots, new credentials, and authority changes wait. If the protection
itself is observed to have drifted, Spacesuit cuts traffic, quiesces affected
workloads, and requires recovery under the unchanged plan. It never silently
falls back to host execution or a weaker approximation.

Remote control requires a reachable transport. Docker reconnection also keeps
its existing provider verification: when that verification is unavailable,
reconnection waits for it to recover. A gateway outage affects routes through
that gateway; it never grants a direct route.

An unrestricted raw host-engine endpoint is expanded authority and voids a
verified policy-containment verdict. In the current product cut only explicit
denial can retain a narrower containment claim.
Every optional workload
created through an allowed engine must enter the governed-origin inventory and
pass the applicable controls before it starts.

## Lifecycle and recovery

Compute, workspace, Codex session state, credentials, caches, copied inputs,
runtime overlay, and controller journal have separate declared durability.
Stopping compute does not imply deleting durable work. Reset, recreate,
export, recovery, garbage collection, and removal act only on the
selected scopes and only when Spacesuit can prove ownership.

Radio has its own opt-in lifecycle and bounded private spool. Disabling it
closes Slack delivery without deleting the canonical app-server thread or
affecting official Codex Remote use.

## What Spacesuit does not own

Spacesuit does not implement the Codex TUI, a private Codex protocol, or the
model API; provide a general remote shell; create or manage a Kubernetes
cluster; recursively manage
Spacesuit from inside Spacesuit; or operate a cloud account, endpoint, relay,
or mobile client.

Continue with [Mission Control](mission-control.md), [capabilities and
authority](capabilities-and-authority.md), [the Codex boundary](codex-boundary.md),
and [Radio](radio.md).
