# Cleanup

Cleanup removes only resources whose ownership Spacesuit can prove. Age,
familiar names, matching labels, and apparent disuse can identify a candidate,
but none of them authorizes deletion.

## Discovery is read-only

`spacesuit gc` first produces a candidate inventory. Each entry includes the
provider, immutable resource identity, owner, operation nonce, receipt, state
scope, current lifecycle state, selection reason, age, and estimated size.

Candidates can include stopped compute, expired ephemeral resources, replaced
images, unused caches, sealed old logs, abandoned automatic ports, and stale
pool members. Running or leased resources are not garbage merely because they
are old.

## Proof before mutation

An object is removable only when:

1. an immutable creation receipt binds it to the current Spacesuit owner;
2. fresh provider inspection returns the same immutable identity;
3. its state scope and retention permit removal;
4. no active operation, lock, lease, or durable dependency references it; and
5. the exact candidate is selected by an authorized cleanup apply.

If any condition becomes false after preview, that object is skipped. Cleanup
does not broaden its selection to a similarly named replacement.

## State scopes matter

Replaceable logs and caches can be reclaimed under retention policy. A
dedicated workspace, durable Codex-session state, the controller journal, and
durable service, engine, or registry state require their own exact reset or
removal operation. A pool lease workspace becomes eligible only after its run
has stopped, required results have been published or exported, the lease is
being released, and exact ownership is proven. Retention classification never
implies destructive authority.

`spacesuit reset` keeps the environment identity but removes only the selected
authorized scopes. `spacesuit remove` removes the selected environment and its
owned scopes. `spacesuit gc` removes already eligible owned garbage across its
chosen scope. Each command has a separate preview and authorization.

## Noninteractive cleanup

Human mode shows the diff and asks for confirmation. Noninteractive apply
requires an explicit authorization token produced for the same operation,
scope, accepted plan, and candidate set. Closed or redirected stdin never
causes an implicit “yes.”

## Uninstall

Uninstalling the native binary does not silently erase environments. An
explicit uninstall-cleanup operation inventories configuration, controller
state, credentials, environments, images, networks, volumes, engines,
registries, logs, and caches, then separates preserved durable data from
authorized removals.

Unowned and ambiguous resources remain untouched and are listed for manual
review. After any material removal, the result identifies what was removed and
what remains recoverable.

See [recovery](recovery.md), [state and files](../reference/state-and-files.md),
and [security limitations](../security/limitations.md).
