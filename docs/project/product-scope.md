# Product scope

Spacesuit is the fully equipped, policy-controlled development environment for
coding agents. Its first version makes the official Codex experience practical
for serious, repeatable engineering while the owner retains explicit control
of the workstation and every connection beyond it.

## Product outcome

A developer can open a project from native macOS or Windows and receive:

- the unmodified official native Codex TUI connected to its exact matching
  official harness inside a managed Linux environment;
- a complete project-defined workstation with source, tools, builds, tests,
  services, debuggers, browsers, caches, and durable state;
- standard VS Code Dev Container attachment to the same `/workspace`;
- one strictly validated configuration tree compiled into a typed, redacted,
  backend-specific authority plan;
- explicit host inputs, credentials, network paths, engines, devices,
  privilege, sharing, and external Kubernetes identity;
- managed lifecycle, diagnostics, recovery, checkpoint, export, update,
  rollback, and ownership-safe cleanup;
- bounded headless work, independent environments for concurrent revisions,
  and reusable worker pools; and
- optional Slack-first Radio for remote threaded turns, attachments,
  notifications, status, steering, interruption, and named-job cancellation.

Together these surfaces put the owner in Mission Control: the owner defines the
mission and outer authority, observes execution, and intervenes without
turning Spacesuit into a replacement agent UI or hosted service.

## Required first-version boundaries

### Hosts and runtimes

- Native macOS on Apple Silicon and Intel with OrbStack and Docker Desktop.
- Native Windows 11 x64 with Docker Desktop Linux containers. WSL-only user
  invocation is not equivalent evidence.
- Linux environments matching the selected image platforms.

### Source and state

- One managed remote or local-only Git workspace per environment, independent
  from the host checkout.
- Exact branch, tag, commit, pull-request, remote-ref, or advertised-default
  resolution to a recorded commit.
- Separate durability for compute, workspace, Codex session, credentials,
  caches, copied inputs, runtime overlay, and controller journal.

### Environment and interfaces

- Reproducible image or build, exact platform set, runtime user and init,
  resources, tools, hooks, caches, services, and health checks.
- Official native Codex, standard VS Code attachment, bounded headless Codex,
  and explicit project commands.
- Exact Codex compatibility pairing with no private protocol or host-side
  harness fallback.

### Authority

- One hierarchical `spacesuit.yaml` grant model; no named security profiles.
- Host files only through copied, generated, or explicit live read-only inputs.
- Typed credential and authentication delivery with explicit consumer and
  lifetime.
- Independent DNS, egress, ingress, host-service, engine, registry, device,
  privilege, GPU, Kubernetes identity, cache, and service-network decisions.
- Active allow and denial evidence from every workload origin for which an
  enforcement claim is made.

### Container and Kubernetes development

- Deliberate host-engine access or an environment-private engine, including
  builds, isolated resources, and private registries.
- External k3d and AKS development targets with exact route, identity,
  namespace, RBAC, ownership, and cleanup.
- The Spacesuit environment itself remains on the selected local runtime.

### Radio

- One allowlisted owner, one workspace-local Slack app, one private
  non-Slack-Connect project channel and bot-created thread, and one selected
  environment.
- Slack Socket Mode and Web API over host-initiated outbound DNS and TCP 443;
  no public callback, VPN, or Spacesuit cloud endpoint.
- Host-only Slack credentials and an official Codex SDK driver inside the
  environment.
- Ordinary message turns, final-response follow-up, coalesced progress,
  bounded attachments, native Slack notifications, status, steer, interrupt,
  cancellation, reconnect, and visible delivery uncertainty.
- No remote configuration, grants, approval escalation, secret management,
  arbitrary host commands, or environment selection/lifecycle authority.

## Deliberately outside the first version

- A Spacesuit browser, mobile, desktop messaging, or replacement Codex client.
- A Spacesuit-operated cloud endpoint, account, relay, or hosted control plane.
- Matrix/E2EE and other Radio transports.
- Claude or another agent driver in the shipped product; the internal seam is
  kept provider-neutral for later.
- Multiple Radio owners, multiple simultaneous Spacesuit instances in one
  thread, role-based agent teams, voting, consensus, or distributed leases.
- Kubernetes-hosted Spacesuit environments, a product-managed internal
  cluster, or recursive Spacesuit-managed environments.
- Podman, remote Docker, Windows ARM64, Windows Server, general microVMs, and
  automatic backend substitution.
- Host-checkout bind, copy, import, or live writable workspace modes.
- VM-grade isolation, hostile multi-tenant containment, deterministic model
  behavior, or data-loss-prevention guarantees.

## Open local core

All required Spacesuit-owned first-version behavior belongs in the open local
core. Third-party runtimes, Slack, Codex, cloud targets, and platform package
managers retain their own licenses, accounts, acquisition, availability, and
support boundaries. A future paid product may add hosting or fleet operations;
it cannot make a required local behavior depend on a Spacesuit cloud service.

See [How Spacesuit works](../concepts/how-it-works.md), [Mission
Control](../concepts/mission-control.md), [Radio](../concepts/radio.md), and the
[security model](../security/model.md).
