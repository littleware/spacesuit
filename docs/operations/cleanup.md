# Cleanup

Cleanup removes only resources whose immutable ownership Spacesuit can prove.
Age, familiar names, prefixes, matching labels, and apparent disuse may identify
a candidate, but none authorizes deletion.

## Garbage collection

```text
spacesuit gc preview
spacesuit gc apply
```

Preview is read-only. It inventories candidates with typed provider/resource
identity, owner, operation nonce, receipt, state scope, disposition, current
lifecycle, selection reason, age, dependencies, and estimated size.

Candidates may include stopped replaceable compute, expired
ephemeral objects, replaced images, eligible caches and log segments,
abandoned automatic ports, and owned partial staging. A running, durable, or
pending-delivery resource is not garbage merely because it is old.

Apply requires destructive authorization bound to the exact operation, scope,
accepted plan where applicable, and previewed candidate set. If any candidate
changes before apply, that object is skipped; Spacesuit does not broaden the
selection to a similarly named replacement.

## Proof before mutation

An object is removable only when all of these remain true:

1. an immutable creation receipt binds it to the current Spacesuit owner;
2. fresh provider inspection returns the same immutable identity;
3. its state disposition and current operation make it eligible;
4. no active lock, lease, delivery, or retained dependency references it; and
5. the exact object is in the authorized candidate set.

Unknown or ambiguous ownership leaves the resource untouched and reports the
manual follow-up. Cleanup never weakens the proof to make progress.

## Reset, recreate, and remove

`spacesuit reset` retains the environment identity and removes only selected
resettable scopes. `spacesuit recreate` replaces only the selected scopes whose
contract permits recreation. Both keep their exact preview and authorization
contract.

`spacesuit remove` removes one environment. Without selectors it discovers the
current initialized project and selects the literal session name `default`.
Use `--project <registered-name>` to select a project shown by `spacesuit list`
without supplying its filesystem path, and `--session <name>` to select a
different environment. Selection still uses immutable ownership records, not
the readable container name.

The optional `-c` or `--component` list accepts only:

- `compute`: the project container, environment network, and transient process
  state;
- `workspace`: the complete managed workspace directory;
- `codex-session`: complete official Codex session storage; and
- `engine`: the environment-private engine and its state.

Omitting the list selects all four. The inert host lifecycle record is removed
only after all four are absent. Selecting fewer components leaves the omitted
components and lifecycle record intact. Environment removal never removes the
shared Radio Hub or Runtime Controller.

With the default `storage.workspace: container` and
`storage.codex_home: container`, these directories belong to the project
container. Removing compute therefore requires selecting both data components.
A scope configured as `volume` can be retained independently. Preview shows
this relationship, and garbage collection never selects a container holding
workspace or Codex data. Docker Desktop group deletion removes the default
container-local directories directly; configured volumes remain.

Shared workloads use explicit commands:

```text
spacesuit remove hub
spacesuit remove controller
```

Each removes only that workload container and its workload-only Docker
resources. Its installation configuration, authentication, routes, journals,
and named volumes remain so the service can be recreated without setup. The
shared system network remains; only `spacesuit remove all` removes it.

`spacesuit remove all` is the deliberate installation-wide resource cleanup. It
accepts no project, session, or component selector. It removes every owned
project environment, both shared workload containers, and their now-unused
shared system network. It retains
installation configuration and authentication, durable Hub/Controller named
volumes, images, build cache, the installed Spacesuit binary, and project
`.devcontainer` definitions. New environments must be launched afterward, and
the removed project workspace and Codex-session history is lost.
Environment activation and `remove all` share one operation-scoped installation
lock, so a new environment cannot appear between inventory and system teardown.

Every form supports `--dry-run`, `-y`/`--yes`, and `--format human|json`.
Preview names the exact ownership-proven effects and retained state. A JSON
apply writes that preview to stderr before mutation, then embeds the same
preview in its result while keeping stdout to one closed JSON
document. An unavoidable impact to an omitted component rejects the operation.

Dedicated workspace and Codex-session state, durable service/engine state, and
Radio durable state are not ordinary garbage. Cleanup never crosses from one
independently owned environment into another.

## Codex Desktop connections

**Known issue:** automatic removal of saved Codex Desktop connections and
projects is deferred until a suitable programmatic operation is available.
Manual removal is the accepted workaround for this release. Automatic
registration remains enabled.

Full environment removal retires the generated SSH alias, the environment's SSH
key pair and pinned host key, and any Desktop setup declaration that Spacesuit
owns. When a container was deleted outside
Spacesuit, the next native activation or SSH reconnect can retire these after
confirming the recorded container is absent. Ordinary stop retains them.

Codex Desktop keeps a separate saved connection after importing that
declaration. Its setup importer cannot remove that saved entry. To finish
cleanup in Desktop:

1. Open **Settings > Connections > SSH** and locate the removed environment.
2. Choose **Delete** for that entry. Wait for each deletion to finish before
   deleting another; Desktop can disable Delete while a deletion is ongoing.
3. Check that the connection and its obsolete project entry are gone. Keep
   connections for environments you still use.

Turning a connection slider off stops reconnection but keeps the saved entry.
If a project remains, remove that saved project through Desktop too. Removing
only a Desktop entry while the Spacesuit setup declaration still exists can
allow a later import to add it again. Complete the Spacesuit cleanup first.
Automatic removal from Desktop's saved list remains unimplemented. This known
issue does not block the current release; the workaround does not make
automatic cleanup a verified feature.

## Radio cleanup

Radio lifecycle actions intentionally differ:

- `radio stop` stops the Hub workload but retains routes, queued/delivery state, and
  Hub-only secrets;
- `radio detach-project-channel --project-id <id>` removes an unused project
  route and refuses one that still has environments or thread attachments;
- `radio disable` blocks provider processing while retaining Hub state; and
- `radio panic` disables and panic-locks Radio until a later local `radio
  enable`.

Ordinary TTL cleanup removes owned Radio ingress, normalized input, attachment,
and result bytes when they are no longer needed or reach their hard bounds. It
does not erase durable route, attachment, or delivery state.

## Noninteractive safety

Environment, Hub, and Controller removal display their exact effects and ask
once for confirmation. Noninteractive removal requires `--yes`; closed or
redirected stdin never means yes. Interactive `remove all` requires the user to
type exactly `remove all`; `--yes` is its noninteractive acknowledgement.
Removal exposes no separate authorization-token ceremony. Reset, recreate,
recovery, and garbage collection retain authorization bound to the same exact
preview, and authorization for a different operation or changed set cannot be
replayed.

## Removing the application

Removing the native Spacesuit installation and deleting managed environments
are separate decisions. Application removal must inventory configuration,
controller state, credentials, environments, images, networks, volumes,
engines, Radio state, logs, and caches, then preserve every
unselected durable scope and every unowned or ambiguous object.

After material cleanup, the typed result lists what was removed, what was
retained, and what remains recoverable or requires manual review.

See [recovery](recovery.md), [state and files](../reference/state-and-files.md),
and [security limitations](../security/limitations.md).
