# Update and rollback

Spacesuit never silently installs its own controller, environment contract, or
state migration. Host-control contract `1.0.0` exposes exactly three global
update actions:

```text
spacesuit update preview [release]
spacesuit update apply [release]
spacesuit update rollback [release]
```

Preview is read-only. Apply and rollback require destructive authorization
bound to the exact release, current state, and candidate plan.

## Preview

Preview evaluates the selected verified release against:

- native host OS, architecture, package trust, and local runtime window;
- configuration, resolved-plan, host-control, machine-output, journal, and
  every durable state schema;
- environment image/build digest and both Linux architectures;
- one-primary-container realization, pinned short-lived setup-helper artifact,
  namespace-scoped kernel-policy contract, native host policy DNS and gateway,
  departed-helper proof, and provider-cell evidence window;
- current official native Codex client/Linux app-server pair and public
  app-server contract;
- enabled Radio state, backend exec/attach and standard-input/output
  capabilities, optional Remote raw-tunnel and loopback-WebSocket capabilities,
  Slack app manifest, provider-contract versions, and active controller
  generation;
- external Kubernetes target and enforcement compatibility;
- required migration order, interruption behavior, capacity, and locks; and
- the supported rollback point and every irreversible effect.

The result separates implementation/state changes from authority changes. An
update cannot add a host path, route, credential, engine, privilege, device,
GPU, publication, target identity, sharing grant, or Radio capability absent
from `spacesuit.yaml`.

If any required artifact, schema transition, environment, active Codex pair,
Radio app-server contract, handoff state, enforcement topology, or target is
incompatible or unverified, preview reports it and apply performs no
installation or migration.

## Artifact verification

Native packages and environment artifacts are acquired into private owned
staging. Before activation, Spacesuit verifies the published digest, signature,
provenance, software bill of materials, target platform, and signed
compatibility manifest. Failure removes only the incomplete owned staging
object and leaves the active installation and durable state unchanged.

Versions outside the signed manifest fail preflight. Reader tolerance for an
unknown field is not evidence that a release supports that schema.

## Codex version selection

Spacesuit release updates and `codex.version` are separate contracts. An exact
Codex SemVer remains pinned until configuration changes. `latest` resolves
once for each new session to one exact verified native-client/Linux-app-server
pair.

During a transient discovery outage, an exact pin may use its verified cache.
`latest` may use only the last previously verified exact pair when no newer
release is known, and Spacesuit emits a prominent stale warning. A known newer
incompatible or unverified release blocks `latest`; it is never hidden by
silently selecting an older cached pair.

An existing session retains its exact selected pair. Updating Spacesuit does
not replace that pair or terminate the session without the previewed operation
contract and authorization.

## Apply

Apply reacquires and revalidates the preview, obtains the affected locks,
journals update intent, checkpoints required controller metadata, performs
compatible migrations in declared order, and activates verified artifacts
atomically where the host supports it.

Durable workspace, Codex-session, service, engine, registry, controller-journal,
and Radio state remain distinct from replaceable compute, images, caches, and
staging. If recreation is required, preview identifies every affected scope
and what remains retained.

## Interrupted update

Every migration names its input/output schema, integrity check, recovery
artifact, and interruption points. On restart, Spacesuit compares the journal,
stored version markers, immutable receipts, and current files before continuing
or rolling back. It never guesses whether partially written state belongs to
the old or new release.

An unknown or incompatible schema blocks mutation. The prior binary and
recovery material remain available whenever their rollback contract is still
valid.

## Rollback

Rollback support is declared by the signed release manifest. Preview identifies
the native artifact, configuration reader, state/journal schemas, environment
artifact, Codex pair, Radio contracts, external targets, and durable-data
effects.

Rollback applies only with verified artifacts, a supported reverse transition,
and exact authorization. If a migration is intentionally irreversible, apply
requires the declared durable checkpoint/export first and reports that the
prior release cannot be reactivated against migrated state.

See [release evidence](../project/release-evidence.md),
[recovery](recovery.md), and
[the Codex boundary](../concepts/codex-boundary.md).
