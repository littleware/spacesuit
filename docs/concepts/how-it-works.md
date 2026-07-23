# How Spacesuit works

Spacesuit coordinates three things that should remain separate:

1. **Human and agent interaction** can use a native agent terminal, VS Code,
   an environment terminal, or a headless caller. These are independent doors,
   not separate environment types.
2. **Project execution** happens inside one shared managed Linux Dev Container
   containing `/workspace`, the editor server, configured agent harnesses or
   CLIs, tools, builds, tests, services, and state.
3. **Authority** comes only from the owner-authored configuration and is
   enforced by controls outside the workload wherever a denial is claimed.

Keeping these responsibilities separate lets Spacesuit add lifecycle and
policy without becoming another agent client, editor, or model gateway.

## Components

```mermaid
flowchart LR
  V["Native VS Code"] -->|"Dev Container attach"| D["Editor server + extensions"]
  C["Official native Codex client"] -->|"authenticated opaque loopback transport"| H["Official Codex harness"]
  T["Attached TTY, integrated terminal, or headless caller"] --> A["Configured official agent CLI"]
  D --> E["One managed Dev Container"]
  H --> E
  A --> E
  E --> W["/workspace, tools, hooks, builds, tests, services"]

  Y["spacesuit.yaml"] --> P["Typed redacted resolved plan"]
  P --> R["Selected local runtime"]
  P --> X["Host and external-target adapters"]
  R --> E
  E -->|"only explicit grants"| X
  R --> O["Owned resources and receipts"]
  X --> O
```

- The generated **Dev Container adapter** gives standard editors a stable
  `initializeCommand`, service, user, and `/workspace` entry point. It does not
  grant authority.
- The **native controller** loads configuration, resolves the plan, owns
  identities, locks and journals operations, and renders human or machine
  output.
- The **configuration compiler** validates the complete hierarchy, suppresses
  disabled descendants, detects collisions, compares requests with observed
  runtime support, and emits a deterministic fingerprint.
- The **environment manager** resolves the Dev Container and Compose model,
  creates the tool image, hook graph, caches, services, resource limits, and
  governed workload-origin inventory.
- The **workspace manager** creates and preserves `/workspace` independently
  from the host checkout.
- **Projection adapters** copy, generate, narrow, or securely deliver only
  configured host inputs.
- The **environment briefing publisher** atomically exposes redacted identity,
  tool, service, durability, capability, and verification facts without
  modifying the managed repository or its instruction files.
- **Network control** compiles the effective routes and publications, verifies
  them actively, and gates credentials on current denial evidence.
- The **runtime adapter** creates, inspects, pauses, stops, and removes exact
  owned resources. External-target adapters use the same plan and ownership
  principles without becoming implicit environment backends.

## Opening a project

Starting or opening an environment follows a fixed order:

1. Resolve project identity and load one stable snapshot of `spacesuit.yaml`.
2. Reject duplicate keys, unknown fields, invalid types, ambiguous targets, and
   authority-bearing command-line overrides.
3. Resolve capability ancestors from the root downward and build the effective
   authority tree.
4. Discover host, runtime, and target capabilities read-only.
5. Reject any requested behavior that cannot be represented, enforced, or
   inspected exactly.
6. Lock the minimum affected scope and journal the operation intent.
7. Validate the fully resolved Dev Container and Compose consequences, then
   create or reconcile owned storage, networks, compute, services, and
   transport with stable idempotency keys.
8. Inspect realized state and compare it with the plan fingerprint.
9. Run required allow and denial probes from every applicable workload origin.
10. Materialize only the credentials and authentication required by the
    requested interfaces, and only after those checks pass.
11. Publish the redacted environment briefing from the accepted plan and
    verified realized state.
12. Admit the requested interfaces. A native Codex session starts the official
    matching harness and attaches the official native client. An
    environment-side agent CLI starts directly inside the admitted boundary.

A failure before step 6 creates no provider resources. A later failure leaves
an inspectable partial operation with receipts; it is never reported as a
successful environment.

## Several doors, one environment

Every interface selects an existing environment identity and operates on its
managed state:

- **VS Code** reads `.devcontainer/devcontainer.json`. Its host-side
  `initializeCommand` runs `spacesuit start`; the extension then connects its
  environment-side server and opens `/workspace`.
- **Native Codex** is launched by `spacesuit open`. The official native TUI
  connects through authenticated opaque host-loopback transport to the exact
  matching harness inside the environment.
- **An environment-side agent CLI** runs in an attached TTY or the VS Code
  integrated terminal. Its process, tools, and account state live inside the
  environment; Codex and Claude Code are examples of official CLIs that can be
  configured this way.
- **A headless caller** starts bounded work in the same environment without an
  interactive terminal or editor.

The interfaces do not synchronize files with each other. They use the same
managed filesystem directly. Integrated terminals, editor tasks, debugger
adapters, language servers, tests, and agent tools therefore see the same Git
state, dependencies, services, and processes.

VS Code is also useful with no agent running. In that case Spacesuit does not
start an agent harness or project agent session, and agent-specific
authentication is not a prerequisite for editor attachment.

## While the environment runs

Spacesuit supervises lifecycle and enforcement metadata, not model payloads.
It tracks process state, service health, resource use, network-control health,
transport state, credential lifetime, ownership receipts, locks, and leases.
Prompts, model output, official agent protocol frames, and user file contents
do not enter controller logs.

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
- parse, rewrite, or proxy an agent application protocol;
- implement an editor or require a custom editor extension;
- replace official agent commands, approvals, attachments, skills, MCP, or
  subagent behavior;
- infer grants from repository content, runtime defaults, or ambient contexts;
- treat labels or resource names alone as ownership proof; or
- silently switch runtimes, targets, engine choices, paths, or network
  mechanisms after a failure.

Continue with the [Codex boundary](codex-boundary.md),
[capability model](capability-model.md), and
[environments and state](environments-and-state.md). For the editor path, see
[Dev Containers and VS Code](../guides/dev-containers-and-vscode.md).
