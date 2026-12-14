---
id: FR-BACKEND-KUBERNETES-003-INPUTS
aliases: []
type: fr
title: Prepare portable images and explicit cluster-resident inputs
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-11-19'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Images and shared live inputs

## Requirement statement

The system SHALL reuse shared image verification, managed workspace acquisition,
projection capture and authentication policies. Registration checks an available
published image, pins its verified digest and platform, and fails before any effect
if it is unavailable, naming that image. Official images are published publicly.
Customized images are built and transferred from the owner's host through the
separate image-build work package. Nothing is built in the cluster.

Registration automatically binds enabled live input declarations to exact cluster
files or directories. The owner never writes claim identities, namespace identities
or a path-mapping file. Environments selecting the same live source bind the same
cluster source. Source identity, mode, target and access remain those authorized
by the project; source realization cannot add a grant or change live to copy.

The shared projection pipeline validates the generated namespace/claim UID and
contained relative path, direct file/directory type, target, access and storage
topology. Reject traversal, symlink escape, conflicting targets, absent files and
unsupported sharing before exposing credentials. A file seed precedes a file
mount; a missing file cannot become a directory or a parent-directory mount.

Copied inputs remain independent. Live RO writes fail; live RW writes reach only
the selected source. A file binding observes in-place writes to that file object;
rename replacement requires explicit rebinding. Directory bindings observe child
replacement. Host seed and refresh are explicit and one-way. Reconnect, attachment,
ordinary launch and retained start never overwrite cluster data with old host bytes.
Refresh of a live file writes in place; uncertain partial writes remain visible.

Live Codex authentication exposes only the selected file with its declared access, never the complete
home. Codex owns renewal; all other home state remains environment-private. Hosting
credentials are never inferred or projected. Remote control selects only registered
inputs and cannot introduce a new image, source, credential or build recipe.

The optional live read-only auth filename grant applies to host acquisition
during explicit seed or refresh. The selected cluster remains authoritative
between imports. The project sees only the published credential.

## Acceptance criteria

```gherkin
Given two environments select the same authorized live source
When registration prepares their bindings automatically
Then both use the same exact cluster file without a hand-written mapping
And their remaining workspace and Codex state is private
When the owner explicitly refreshes that source from the host
Then its existing live bindings observe the in-place update
And reconnect or ordinary start never uploads an older host copy
```

## Data, errors and verification

K04, K14-K17, K23 and K28 cover missing images, private transfer, automatic binding,
RO/RW semantics, safe paths, selected authentication and sharing. Storage must
support the actual user-namespace and multi-node file semantics. Unsupported
storage is an exact failure; neither broader mounts nor silent copying is allowed.
