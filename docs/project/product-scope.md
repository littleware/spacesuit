# Product scope

Spacesuit is a fully equipped development environment for coding agents, with
you in control. Its first version makes the official Codex experience
practical for serious, repeatable engineering while the owner controls the
workstation and every connection beyond it.

## Product outcome

A developer can open a project from native macOS or Windows and receive:

- the unmodified official native Codex CLI, when selected, connected to
  its behavior-compatible official app-server inside one primary managed Linux
  environment container;
- a complete project-defined workstation with source, tools, builds, tests,
  services, debuggers, browsers, caches, and durable state;
- standard VS Code Dev Container attachment to the same `/workspace`;
- one strictly validated configuration tree compiled into a typed, redacted,
  backend-specific authority plan;
- explicit host inputs, credentials, network paths, engines, devices,
  privilege, sharing, and optional kubeconfig seeding;
- managed lifecycle, diagnostics, recovery, export,
  package-channel update and rollback, and ownership-safe cleanup;
- bounded headless work and independent environments for concurrent
  revisions; and
- optional Slack-first Radio for remote threaded turns, attachments,
  notifications, status, steering, interruption, and named-job cancellation.

Together these surfaces put the owner in Mission Control: the owner defines the
mission and outer authority, observes execution, and intervenes without
turning Spacesuit into a replacement agent UI or hosted service.

## Required first-version boundaries

### Hosts and runtimes

- Native macOS on Apple Silicon and Intel with OrbStack and Docker Desktop.
- Native Windows 10 x64 with Docker Desktop Linux containers. WSL-only user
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

- One Compose-owned compatible image or explicit project build, exact platform,
  runtime user, optional resources, and the project's complete in-image
  toolchain.
- Official native Codex, standard VS Code attachment, bounded headless Codex,
  and explicit project commands.
- Exact Codex compatibility pairing with no private protocol or host-side
  app-server fallback. Radio can use the official app-server without enabling
  Remote or a listener.

### Authority

- One project `.devcontainer/spacesuit.yaml` grant model; no named security profiles.
- Host files only through copied, generated, or explicit live read-only inputs.
- Typed credential and authentication delivery with explicit consumer and
  lifetime.
- Independent DNS, egress, ingress, host-service, engine, device, and privilege
  decisions.
- Active allow and denial evidence from every workload origin for which an
  enforcement claim is made.
- Firewall, DNS, credential, ingress, and external-target
  controls enforced by trusted host, backend-VM, runtime, provider, or
  namespace-scoped kernel layers outside workload authority.
- One persistent primary project environment container in the ordinary
  restricted realization.
- A pinned short-lived setup instance that installs and proves namespace-scoped
  kernel policy before Codex, project code, or credentials are admitted, then
  drops every handle, exits, and is removed.
- Native host policy DNS and pass-through gateway components. Hostname routes
  traverse the gateway; explicit IP and CIDR grants may send direct packets.
- Optional project workloads governed and verified before start.

### Container and Kubernetes development

- Deliberate raw host-engine access or an environment-private engine,
  including builds and isolated resources.
- Raw engine access reported as expanded authority that voids verified policy
  containment. Explicit denial is containment-eligible only when its outer
  controls and negative probes prove the narrower result.
- Agent-driven Kubernetes development, release-qualified against local k3d by
  creating a cluster and reconnecting from a fresh environment through the
  kubeconfig seed/rewrite path. Live AKS qualification is deferred.
- [Kubernetes hosting](../concepts/kubernetes.md) on an existing cluster
  with Linux ARM64 or AMD64 nodes. The cluster runs the Controller, optional
  Radio Hub and environments so work can continue while your computer is off.
  Choosing a hosting runtime does not give the agent a kubeconfig.

### Radio

- One installation-scoped Hub, registered workspace-local Slack installations,
  private non-Slack-Connect project channels, authorized users, and automatic
  root-message-to-Codex-thread attachments in default running environments.
- Slack Socket Mode and Web API over host-initiated outbound DNS and TCP 443;
  no public callback, VPN, or Spacesuit cloud endpoint.
- Hub-only Slack credentials and a Rust Hub controller that talks to the
  official Codex app-server over a registered private environment session.
- Ordinary message turns, final-response follow-up, coalesced progress,
  bounded attachments, native Slack notifications, status, steer, interrupt,
  cancellation, reconnect, and visible delivery uncertainty. Required native
  inner approvals use signed controller-authored Slack actions inside the
  frozen outer plan. Experimental `requestUserInput` is represented only when
  the pinned release advertises it and its G1R fixtures pass.
- Ordinary conversation hides successful internal acceptance, acquisition,
  queue-stage, and opaque-job-ID diagnostics. Fixed controller-authored Steer
  and Interrupt controls target the exact active turn; text controls remain
  available for accessibility and recovery.
- Optional official Codex Remote through an authenticated host-loopback
  app-server WebSocket exposed by a controller-owned backend raw tunnel, with
  no container port publication or general forwarding path and with
  connect-at-any-time continuation on the same canonical app-server thread.
- Slack as a provider projection and input surface, never canonical
  conversation, delivery, audit, backup, or recovery storage.
- Optional, locally enabled environment controls for authorized registered
  projects and environments, including creation, Stop, and separately confirmed
  Delete when the Runtime Controller advertises support. These controls use saved
  policy; they cannot change project configuration, broaden grants, supply secret
  inputs or arbitrary engine parameters, or run arbitrary host commands.

## Deliberately outside the first version

- A Spacesuit browser, mobile, desktop messaging, or replacement Codex client.
- A Spacesuit-operated cloud endpoint, account, relay, or hosted control plane.
- Matrix/E2EE and other Radio transports.
- Claude or another agent integration in the shipped product; the internal seam is
  kept provider-neutral for later.
- Multiple Radio owners, multiple simultaneous Spacesuit instances in one
  thread, role-based agent teams, voting, consensus, or distributed leases.
- Project-per-channel routing with one Slack thread per concurrent Codex agent;
  this is the specifically named next phase after the current work packages.
- A cluster provisioned by Spacesuit or recursive Spacesuit-managed
  environments.
- Podman, remote Docker, Windows ARM64, Windows Server, general microVMs, and
  automatic backend substitution.
- Host-checkout bind, copy, import, or live writable workspace modes.
- Reusable worker pools, worker leases, and reset-before-reuse.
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
