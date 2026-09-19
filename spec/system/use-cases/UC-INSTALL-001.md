---
id: UC-INSTALL-001
aliases: []
type: use-case
title: Install verify update and remove the standalone local product
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-27'
modules_involved: [codex, configuration-policy, environment, host-control, platform]
supports: [HLR-PLATFORM-006]
---

# UC-INSTALL-001: Install verify update and remove the standalone local product

## Journey overview

An ordinary non-administrator developer on a clean supported host verifies and
installs a signed Spacesuit release into user-owned locations, confirms its
exact local prerequisites and compatibility contract, opens an environment
without a Spacesuit account, hosted control plane, or elevation request,
previews and applies a compatible update, and later removes the application
without deleting retained work or unrelated host state.

## Sequence diagram

```mermaid
sequenceDiagram
  participant U as Developer
  participant P as Package and release manifest
  participant H as Native host control
  participant R as User-selected local runtime
  U->>P: Verify signature, digest, SBOM, provenance, and license
  U->>H: Install and run doctor
  H->>R: Inspect explicit prerequisite and compatibility facts
  R-->>H: Versioned capabilities
  H-->>U: Local readiness or exact unsupported reason
  U->>H: Preview and apply a compatible update
  H-->>U: Version, migration, authority, and rollback disposition
  U->>H: Uninstall while retaining selected durable work
  H-->>U: Removed application objects and retained-data report
```

## Steps

1. Download the native artifact through a user-selected channel and verify its
   published signature, digest, SBOM, provenance, source revision, and license.
2. From an account unable to approve elevation, install only into user-owned
   locations, make the native Windows executable discoverable through an
   installer-owned current-user PATH entry, and run local prerequisite
   discovery. Name every required user-installed external runtime and reject
   an unsupported or unverifiable version before any project or credential
   work.
3. Run version, doctor, and a first local environment journey without signing
   into a Spacesuit account, contacting a Spacesuit control plane, or emitting
   default Spacesuit telemetry.
4. Check for an update only when requested or explicitly configured, preview
   artifact, compatibility, configuration, state, authority, durable-data, and
   rollback effects, then verify integrity before atomic activation.
5. Exercise the supported rollback disposition or recover the prior verified
   version when activation fails before acknowledgement.
6. Uninstall application-owned binaries and replaceable data while retaining
   every selected durable workspace and Codex-session scope. Report any manual
   prerequisite removal separately, remove only an installer-owned Windows
   PATH entry, and never remove unrelated host resources.
7. When an optional administrator-provisioned runtime facility needed for a
   restricted containment verdict is absent, continue to support ordinary
   explicitly broader operation without elevation. Reject an explicit
   restricted request before mutation and name the missing facility.

Failure paths cover an elevation attempt, invalid signature, missing SBOM or
provenance, unknown license, unsupported host or runtime, unavailable optional
restricted facility, offline operation, corrupt download, incompatible Codex
pair, interrupted activation, migration failure, rollback failure, and
ambiguous ownership during uninstall.

## E2E scenario

```gherkin
Given a clean supported host and a published Spacesuit release
When the developer verifies installs uses updates and uninstalls the product
Then every activated artifact has verified identity integrity origin and license
And required external prerequisites and unsupported versions are explicit
And core local use requires no Spacesuit account hosted service or default telemetry
And install update ordinary use and removal require no host administrator access or elevation
And an unavailable optional restricted facility neither blocks explicitly broader operation nor permits silent fallback
And update never mixes incompatible components or silently changes authority
And uninstall removes only proven application-owned objects while preserving selected durable work
```

## Metrics / SLIs

- Zero unverifiable artifact activation, silent installation, or incompatible
  host/environment Codex pair in the release matrix.
- Zero default Spacesuit telemetry destinations during clean install, first
  use, update, rollback, and uninstall.
- Zero unowned removal or unselected durable-data loss during uninstall.
