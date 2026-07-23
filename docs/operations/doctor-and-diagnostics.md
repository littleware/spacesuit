# Doctor and diagnostics

`doctor`, `status`, and `inspect` expose host/runtime facts, exact Codex
pair, plan fingerprint, requested/effective/realized/verified authority,
resources, services, routes, engines, external targets, registries, state, locks,
leases, storage attribution, and safe next actions in human and versioned
machine formats.

Controller logs exclude prompts, model payloads, model output, credentials, and
user file contents. Active segments seal before 16 MiB; closed segments retain
at most 7 days; hard totals are 256 MiB per environment and 2 GiB globally.
Host-private paths are typed-redacted.

A diagnostic bundle is local-only, created by an explicit command after a
component/file manifest preview and consent. Nothing uploads automatically.
