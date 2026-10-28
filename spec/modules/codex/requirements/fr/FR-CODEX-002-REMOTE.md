---
id: FR-CODEX-002-REMOTE
aliases: []
type: fr
title: Prove the official remote execution boundary
status: draft
module: codex
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-29'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-002]
depends_on: []
applies_nfr: [NFR-PLATFORM-SEC-001]
---

# FR-CODEX-002-REMOTE: Prove the official remote execution boundary

## Requirement statement

The system SHALL run one pinned official `codex app-server` inside the primary
container of the selected environment and support both the unmodified official
native client through `codex --remote` and Codex Desktop through its exact
source-qualified built-in SSH and official `codex app-server proxy` flow so all
direct agent tools execute there. Desktop SHALL attach to the managed existing
app-server and exact selected thread without starting a second server.
Spacesuit MAY implement a native Rust client of documented, version-qualified
app-server methods in the installation-scoped Radio Hub. That client SHALL
reach the existing app-server only through the selected environment's private
authenticated session under FR-CODEX-005-TRANSPORT's connected-client rule and SHALL hold no runtime-engine
credential, project mount, or Runtime Controller authority. Spacesuit MAY place one native Rust
compatibility shim at a controlled app-server transport boundary to translate
only source/schema-qualified absolute-path metadata when the locally known
client platform, initialization response, and observed path syntax prove that
translation is required. Versions SHALL be recorded but SHALL NOT be the
activation allowlist. Spacesuit SHALL NOT implement a replacement harness,
model API, terminal UI, general protocol proxy, private-protocol fallback,
arbitrary content rewriting, or environment-side Spacesuit driver process.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Official CLI Remote feasibility
```gherkin
Given the exact source-traced official pair and a temporary protected transport are ready
When TC-ACC-CODEX-001 check F-1 runs
Then the official codex --remote client completes one real container-side tool operation
And any required Windows/Linux path translation changes only recognized path metadata selected by handshake and content
And compatible traffic and all non-path content pass unchanged
And path loss fails visibly without host-side Codex or tool execution
```

### AC-2: Production Remote boundary
```gherkin
Given G1 is accepted and an exact supported official pair is selected
When the production Remote contract and its assigned platform security reliability and performance testcases run
Then one in-environment app-server and every direct tool remain in the selected primary environment
And the official native client reaches it only through the protected host-loopback tunnel
And the tunnel is byte-opaque except for the bounded path-metadata compatibility shim when structurally selected
And any behavior that requires arbitrary rewriting a host harness or fallback is rejected
```

### AC-3: Desktop joins the existing app-server thread
```gherkin
Given TC-ACC-CODEX-001 checks F-1 through F-4 passed and the shared app-server is still running
When the exact Codex Desktop build connects through its built-in SSH flow with its source-qualified bootstrap suppressed
Then its official app-server proxy attaches to that running app-server
And Desktop resumes the exact existing thread and completes a real container-side tool operation
And no second app-server command interceptor general protocol shim or host fallback exists
```

## Data requirements

- Inputs: One verified image runtime and observed compatible client tuple,
  source-qualified Desktop build, selected
  environment, version-specific generated app-server schema digest, protected
  transport, and the applicable feasibility or production testcase inputs.
- Outputs: Per-testcase verdicts, native-client and app-server process
  identities, primary-container and direct-tool locations, and the applicable
  feasibility or production compatibility verdict, including whether the
  bounded shim ran at the controlled official-client, Hub-to-session, or
  managed environment-socket boundary.
- Validation rules: Use unmodified official binaries and documented app-server
  methods. Every direct tool must execute inside the selected environment. No
  host harness, second app-server, second agent container, sidecar, general
  protocol proxy, private-protocol parser, arbitrary wire rewriter, or model API
  implementation may satisfy a scenario. The sole exception is the bounded
  path-metadata shim defined above; it retains no frames or content.

## Error handling

- Any required production-contract failure produces `CDX_INCOMPATIBLE` evidence
  for that observed tuple and assigned cell; it is not retried through protocol
  guessing, a host Codex process, or reduced behavior. A version change alone
  is not incompatibility when the handshake/content rules remain satisfied.
- Transient fixture or transport failures may rerun only after the test report distinguishes infrastructure failure from product incompatibility.

## Edge cases to test

1. native Windows and both macOS architecture attachment paths.
2. MCP stdio, shell escape, browser/tool process, and subagent process location.
3. attachment, approval, and reconnect behavior through the pinned app-server schema.
4. a scenario succeeds only when a host executable is accidentally discoverable.
5. same-platform and already-destination-native paths bypass the shim; mapped
   cross-platform paths translate; unmapped/ambiguous required paths fail; and
   path-looking prompt, command, tool, and error content remains unchanged.

## Observability evidence

- For G1, only the concise secret-free applicable F-1, F-2, F-4, and F-5
  observations required by `TC-ACC-CODEX-001`. For production qualification,
  exact client/runtime identities and assigned-cell
  versions, binary hashes, process trees, container and namespace/cgroup
  identity, host executable sentinels, transport observations proving
  authenticated host-loopback publication and no alternative listener, and
  generated-schema fingerprints under the owning later testcases.

## Open questions

- None.
