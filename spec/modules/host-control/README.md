# Host control module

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
controller journal remains Controller-owned and is never delegated to a provider. V1
exposes no recursive managed-environment API.

The module provides operational request/outcome, lifecycle, ownership,
retention, run, lease, error, and JSON/JSONL contracts under
`spec/system/interfaces/host-control/`. Provider resource handles are
observations, not cleanup authority.

When Radio is explicitly enabled, this module owns ephemeral local bootstrap
and administration of the installation Hub, provider/project registration,
panic/uninstall controls, and Controller bootstrap. Hub routing,
provider credentials, delivery state, and content remain owned by Radio.

ADR-025 assigns default-allow project registration, inventory and lifecycle to
the existing resident Controller. Native commands prepare selected inputs/images,
submit requests and attach clients, independently of Radio enablement. The Hub
uses the same closed lifecycle interface and retains provider/session credentials.
Only strong-mode enforcement/admission requires the existing native authority.
Private administration accepts selected prepared inputs; provider events and
agent processes cannot supply arbitrary runtime policy or grant that authority.
