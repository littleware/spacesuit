---
id: FR-BACKEND-KUBERNETES-003-INPUTS
aliases: []
type: fr
title: Prepare portable images and explicit cluster-resident inputs
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Prepare portable images and explicit cluster-resident inputs

## Requirement statement

The system SHALL reuse the existing project image/build selection, managed
Git workspace, projection capture and authentication policies. Registration
resolves an existing published image to its verified image-index
digest with explicit owner registry credentials and existing signature trust and saves only selected bounded private inputs. Native computers need
not remain online. Remote launch cannot choose new images, mounts, credentials,
commands, build recipes or repository replacement.

A cluster PVC binding names its exact namespace/claim UID, safe relative path,
target and RO/RW mode. The Controller verifies compatible attachment topology,
direct file/directory semantics and least path exposure. RO writes fail; RW
writes reach that selected source. Copy is one-way. A live laptop path is not
a cluster binding and fails explicitly; no silent snapshot or widened mount.
Copied credentials and credentials created by an environment-local Codex login
renew in their existing destination. Live auth requires an explicitly selected
cluster file and verification of the upstream version's in-place write-back
against IFC-PROJECTIONS-MATERIALIZATION-001 INV-2/INV-4. Source-path replacement
requires explicit rebinding; it is not a promised live-file refresh mechanism.
Neither hosting credentials nor whole home directories are projected.
Existing configuration determines authentication selection and live/copy mode.
Environments selecting the same live authentication source bind the same exact
cluster file read/write, including upstream refresh writes. Their remaining
Codex-home state stays independent; source realization does not redesign login
or token refresh.

Private registration maps existing enabled
live declarations to exact cluster sources; target and access remain derived
from the accepted project plan. One shared projection/authentication pipeline
serves both providers through physical source and file/mount effects. Host
seeding/refresh is explicit and one-way. Reconnection or ordinary launch never
automatically overwrites a cluster source; upstream Codex renewal inside the
cluster retains its existing behavior. Manual refresh of an existing live file
writes in place so existing bindings observe the updated bytes.

## Acceptance criteria

```gherkin
Given copied input and separate live RO and RW cluster files are registered
When the client disconnects and the environment reads and updates its inputs
Then copy remains independent and RO modification is denied
And only the selected RW source reflects the write
And a live laptop source is rejected without copying its credential
```

## Data, errors and evidence

Validate K04, K14-K17, K23 and K28. Test missing/foreign claim, unsafe subpath,
in-place file visibility, directory child replacement, explicit file rebinding,
access-mode conflict, unavailable image/auth and unqualified storage. Default
user-namespace bindings require idmapped-capable filesystems; NFS is rejected
without a copy or root fallback.
Use the closed inputs/errors in IFC-BACKEND-KUBERNETES-PROVIDER-001.
Individual I/O is bounded; retry does not authorize another target, broaden
policy or erase uncertainty. SPEC-BACKEND-KUBERNETES-001-HOSTING supplies the
exact operational rules and WP-026 acceptance.md supplies executable procedures.
