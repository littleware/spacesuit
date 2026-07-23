# How Spacesuit works

Spacesuit coordinates three things that should remain separate:

1. **Codex interaction** stays owned by the official native client and its
   matching official environment harness.
2. **Project execution** happens inside a managed Linux development
   environment containing the workspace, tools, builds, services, and state.
3. **Authority** comes only from the owner-authored configuration and is
   enforced by controls outside the workload wherever a denial is claimed.

Keeping these responsibilities separate lets Spacesuit add lifecycle and
policy without becoming another Codex client or model gateway.

## Components

```mermaid
flowchart LR
  U["Developer"] --> C["Official native Codex client"]
  C -->|"authenticated opaque loopback transport"| H["Official Codex harness"]
  H --> E["Managed Linux environment"]
  E --> W["Workspace, tools, hooks, builds, services"]

  Y["spacesuit.yaml"] --> P["Typed redacted resolved plan"]
  P --> R["Selected local runtime"]
  P --> X["Host and external-target adapters"]
  R --> E
  E -->|"only explicit grants"| X
  R --> O["Owned resources and receipts"]
  X --> O
```

- The **native controller** loads configuration, resolves the plan, owns
  identities, locks and journals operations, and renders human or machine
  output.
- The **configuration compiler** validates the complete hierarchy, suppresses
  disabled descendants, detects collisions, compares requests with observed
  runtime support, and emits a deterministic fingerprint.
- The **environment manager** creates the tool image, hook graph, caches,
  services, resource limits, and governed workload-origin inventory.
- The **workspace manager** creates and preserves `/workspace` independently
  from the host checkout.
- **Projection adapters** copy, generate, narrow, or securely deliver only
  configured host inputs.
- **Network control** compiles the effective routes and publications, verifies
  them actively, and gates credentials on current denial evidence.
- The **runtime adapter** creates, inspects, pauses, stops, and removes exact
  owned resources. External-target adapters use the same plan and ownership
  principles without becoming implicit environment backends.

## Opening a project

An open operation follows a fixed order:

1. Resolve project identity and load one stable snapshot of `spacesuit.yaml`.
2. Reject duplicate keys, unknown fields, invalid types, ambiguous targets, and
   authority-bearing command-line overrides.
3. Resolve capability ancestors from the root downward and build the effective
   authority tree.
4. Discover host, runtime, and target capabilities read-only.
5. Reject any requested behavior that cannot be represented, enforced, or
   inspected exactly.
6. Lock the minimum affected scope and journal the operation intent.
7. Create or reconcile owned storage, networks, compute, services, and
   transport with stable idempotency keys.
8. Inspect realized state and compare it with the plan fingerprint.
9. Run required allow and denial probes from every applicable workload origin.
10. Materialize credentials and authentication only after those checks pass.
11. Start the official harness and attach the official native client.

A failure before step 6 creates no provider resources. A later failure leaves
an inspectable partial operation with receipts; it is never reported as a
successful environment.

## While the environment runs

Spacesuit supervises lifecycle and enforcement metadata, not model payloads.
It tracks process state, service health, resource use, network-control health,
transport state, credential lifetime, ownership receipts, locks, and leases.
Prompts, model output, official protocol frames, and user file contents do not
enter controller logs.

If an outer control becomes unhealthy or unverifiable, Spacesuit closes new
start, attachment, publication, and credential gates first. It disconnects
Codex and independently proves each governed origin paused or stopped. Any
running or uninspectable origin is reported as critical and uncontained; the
system does not retain a reassuring denial claim.

Resume requires the same plan fingerprint, repaired realized state, stabilized
control health, and a fresh complete negative-probe suite. Durable workspace
and session state remain intact throughout.

## What Spacesuit deliberately does not own

Spacesuit does not:

- implement the model API or understand model requests;
- parse, rewrite, or proxy the Codex application protocol;
- replace official Codex commands, approvals, attachments, skills, MCP, or
  subagent behavior;
- infer grants from repository content, runtime defaults, or ambient contexts;
- treat labels or resource names alone as ownership proof; or
- silently switch runtimes, targets, engine choices, paths, or network
  mechanisms after a failure.

Continue with the [Codex boundary](codex-boundary.md),
[capability model](capability-model.md), and
[environments and state](environments-and-state.md).
