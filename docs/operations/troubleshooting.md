# Troubleshooting

Start with the narrowest read-only view:

1. `spacesuit doctor` for host, runtime, architecture, path, Codex, and target
   prerequisites.
2. `spacesuit status` for the current environment, services, enforcement,
   sessions, runs, locks, and leases.
3. `spacesuit inspect` for the redacted plan, authority stages, exact resource
   ownership, and residual risk.
4. `spacesuit logs` for bounded lifecycle events around the failed operation.

Diagnostics classify failures so the next action addresses the cause instead
of widening authority indiscriminately.

## Configuration and plan

Unknown fields, duplicate keys, invalid paths, overlapping targets, missing
engine decisions, suppressed dependencies, and unavailable runtime mechanisms
fail before mutation. The error includes a structural path, stable category,
and safe explanation.

Fix the authored configuration. A command-line flag cannot temporarily grant a
mount, credential, route, privilege, or engine to get past validation.

## Codex pair or transport

A missing native artifact, missing Linux harness, stale discovery result,
unsupported latest release, checksum failure, or mismatched exact version
prevents attachment. Inspect the resolved pair and cache status. Spacesuit does
not launch the harness on the host as fallback.

For an interrupted TUI, distinguish native client exit, authenticated transport
loss, harness exit, and environment stop. Detach preserves the session when its
lifecycle allows; a failed policy control intentionally disconnects it.

## Workspace and Git

Clone errors report reachability, TLS or host-key verification, authentication,
missing ref, submodule, and LFS failures separately. Confirm the configured
remote and typed ref, then inspect Git-host credentials and matching network
routes. The host checkout is unrelated and is not a fallback source.

Before recreate or remove, inspect workspace cleanliness and export valuable
work. Dirty or ambiguous durable state blocks destructive automation.

## Runtime, paths, and storage

Common causes include an unavailable Docker Desktop Linux context, an image
without the current architecture, a host path outside runtime sharing, Windows
drive or UNC ambiguity, symlink/reparse-point escape, exhausted storage, port
collision, or an unhealthy required service.

Doctor reports the exact failed platform fact. Do not move a private file into
a broad shared directory merely to bypass a path validation error; use the
appropriate explicit projection and runtime configuration.

## Authentication

Status distinguishes unavailable source, failed stable capture, unpublished
projection, and target rejection without showing secret content. Check network
reachability independently. Missing host authentication never causes a whole
home-directory import or an empty overwrite of the last complete snapshot.

## Network enforcement

A rejected plan identifies the unsupported rule or uncovered workload origin.
An enforcement-health event identifies each origin as paused, stopped,
running, or unverified and reports the failing inspection or probe.

Do not add an unrestricted route or disable TLS as a generic fix. Repair the
runtime control, correct the destination, or explicitly choose the broader
authority with full visibility of its residual risk.

## Engines, registries, and targets

For host engines, compare the configured endpoint identity with the endpoint
actually exposed. For private engines and registries, inspect their owned
network, storage, health, and durability. For external Kubernetes targets,
check exact server identity, selected context, RBAC operations, route, CNI
enforcement, and ownership UIDs independently.

## Interrupted operations

A partial operation is not automatically a failure to delete. Run
`spacesuit recover` to compare the journal with fresh provider inspection.
Retry only when the offered action has the required idempotency or compensation
evidence. Unknown ownership remains untouched.

## Asking for help

Create a local diagnostic bundle only after reviewing its manifest. Reproduce
with synthetic data where possible and share the minimum redacted records. Do
not publish credentials, prompts, model output, private repository contents, or
sensitive target details.

See [doctor and diagnostics](doctor-and-diagnostics.md), [recovery](recovery.md),
and [security reporting](../security/reporting.md).
