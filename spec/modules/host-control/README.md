# Host control module

WP-024/ADR-025 places eligible default-allow lifecycle ownership and bounded
published project inputs in the optional Runtime Controller. Native commands
publish inputs and request the shared lifecycle, then exit. Local-only and
native-strong execution use that same lifecycle; the native worker described
below is retained only for strong mode. Migration transfers one writer without
replacing live compute. Controller credentials are project/consumer scoped;
Hub credentials and private session keys remain separate.

This module owns the native command and operational-request surface, immutable
project/environment/resource identities, lifecycle state machine and journal,
ownership graph, locks, fenced leases, collision-free allocation,
reconciliation, stable errors and machine envelopes, diagnostics,
updates, and cleanup orchestration.

Its records of truth are environment identity and state, lifecycle events,
ownership proofs, retention decisions, resource receipts, and run records.
Only this module authorizes controller-owned mutation or cleanup, and it
does so only with exact ownership evidence. Model-generated commands never enter
the host runner. Durability classification is not destructive authority. The
controller journal remains host-owned and is never delegated to a provider. V1
exposes no recursive managed-environment API.

The module provides operational request/outcome, lifecycle, ownership,
retention, run, lease, error, and JSON/JSONL contracts under
`spec/system/interfaces/host-control/`. Provider resource handles are
observations, not cleanup authority.

When Radio is explicitly enabled, this module owns ephemeral local bootstrap
and administration of the installation Hub, provider/project registration,
panic/uninstall controls, and the optional Runtime Controller. Hub routing,
provider credentials, delivery state, and content remain owned by Radio.

The same closed Rust runtime-control library serves the native launcher and the
resident Controller. The privileged Controller is deployed only after explicit
local enablement and exposes observe and retained stop for exact
environments registered by local `spacesuit launch`, plus restart for
default-allow environments, plus Fresh creation/cancellation under a current
locally registered host/project/template permission through
`IFC-HOST-CONTROL-RUNTIME-002`. It has no provider credential, provider
listener, project mount, arbitrary runtime request, or remote purge. Fresh uses
one separately enabled ordinary-user native worker and the common native
launcher; ordinary Radio setup and administration remain ephemeral. When
disabled, no privileged resident process
or engine socket mount exists. Provider events, Hub content, and agent processes
cannot call the local administration surface or grant Controller authority.
