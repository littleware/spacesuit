# Update and rollback

Spacesuit never silently updates its own controller, environment contract, or
state schema. Update checks are requested explicitly or enabled by the owner,
and applying a Spacesuit update is a separate authorized operation.

Codex pairing follows the project's `codex.version` policy instead. An exact
version remains pinned. `latest` explicitly authorizes Spacesuit to resolve and
acquire the current official native-client/Linux-harness pair on every start or
open. The resolved release and artifact changes are shown before launch; an
older cached pair is never presented as latest.

## Preview

`spacesuit update check` reports available signed artifacts and compatibility
facts without downloading or changing state. `spacesuit update preview`
evaluates the selected release against:

- native host, architecture, and local runtime;
- current configuration schema and resolved capability plan;
- controller journal and every durable state schema;
- exact environment image and external-target compatibility;
- current native Codex client and environment harness pair;
- required migration order, interruption behavior, and disk space; and
- supported rollback point and any irreversible effects.

The preview identifies authority changes separately from implementation
changes. An update cannot add a host path, route, engine, credential, device,
or privilege that is absent from `spacesuit.yaml`.

## Artifact verification

Native artifacts and images are fetched into private staging. Spacesuit checks
the published digest, signature, provenance, software bill of materials,
platform identity, and release compatibility manifest before activation.
Verification failure removes only the incomplete staging object and leaves the
active installation unchanged.

`codex.version: latest` is resolved to one exact release for each start or open
decision. Spacesuit retrieves and caches matching official native and Linux
artifacts, then verifies that pair before use. Failure to resolve, acquire, or
verify the current latest pair blocks launch rather than falling back to an
older cache entry. A pinned exact version does not advance during a Spacesuit
update unless the configuration changes.

## Apply

Apply acquires the affected locks, records an update intent, checkpoints the
current controller metadata, performs compatible migrations in declared
order, and activates verified artifacts atomically where the host supports it.
Existing durable workspace and session state remain distinct from replaceable
compute and images.

If the environment needs recreation, the preview says so and shows which state
is retained. A current session is never terminated without the operation's
explicit policy and authorization.

## Interrupted updates

Each migration has an input schema, output schema, integrity check, recovery
artifact, and interruption point. On restart, Spacesuit inspects the journal
and stored version markers before continuing or rolling back. It never assumes
that a partially written state directory belongs to either version.

An incompatible or unknown schema blocks the new binary from mutating it. The
old binary is retained when its rollback contract remains valid.

## Rollback

Rollback support is declared per release. A rollback preview identifies the
native artifact, configuration reader, state schema, environment artifact,
Codex pair, and durable data effects. Reader tolerance for an unknown field is
not evidence that an older release supports the newer state.

If a migration is intentionally irreversible, Spacesuit requires a durable
export or checkpoint before apply and states that the prior release cannot be
reactivated against the migrated state.

See [release quality](../project/release-quality.md), [recovery](recovery.md),
and [the Codex boundary](../concepts/codex-boundary.md).
