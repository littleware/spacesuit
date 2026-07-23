# Doctor and diagnostics

Spacesuit separates host readiness, environment health, and plan inspection so
that a diagnostic command never has to mutate the system to learn what is
wrong.

## The three primary views

| Command | Scope | Answers |
| --- | --- | --- |
| `spacesuit doctor` | Host and configured dependencies | Can this host, runtime, architecture, path setup, and target support the request? |
| `spacesuit status` | Project or environment | What is running, ready, degraded, stopped, partial, or absent right now? |
| `spacesuit inspect` | Accepted plan and owned resources | What was configured, realized, verified, retained, and granted? |

All three are read-only. They are available in human, JSON, and JSONL forms
from the same typed result records.

## What doctor checks

Doctor reports the native host and architecture, supported local runtimes and
contexts, storage and path-sharing behavior, required helper availability,
container platform support, Codex client cache, external-target prerequisites,
and update compatibility metadata.

Checks are specific. “Docker unavailable” is less useful than identifying an
unreachable Docker Desktop Linux context, a Windows named-pipe permission
failure, or an image platform missing for the current architecture. Doctor
does not start the engine, enable a service, change a context, or install a
dependency on the user's behalf.

## What status shows

Status combines lifecycle facts with current safety state:

- exact project, revision, environment, session, run, and operation identities;
- ready, stopped, partial, failed, quiescing, quiesced, or uncontained state;
- service health, hooks, resources, publications, and current ports;
- workspace cleanliness and state durability;
- Codex client/harness pair and transport attachment;
- credential source availability and projection state without values;
- locks, pool leases, heartbeats, and queue position;
- external-target identity, RBAC, routes, and owned objects; and
- enforcement health and per-origin containment evidence.

Unknown or uninspectable state remains unknown. Status never converts a stale
receipt into a current success claim.

## What inspect shows

Inspect connects the plan to reality. It includes the plan fingerprint,
configuration source digest, requested/effective/realized/verified authority,
suppressed capability descendants, residual risk, provider receipts, state
scopes, resource ownership, and safe plan differences.

Sensitive values are replaced with stable safe labels or digests. A redacted
plan is safe enough to compare and automate against, but it should still be
treated as operational metadata because resource relationships may be useful
to an attacker.

## Logs

`spacesuit logs` reads bounded controller and lifecycle events by component,
operation, environment, severity, and time. `--follow` remains bounded and
reports dropped-event counters if a consumer cannot keep up.

Controller logs exclude prompts, model protocol payloads, model output,
credential values, user file contents, and unredacted host-private paths.
Active segments seal before 16 MiB. Closed segments retain at most seven days,
with hard totals of 256 MiB per environment and 2 GiB globally. Reaching a log
limit can remove old replaceable log segments, never durable project state.

## Diagnostic bundles

A bundle is created only by an explicit local command. Before writing it,
Spacesuit displays the exact component and file manifest, exclusions, estimated
size, and destination. Creation requires consent bound to that manifest.

The bundle contains redacted configuration and plan metadata, compatibility
facts, selected bounded logs, ownership receipts, health observations, and
safe command results. It excludes secrets, prompts, model output, repository
contents, and unspecified files. Nothing uploads automatically.

If the manifest changes between preview and creation, the operation stops and
requires a new review. Share only the minimum bundle or extracted records
needed to diagnose the problem.

See [troubleshooting](troubleshooting.md), [machine output](../reference/machine-output.md),
and [security reporting](../security/reporting.md).
