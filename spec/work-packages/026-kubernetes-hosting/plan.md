---
type: feature-plan
feature_id: '026'
title: Kubernetes hosting delivery and qualification
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-09'
spec_ref: spec/work-packages/026-kubernetes-hosting/spec.md
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-005-TRANSPORT]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
risk_level: high
rollout_strategy: registered-runtime
---

# Delivery plan

## Entry

T001 closes the direct contract, diagrams, threat model and acceptance
intent, runs trusted full validation in the same checkout, and obtains ratification
before production work. G10 and usable WP-024/WP-025 behavior are dependencies;
G11 is required only for advertised collaboration. G12 is independent of G9.

The following implementation-entry decisions remain open:

1. The minimal whole-filesystem persistence mechanism that preserves installed
   packages across Pod/node replacement, supports both privilege modes and Codex's
   sandbox, grants no authority over the Pod network, starts closed on failure or
   full storage, and recreates cleanly for a new image. Nothing the agent writes to
   that filesystem, including with sudo, may run before admission on a later boot.
   Its trial confirms or amends the default-mode capability set. No home-only
   substitute is authorized. Establish its resource and launch cost with the trial.
2. A simple way to apply a staged Codex update before opening the next strong boot.
   Running strong environments defer. No large subsystem or automatic image-only
   fallback is authorized.
3. The bounded local storage fixture for exclusive cross-node reattachment,
   idmapped access, SQLite durability and shared live files. It is qualification
   infrastructure, never a product component.
4. The concrete supported automation paths for real Desktop, VS Code, Slack and
   phone journeys. A substitute protocol client cannot satisfy those cases.
5. Ownership and exact public form of the single automatic cluster setup command.
6. Storage for shared live sources: which claim holds a selected source, who
   creates and removes it, how environments on different nodes share it and how
   an explicit host seed reaches it. Binding stays automatic.

Requirements for those areas remain mandatory. Open decisions are not permission
to claim a complete implementation design or begin a dependent production task.

| Decision | Blocks |
|---|---|
| 1 Persistence | T004 and later |
| 2 Strong next-start update | T006 |
| 3 Storage fixture | T007 and T008 |
| 4 Client automation | T005 and later |
| 5 Setup command | T003 and later |
| 6 Shared live sources | T004 and later |

T002 depends on none of them; the owner may ratify its scope first. The
[feasibility record](../../reports/work-packages/WP-026/feasibility.md) holds the
results this contract relies on and one line for each trial still to run.

## Footprint and ownership

| Area | Bound |
|---|---|
| Shared runtime | One Controller service/executable and admin/preparation types; one registration, launch/Fresh, setup, recreation and update sequence |
| Core | Existing neutral RuntimeBackend, plans, authority and effects; no Kubernetes SDK |
| Provider | One Rust Kubernetes adapter with exact objects, observations and private transport |
| Resident processes | Existing Controller, optional Hub and environment; one network-engine Pod per node; one policy Pod per strong environment |
| Durable state | Existing Controller/Hub stores, environment-owned storage, explicitly retained volume scopes and selected shared sources |
| Startup | One project-image container with closed supervision; reuse verified image runtime and verify updates once |
| Installation | Automatic namespaces, certificates, storage and node settings; generated closed deployment; no administrator-maintained manifest/profile |
| Native access | Transient authenticated API exec/forward; no resident workstation bridge |
| File transfer | One helper only during an explicit seed/refresh, removed by exact UID |
| Qualification | Local k3d, two projects and at most three environments, tiny synthetic data and concise results |

The hosting design's section 1 is the sole seam table. Before nontrivial code,
state expected files, first-party code, processes, retained storage and cleanup.
Any material expansion beyond this contract needs owner direction. Pin/review
the minimal Kubernetes dependency graph and retain Rust 1.94 and rustls/ring.

## Interfaces

One provider request/response envelope carries the provider discriminator. One
inventory format has an optional provider observation. Docker and Kubernetes share
both. The current Runtime Controller wire stays version 5; its transport changes
without a new frame version. Kubernetes owns generated deployment/connection/source
bindings and single-environment engine requests. Configuration owns the project
runtime name and records zero effective engine authority for default Kubernetes
requests. Network admission owns matching compiled/observed rules, never probe results.

Update the shared type consumers and their contract tests together. Do not retain
an obsolete envelope, profile flag or alternate list format as a compatibility layer.
The module's existing CODEOWNERS and trusted validation policy remain applicable.

## Ordered delivery

1. T001: Close the design and entry decisions, align all direct artifacts, validate
   and ratify. Establish bare-Pod/start-path costs without promoting unproven mechanisms.
2. T002, in three separately reviewable parts on Docker: first replace probe-based
   admission with install/read-back/compare, add the ordinary hostname greeting
   barrier once in the shared gateway and measure launch; then implement and qualify
   ADR-013 continuation and same-boot remote control; then extract the shared
   runtime/admin/setup behavior, one envelope and inventory, and runtime selection
   at registration. The public project schema, network guide and CLI reference
   change with the code that implements them, never before.
3. T003: Deliver automatic installation, typed adapter/transport, certificate
   management, node profile preparation and the namespace engine.
4. T004: Deliver useful default environments, approved persistence, automatic live
   source binding and in-place Codex updates.
5. T005: Connect every required real client to the same environment/task using saved
   runtime selection and transient transport.
6. T006: Complete strong mode, concurrent policy startup, policy baseline protection
   and the ratified next-start update mechanism.
7. T007: Qualify faults, drift/open-stream cutoff, automatic node recovery, upgrades,
   backup and exact cleanup.
8. T008: Run all K01-K35 automatically at one frozen candidate and record G12.

Each stage is a separate reviewable result with focused verification. T002 is
independently mergeable before Kubernetes effects. Shared conformance must find
one implementation, not merely passing provider-local tests.

## Performance and rollout

Measure shared launch on Docker in T002. The warm start goal is 2–3 seconds;
Kubernetes p95 limits match Docker: start 15 s, attach 6 s, status 1 s. Record each
necessary step, parallel overlap and total time. Report first pull/provisioning
and storage attach separately. Use event-driven readiness and short justified
failure-recovery waits; never recopy or reverify the image runtime on every start.

Registration freezes the named runtime and available image. Compatible Codex
updates activate in the running default Pod at observed idle. Running strong
environments defer. A required image change uses the separate host build/delivery
workflow and an explicit clean recreation, respecting selected volume retention.
No automatic local-volume or cross-cluster history migration occurs.

System upgrade, rollback and restore require compatible state or a coordinated
quiesced backup. Never run duplicate writers. Environment removal deletes its disk
through claim ownership; Pod replacement and stop preserve it indefinitely.

## Verification

Use focused schema, trace, semantic and direct acceptance checks while authoring;
run the repository's trusted full validation before review or implementation.
T008 runs all 35 cases automatically on local k3d and the required Docker regression
suite. Missing storage/client automation or any required observable is BLOCKED.
Keep results concise and outside the product contract; retain no raw transcript,
credential, user content or generated evidence corpus.
