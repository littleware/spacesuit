# Update and rollback

Spacesuit never silently installs an update. A requested or explicitly enabled
check produces a preview of artifact identity, compatibility, configuration,
state, authority, migration, durable-data, and rollback effects. Artifacts are
downloaded to private staging, verified, and atomically activated only when the
host and environment Codex pair remains exact and compatible.

Unknown or unsafe versions fail. Interrupted migrations retain a recovery
artifact. Rollback support and limits are declared per release; no interface
reader permissiveness implies support.
