# Projections module

This module owns typed copied snapshots, generated inputs, explicit read-only
and read-write live host views, environment data injection, target claims,
opaque secret handles and snapshots, Git/SSH/cloud/Kubernetes context projection,
instructions, skills, MCP and Codex configuration projection, and the host Codex
authentication-file live binding or copy snapshot.

Additional Git-backed instruction, skill, MCP, Codex-configuration, and file
context is resolved by exact ref to a commit, hashed after include/exclude
selection, cached immutably, and merged with only explicit owner-local
overrides under a deterministic precedence. Repository content never selects a
host path, authentication handle, overlay, or refresh rule.

Its records of truth are projection plans, copy manifests, secret handles,
authentication snapshots, refresh decisions, and materialization receipts.
Each realization mechanism remains distinct. Live views enforce the declared
read-only or read-write access; a writable grant permits changes to that exact
host path and makes no no-write-back claim. Copied inputs replace owned targets
transactionally only on create or explicit recreate; no whole home or ambient
environment is inherited. Selected Codex auth defaults to one exact live
read-write file binding; explicit copy mode moves one way to owned secret
storage. Neither mode grants a network route; publication alone preserves applied mode.
Secret bytes never appear in plans, command arguments, images, ordinary logs,
dry runs, or diagnostics.

Command-backed secrets are a distinct owner-consented host-only source. The
accepted private plan carries direct typed argv with no shell, bounded stdout,
discard-only stderr, timeout/exit handling, and a one-time or refreshable
lifecycle. Project-controlled commands and literal plaintext secret sources
are rejected; configured managers remain provider adapters with opaque entry
IDs.

The module provides projection, target-claim, secret, authentication,
materialization, and refresh contracts under
`spec/system/interfaces/projections/`. It does not own the managed
workspace or Codex session transport.

Radio attachments use a distinct closed projection plan: only a completed
controller-owned staging handle may become a bounded read-only file beneath
the exact job attachment root. Provider URLs, credentials, arbitrary paths,
and cross-job descriptors never enter the environment.
