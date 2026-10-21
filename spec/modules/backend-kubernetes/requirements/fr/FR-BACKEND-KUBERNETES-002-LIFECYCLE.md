---
id: FR-BACKEND-KUBERNETES-002-LIFECYCLE
aliases: []
type: fr
title: Realize the existing Controller lifecycle on Pods and claims
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-19'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Shared lifecycle on Kubernetes

## Requirement statement

The system SHALL use one Controller service and executable, private admin protocol,
registration, prepared launch, Fresh completion, journal, inventory, quotas, setup,
recreation and Codex-update implementation on Docker and Kubernetes. Core owns
neutral types and `RuntimeBackend`; adapters supply physical effects and transport.
The common CLI validates and formats results through the shared administration API.

Registration reads the runtime from the project configuration and checks that the
selected image is available and verified before any effect. On Docker it keeps the
existing project-image build rule; on Kubernetes it builds nothing.
For normal Kubernetes mode, registration SHALL also capture the bounded root
directory layout of that exact platform image in the existing prepared project.
Launch and reconnect reuse these immutable image facts. Registration creates no
environment storage; disks remain allocated per environment at launch.
Subsequent launch, exec, codex, status, stop and remove resolve the saved runtime;
they take no runtime selector. Registration creates no environment.

Each environment has one Pod with one container from its project image. Default
mode provides passwordless sudo inside a Pod user namespace, with no NET_ADMIN
or NET_RAW over the Pod network. Strong mode has no sudo, capabilities or privilege
escalation. Spacesuit's container and network controls provide isolation. The
shared headless command retains forced Codex approval/sandbox bypass (`--yolo`);
Codex's own nested sandbox is not a prerequisite for installation or execution.
Qualify explicitly selected Codex sandbox use separately from this default path.

Installed operating-system packages and changes throughout the environment
filesystem SHALL survive Pod restart, retained stop/start and a move to another
node. One environment disk, initially seeded from the image, is mounted over each
top-level directory; the root directory itself is read-only and `/tmp` and `/run`
do not persist. Environment-lifetime storage remains owned by the environment while its
Pod is absent, for any duration. Removal deletes that storage through claim
ownership with `whenDeleted: Delete` and `whenScaled: Retain`; setup selects
storage that deletes the underlying disk when the claim is deleted. The Controller
deletes an environment StatefulSet only for environment removal. Explicit
`storage: volume` scopes retain their separate claims and existing explicit retention.

An explicit base-image change SHALL replace image-derived filesystem contents
in place only after the environment and its writers have stopped. Reuse the
same StatefulSet and environment disk, preserve workspace and Codex state and
independently retained volume scopes, and keep startup closed until replacement
completes. Interruption preserves those data scopes for recovery of the same
operation. The old operating-system contents need not be retained for rollback.

Normal-mode first seeding and offline image replacement SHALL declare the final
persistent mounts before creating the Pod. The trusted image init container seeds or resumes the disk and
the main container starts in that same Pod. Successful completion removes init
from the future Pod template without replacing the current Pod. A repeated init
for an already completed operation checks protected completion metadata and leaves
persisted data untouched. Strong-mode seeding and replacement remain unchanged.
Existing explicit transfers between storage scopes keep their current lifecycle;
this amendment adds no data migration or delayed claim retirement.

Normal-mode launch SHALL batch workspace acquisition commands within the existing
durable Acquiring/Publishing journal boundaries. Publication remains recoverable
after an interrupted command or lost reply; batching cannot overwrite foreign
workspace contents or change remote-ref selection. Initial projection, context,
managed-requirement and authentication publication SHALL share a bounded admitted
exec when no managed Codex process is running. Preserve per-target ownership,
symlink, integrity, permissions and atomic-publication checks. An unchanged host
authentication source preserves valid credentials renewed inside the environment.
Any failed or uncertain batch prevents service start and remains visibly partial.
Strong mode and later credential replacement of a running process stay unchanged.

Normal registration SHALL prepare the default environment's native SSH identity
and local configuration scaffolding. Actual endpoint/server-key binding remains
at launch. Reuse the existing captured inputs and image facts; do not retain a
second credential/payload cache or allocate environment disks during registration.

Native launch diagnostics SHALL distinguish local preparation, Controller selection,
request exchange, reply acceptance and local client publication with bounded,
metadata-only monotonic timings. Timing or diagnostic failure cannot change the
operation result. Optimize measured handoff work within its existing authority
boundaries: independent reads may overlap, but every required identity observation
and pre-input/post-reply fence remains current. No observation may cross a mutation
or supply authority to a later request. Preserve original-operation reconciliation,
confirmed completion, existing admission and all storage/persistence semantics.

Launch reuses healthy work. Fresh remains create-only. Stop holds replicas at zero.
Removal uses exact owned identities, including partial creations, and preserves
registration and unselected external inputs. Lost replies reconcile the same
operation; timeout, Forbidden and failed inspection never establish absence.

## Acceptance criteria

```gherkin
Given a registered project and an admitted environment operation
When its API reply is lost and the Controller restarts
Then replay settles the same operation and owned resources
And a conflicting Fresh request has no effect

Given an installed package and durable files under /usr /etc home and /workspace
When the Pod restarts or moves to another node
Then the package runs and all files remain in the same environment
And at most one writer owns its storage

Given an existing environment and an explicitly selected replacement base image
When the environment is offline and image replacement runs or is interrupted
Then the same environment disk and StatefulSet remain owned
And workspace and Codex state remain recoverable without loss
And only a completed replacement can start with the new image filesystem

Given the same lifecycle case and injected failure at the shared boundary
When the shared service runs with each backend
Then selection conflicts retention and uncertainty have the same meaning
And there is one implementation of each shared sequence
```

## Data, errors and verification

K04-K07, K11-K13, K18-K21, K27, K30 and K31 verify real work, package persistence,
exact identity, safe recovery and shared ownership. The hosting design and provider
interface define effects. A storage limitation cannot weaken the persistence
requirement.
