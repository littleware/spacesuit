# How Spacesuit works

Spacesuit separates four concerns that are often collapsed into one agent
container:

1. **Mission Control** is the owner’s experience of defining, observing, and
   directing work.
2. **Interaction surfaces** are the official native Codex TUI, standard VS
   Code Dev Container attachment, bounded headless operations, and optional
   Slack Radio.
3. **Project execution** happens inside one managed Linux environment with the
   workspace, matching Codex harness, tools, builds, tests, and services.
4. **Outer authority** comes only from owner-authored configuration and is
   enforced by trusted components outside agent-controlled processes wherever
   a denial is claimed.

That separation lets Spacesuit add a complete workstation, durable lifecycle,
and verifiable authority without becoming a replacement Codex client, editor,
model gateway, or hosted control plane.

## System topology

```mermaid
flowchart TB
  subgraph MC["MISSION CONTROL"]
    C["Official native Codex"]
    V["VS Code"]
    U["Slack clients"]
  end

  U <--> S["Slack cloud"]

  subgraph H["TRUSTED HOST"]
    N["Native controller"]
    B["Official Codex session bridge"]
    R["Radio connector"]
  end

  C <--> B
  V --> N
  S <-->|"host-initiated WSS + HTTPS"| R

  subgraph E["MANAGED PROJECT ENVIRONMENT"]
    CH["Official Codex harness"]
    RD["Official Codex SDK driver"]
    W["/workspace + tools + services + tests"]
    CH --> W
    RD --> CH
  end

  B <--> CH
  N --> E
  R <--> RD

  Y["spacesuit.yaml"] --> P["Typed redacted resolved plan"]
  P --> N
  N --> A["Runtime and resource adapters"]
  A --> E
  E -->|"only explicit grants"| X["Host inputs · network · engines · targets"]
```

Slack is a provider boundary, not a direct route into the environment. The
Radio connector retains Slack credentials on the trusted host and talks to an
official Codex SDK driver inside the selected environment over a narrow private
channel. The driver receives no Slack token and owns no policy decision.

## Core components

- The **native controller** resolves project identity, loads one stable
  configuration snapshot, compiles policy, owns resource identities, locks and
  journals operations, and renders human or machine output.
- The **configuration compiler** rejects unknown or ambiguous input, resolves
  the hierarchy from parent to child, distinguishes configured values from
  effective grants, compares requested behavior with backend support, and
  emits a deterministic fingerprint.
- The **environment manager** creates the image/build, runtime, user, init,
  resource limits, tools, hooks, caches, services, and health model.
- The **workspace manager** creates and preserves `/workspace` independently
  from the host checkout.
- **Projection adapters** fetch or materialize only configured files, Git
  context, credentials, identities, and other inputs through their typed
  channels.
- **Network and resource adapters** enforce exact DNS, egress, ingress, engine,
  device, privilege, and external-target grants and report what the backend
  actually realized.
- The **Codex bridge** launches the exact official environment-side harness and
  connects the unmodified official native client over authenticated host-local
  transport.
- **Radio** authenticates one exact Slack owner and thread, persists ordered
  delivery, and supervises the official SDK driver without exposing provider
  credentials to the workload.

## Opening a project

Bare `spacesuit` and `spacesuit open` follow the same path:

1. Resolve the project and read one stable `spacesuit.yaml` snapshot.
2. Reject duplicate keys, unknown fields, invalid types, ambiguous selectors,
   and authority-bearing command-line overrides.
3. Compile the requested capability tree and its effective descendants.
4. Discover the host, selected runtime, Codex pair, and declared external
   targets without changing them.
5. Refuse any requested behavior that cannot be represented, enforced,
   inspected, and verified exactly.
6. Lock the minimum owned scope and journal the operation intent.
7. Create or reconcile the managed workspace, storage, network, compute,
   services, and authenticated Codex transport using stable identities.
8. Inspect realized state and compare it with the accepted plan fingerprint.
9. Run required allow and denial probes from every governed workload origin.
10. Deliver only the credentials needed by the admitted interfaces after the
    boundary is healthy.
11. Publish the redacted environment briefing and launch the official native
    Codex TUI.

A failure before provider mutation creates nothing. A later failure leaves an
inspectable journal and owned receipts; it is never reported as success.

## Several surfaces, one environment

- **Official native Codex** connects to the exact matching official harness
  inside the environment. Its arguments and terminal behavior remain upstream.
- **VS Code** uses the standard Dev Containers workflow to attach its
  environment-side server and extensions to `/workspace`.
- **Headless Codex** performs bounded asynchronous work through the accepted
  official machine interface, with structured output, cancellation, and the
  same policy.
- **Radio** starts or resumes the bound Codex session through the accepted
  official SDK driver. Ordinary messages are turns; typed controls provide
  status, steer, interrupt, and named-job cancellation.

These surfaces do not copy files among themselves. They operate on the same
managed filesystem, so editor changes, Codex changes, the Git index, tools,
services, and tests are immediately consistent.

## Policy and proof

`spacesuit.yaml` is the sole grant source. Environment variables, CLI flags,
Dev Container metadata, Compose files, repository content, Slack messages, and
model output can select work only within the already accepted plan; they cannot
broaden it.

The resolved plan reports:

- configured, effective, suppressed, denied, unsupported, and unverified
  values separately;
- the selected backend and compatibility facts;
- exact resource identities and durability;
- every sensitive projection and intended consumer without secret content;
- required allow and deny probes; and
- an immutable fingerprint used to fence sessions and Radio bindings.

If enforcement health is lost, Spacesuit quiesces affected workloads, blocks
new sensitive delivery, and requires explicit recovery. It never silently
falls back to host execution or a weaker approximation.

## Lifecycle and recovery

Compute, workspace, Codex session state, credentials, caches, copied inputs,
runtime overlay, and controller journal have separate declared durability.
Stopping compute does not imply deleting durable work. Reset, recreate,
checkpoint, export, recovery, garbage collection, and removal act only on the
selected scopes and only when Spacesuit can prove ownership.

Radio has its own opt-in lifecycle and bounded private spool. Disabling it
closes Slack and driver sessions without affecting normal local Codex use.

## What Spacesuit does not own

Spacesuit does not implement the Codex TUI, application protocol, or model API;
provide a general remote shell; run a Spacesuit environment in Kubernetes;
create a product-managed internal cluster; recursively manage Spacesuit from
inside Spacesuit; or operate a cloud account, endpoint, relay, or mobile client.

Continue with [Mission Control](mission-control.md), [capabilities and
authority](capabilities-and-authority.md), [the Codex boundary](codex-boundary.md),
and [Radio](radio.md).
