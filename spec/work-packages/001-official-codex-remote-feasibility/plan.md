---
type: feature-plan
feature_id: '001'
title: Staged containerized Codex remote-control feasibility
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-21'
spec_ref: spec/work-packages/001-official-codex-remote-feasibility/spec.md
requirements_impacted:
- FR-CODEX-002-REMOTE
- FR-CODEX-005-TRANSPORT
- FR-CODEX-006-CONTROL
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-007
- NFR-PLATFORM-OPS-004
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-RADIO-AGENT-DRIVER-001]
risk_level: medium
rollout_strategy: disposable-feasibility-check
---

# Implementation plan: Staged containerized Codex remote-control feasibility

## Approach

Freeze one upstream candidate, create one disposable Linux container, and run
the five checks in `TC-ACC-CODEX-001` in order. Use official clients and proxy
paths wherever available. The only possible custom code is one bounded
disposable native Rust crate containing the conditional path-metadata shim and
the minimal Radio probe.

## Sequence

1. Record exact source, binary, Desktop, image, host/runtime, workspace, auth,
   nonce, and host-canary identities.
2. Prepare one disposable container with the official Codex binary,
   container-only workspace/auth, and temporary key-authenticated SSH bound to
   host loopback.
3. From the frozen source and generated schema, enumerate only the structured
   path locations exercised by the checks and configure explicit bidirectional
   Windows/container root mappings.
4. Run F-1 CLI Remote through the pass-through-first shim. Run F-2 Desktop's
   ordinary SSH/proxy path first and insert the same shim at the app-server
   socket only if the handshake and path content select it.
5. Run F-3 direct Rust start/resume/progress/final primitives and use the
   official Remote CLI to verify native steer and interrupt against the same
   tagged app-server. Defer Slack to WP-020/G8R.
6. Start one socket-listening app-server and run F-4 CLI/Radio reuse through
   the same conditional CLI path.
7. Without restarting it, enable the source-backed Desktop boot-suppression
   environment and run F-5 through the owner's Desktop UI.
8. Record one concise report, delete all disposable resources, and record the
   G1 verdict.

## Verification

Every positive check requires a real model turn, container-only nonce, harmless
container file, independent container-engine observation, and unchanged host
canary. F-4 and F-5 additionally require the exact app-server PID/start time
and Codex thread reference to remain unchanged. Every shimmed connection proves
that local/handshake platform identity plus observed path syntax—not a version
allowlist—selects translation; compatible path values and all non-path content
remain unchanged; and an unmapped required path fails closed.

## Architecture delta

WP-001 ships no runtime architecture. Its temporary fixture adds one container,
one loopback SSH publication, one authenticated loopback app-server path, and at
most one Rust process. That process may inspect JSON-RPC framing only to
normalize source/schema-qualified path metadata between native Windows and
Linux. It exposes no public listener, contract, or durable state and is removed.
The official Desktop proxy and app-server remain upstream components; `sshd`
performs no Codex interception.

## Stop rules

- Stop when a required path cannot be structurally identified and mapped
  without inspecting arbitrary content; do not invent a heuristic fallback.
- Stop before the Rust limit is exceeded.
- Stop before adding persistence, generalized abstractions, GUI automation,
  generated evidence machinery, or production behavior.
- Do not run F-5 until F-1 through F-4 pass.

## Completion checklist

- [ ] One frozen candidate and fixture.
- [ ] F-1 through F-5 pass in order.
- [ ] F-4 and F-5 preserve one app-server process and exact thread.
- [ ] Shim activation is handshake/content driven, path-only, pass-through when
      unnecessary, and fail-closed when unsafe.
- [ ] No host fallback or second app-server.
- [ ] No production code or reusable test/evidence system.
- [ ] One concise report and complete cleanup.
- [ ] Owner G1 verdict.
