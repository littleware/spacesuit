---
type: feature-tasks
feature_id: '023'
title: Remote restart with fresh strong-network admission
status: draft
owners: ['@emyhrer']
created: '2026-09-02'
updated: '2026-09-02'
plan_ref: spec/work-packages/023-strong-network-remote-restart/plan.md
---

# Tasks: Remote restart with fresh strong-network admission

## T001 - Freeze the single secure restart authority path

- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-008, FR-HOST-CONTROL-002-LIFECYCLE, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-004-HEALTH]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
- Steps:
  1. Confirm WP-021/G10 and separate owner activation.
  2. Source-review native Windows and macOS policy services plus Docker Desktop
     and OrbStack namespace restart behavior.
  3. Select one private authenticated generation-fenced coordination path and
     freeze stop, closed start, install, verify, release, retry, and recovery
     ownership.
  4. Prove why no smaller reuse of existing components can meet the requirement
     before proposing any new resident process or store.
- Done when: one owner-approved architecture removes the ADR-018/ADR-022
  ambiguity and has no general runtime or network-policy API.

## T002 - Implement exact default-deny remote restart

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-004-HEALTH]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
- Steps:
  1. Advertise the capability only for an exact current registration with a
     healthy matching native policy authority.
  2. Invalidate the old admission, keep startup closed, and reuse the existing
     external helper and verification pipeline for the new namespace.
  3. Advance generations and reopen the exact Hub route only after successful
     admission and app-server readiness.
  4. Reject every creation, override, policy change, stale identity, or broader
     authority before runtime mutation.
- Done when: the exact retained default-deny environment restarts remotely and
  no unverified workload process runs.

## T003 - Qualify failure closure and supported hosts

- Depends on: [T002]
- Impacts:
  - Requirements: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003]
- Steps:
  1. Inject process, host-service, engine, helper, verification, socket, timeout,
     crash, stale-generation, duplicate, and uncertain-result failures.
  2. Prove allowed model/Hub connectivity and the complete required denial
     matrix after successful restart.
  3. Run real Windows Docker Desktop and required macOS Docker Desktop/OrbStack
     qualification and publish one concise result.
- Done when: the activated package gate is owner-accepted and no claim exceeds
  the real-host evidence.

