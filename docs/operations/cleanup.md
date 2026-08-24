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

Candidates may include stopped replaceable compute, expired ephemeral objects,
replaced images, eligible caches and log segments, abandoned automatic ports,
owned partial staging, and stale pool members. A running, leased, durable, or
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
contract permits recreation. `spacesuit remove` removes the environment and
only the selected proven-owned scopes.

Each operation has a read-only preview and exact authorization. Omitted scopes
remain retained; an unavoidable impact to an omitted scope rejects the whole
operation. The durable host-owned controller journal is never a provider
destructive scope.

Dedicated workspace and Codex-session state, durable service/engine/registry
state, and Radio durable state are not ordinary garbage. A worker-lease
workspace becomes releasable only after the work has stopped, required results
have been published/exported, exact ownership is proven, and the reset contract
passes. Uncertain workers are quarantined.

## Radio cleanup

Radio lifecycle actions intentionally differ:

- `radio stop` stops the connector but retains bindings and queued/delivery
  state;
- `radio unbind` removes one exact environment binding;
- `radio disable` blocks dispatch while retaining owned Radio state and its
  OS-stored content key;
- `radio panic` closes routes, rejects queued dispatch, and cancels Radio-owned
  work where safe; and
- `radio uninstall preview` inventories without mutation; and
- `radio uninstall apply --authorization <id>` is the only destructive Radio
  operation.

The preview binds its authorization to the exact credential handles, login
entry, and individually enumerated owned files. Apply requires Radio to be
stopped, refuses changed or unknown inventory, removes login autostart, revokes
Slack provider credentials, deletes the spool content key, and only then
revalidates and removes the bounded owned files. It does not change unrelated
environments or local Codex use, and it makes no physical secure-erase claim.

Ordinary TTL cleanup removes owned Radio ingress, normalized input, attachment,
and result bytes when they are no longer needed or reach their hard bounds. It
does not erase durable binding/delivery state or bypass authorization for
uninstall.

## Noninteractive safety

Human mode displays the exact diff and asks for confirmation. Noninteractive
apply requires an authorization identity produced for the same preview. Closed
or redirected stdin never means yes, and authorization for a different
operation or changed set cannot be replayed.

## Removing the application

Removing the native Spacesuit installation and deleting managed environments
are separate decisions. Application removal must inventory configuration,
controller state, credentials, environments, images, networks, volumes,
engines, registries, Radio state, logs, and caches, then preserve every
unselected durable scope and every unowned or ambiguous object.

After material cleanup, the typed result lists what was removed, what was
retained, and what remains recoverable or requires manual review.

See [recovery](recovery.md), [state and files](../reference/state-and-files.md),
and [security limitations](../security/limitations.md).
