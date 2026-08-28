# Capability model

`.devcontainer/spacesuit.yaml` and its explicit typed invocation overrides
are the only owner inputs that can grant authority. Environment values grant
only when that configuration names them. Images, Dev Containers metadata,
provider defaults, Slack messages, and model output cannot add authority.

The simple project sections compile into one closed internal capability plan.
The internal hierarchy is not another user configuration surface. Disabled or
omitted project choices produce no provider effect.

## From request to observed reality

Spacesuit keeps five states separate for every canonical capability:

1. **Requested** is the owner-authored choice.
2. **Effective** applies hierarchy, dependencies, and suppression without
   broadening the request.
3. **Realized** is what the selected provider reports it actually created or
   denied.
4. **Verified** is the result of current inspection or negative probes bound
   to the same plan and capability parameters.
5. **Residual** names authority or uncertainty that remains after realization
   and verification.

A support observation is immutable, time-bounded, and tied to the exact
parameter digest of one canonical capability. Unsupported, stale,
contradictory, ambiguous, substituted, or unverifiable facts stop work before
resource mutation or credential delivery. A requested denial alone is never
reported as an enforced denial.

Sensitive provider facts use typed forms. Host engine access remains exactly
`deny` or `raw`; a private engine separately records
daemon mode, storage driver, active-or-null snapshotter, and exact privilege
requirements. Privileged mode, no-new-privileges, Linux capabilities,
seccomp, user and host namespaces, dedicated `SYS_PTRACE`, and GPU selection
remain independent leaves. Generic device or capability fields cannot stand
in for them, and raw GPU device identities do not enter public output.

The current provider realizes explicit NVIDIA GPU grants on Docker Desktop for
Windows and verifies the resulting device request exactly. Other GPU vendors,
runtimes, and platforms remain unsupported and fail before project mutation or
credential release. Spacesuit does not own or operate registries; projects may
use external registries or define project-local registry services.

Raw host-engine access is intentionally reported as expanded
host-administrative authority. Denial carries no endpoint and never falls back
to a private engine or alternate control channel.

## Safe changes

Changing a plan produces a deterministic diff. If a previous plan realized a
grant that the new plan removes or changes, the diff identifies the stale
grant and the inspection, negative probe, or both required to prove its
removal. Mutation, attachment, credential delivery, or reuse remains blocked
until every proof belongs to that exact old-plan/new-plan pair.

`spacesuit policy` renders the redacted plan and policy report for a project or
environment. It fails closed when current provider observations are absent;
it does not substitute requested configuration for realized or verified
authority. Secret values, generated content, raw host-private paths, raw
device identities, and provider-private identifiers remain outside the view.

See [Capabilities and authority](capabilities-and-authority.md) for the owner
model and [Configuration reference](../reference/configuration.md) for the
authored fields.
