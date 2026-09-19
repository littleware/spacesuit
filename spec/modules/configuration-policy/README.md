# Configuration and policy module

This module owns the versioned `spacesuit.yaml` contract, configuration source
provenance, strict hierarchical capability semantics, backend requirements,
the immutable redacted resolved plan, plan-diff classification, and the report
that distinguishes requested, effective, realized, verified, and residual
authority.

Its records of truth are the configuration schema, `RequestedPlan`,
`ResolvedPlan`, `PlanDiff`, and `PolicyReport`. It is the only module allowed to
define grant semantics. Operational options, environment variables, backend
fragments, and vendor defaults cannot create, enable, broaden, or mutate a
capability. A disabled ancestor suppresses every descendant, host-engine access
must be an explicit deny, mediated, or raw decision, unsupported requests fail before
creation, and secret bytes never enter a plan. Cache, build-import, and service-
network sharing authority exists only as named leaf grants beneath the closed
sharing subtree; environment records may reference active grants but cannot
create or restore them. Every emitted capability field uses the canonical path
vocabulary, and every persisted diff/report surface uses redacted provenance,
closed reason codes, and digest-only private identities.

The frozen initialization template authors a visible broad grant that enables
the engine subtree and allows the selected backend host endpoint. A strict
configuration authors host denial and no endpoint. The compiler infers neither
choice and must report the generated raw access as host-administrative residual
authority.

Git-backed instruction, skill, MCP, Codex-configuration, and file context is
declared by credential-free URL and exact ref, then bound in the private
projection plan to a resolved commit, selected-content digest, immutable cache,
and deterministic explicit-overlay order. Imported content cannot select host
authority. A command secret names only an owner-local command registration in
project configuration; typed argv and one-use consent for the exact plan and
execution digest are added at local plan acceptance. Commands are host-only,
shell-free, bounded, and lifecycle-specific. Literal plaintext secret sources
are invalid, and configured managers remain distinct provider adapters.

The module provides versioned configuration, plan, diff, target-claim, backend-
capability-input, and policy-report interfaces under
`spec/system/interfaces/configuration-policy/`. It does not create
resources, store secret values, or authorize cleanup. Radio is one optional
closed capability: omission is disabled, explicit enablement is plan-bound,
and provider messages, credentials, local pairing state, and operational
selectors cannot create or broaden it.
