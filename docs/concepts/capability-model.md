# Capability model

`spacesuit.yaml` is the only input that can grant authority. A command-line
selector chooses an operation or environment; it cannot add a filesystem,
credential, network, engine, privilege, device, identity, sharing, or Radio
grant. Provider defaults cannot add one either.

Capabilities form one closed hierarchy. Disabling an ancestor suppresses all
of its descendants, even when a descendant remains visibly configured. The
compiler preserves that authored intent and its suppressing ancestor in the
redacted plan, but emits no provider effect for the dormant descendant.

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
`deny`, closed native `mediated`, or `raw`; a private engine separately records
daemon mode, storage driver, active-or-null snapshotter, and exact privilege
requirements. Privileged mode, no-new-privileges, Linux capabilities,
seccomp, user and host namespaces, dedicated `SYS_PTRACE`, and GPU selection
remain independent leaves. Generic device or capability fields cannot stand
in for them, and raw GPU device identities do not enter public output.

Mediated host-engine access and GPU assignment are contract reservations only
in this product cut. The current provider rejects their nonempty selection
before mutation or credentials. Spacesuit does not own or operate registries;
projects may use external registries or define project-local registry services.

Raw host-engine access is intentionally reported as expanded
host-administrative authority. Closed mediation must prove that raw transports
and Docker-compatible APIs are unreachable and that each child is validated
and enrolled before it starts. Denial carries no endpoint and never falls back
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
