# State and files

State is divided into `compute`, `workspace`, `codex-session`, `credentials`,
`caches`, `copied-input`, `runtime-overlay`, `service-state`,
`controller-journal`, `engine`, and `registry`. The only valid
dispositions are:

- compute: replaceable or ephemeral;
- workspace and Codex session: durable;
- credentials: refreshable or ephemeral;
- caches, copied input, and runtime overlay: replaceable or ephemeral;
- service state, engine, and registry: durable, replaceable, or
  ephemeral;
- controller journal: durable.

Retention does not authorize destruction. Reset and removal use a separate
exact-scope authorization. The controller journal remains host-owned and is
never delegated to a provider resource or destructive scope. Docker providers
receive every other scope; the external Kubernetes target adapter owns no
environment durability scope.

`/workspace` is never a hidden host-checkout mount or import. Other host files
must use explicit typed projections with source, target, access, lifetime,
refresh, and ownership. Host paths map only to copy or live read-only;
generated and inline non-secret sources map only to generate; context and
environment sources map only to their matching mechanisms; and secret/auth
sources map only to their dedicated opaque channels. Copied targets are
one-way owned snapshots. Live views must be read-only. Target overlaps,
reserved destinations, and mechanism substitutions are invalid.

Exports name included scopes and exclude secrets by default; including a
secret requires a separate explicit export choice. Reset and removal always preview
the exact scopes and ownership proof. Worker reuse may reset selected
`service-state`, but never the controller journal.
