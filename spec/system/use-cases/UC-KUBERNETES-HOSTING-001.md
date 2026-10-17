---
id: UC-KUBERNETES-HOSTING-001
aliases: []
type: use-case
title: Continue useful cluster-hosted work across clients and compute replacement
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-09'
modules_involved: [host-control, configuration-policy, backend-kubernetes, environment, workspace, projections, codex, radio, network-control]
supports: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
---

# Journey

The owner runs one automatic setup command for the cluster, registers
two projects, does useful work on A, disconnects the original client, continues
from Slack and another official client, replaces compute safely, resumes the
same upstream thread and removes A without affecting B.

## Sequence

```mermaid
sequenceDiagram
  actor O as Owner on client A
  participant C as Existing Controller
  participant K as Kubernetes provider/API
  participant E as Existing environment/app-server
  participant H as Existing Hub
  actor B as Slack/phone/client B
  O->>K: One automatic setup command
  K-->>O: Saved installation and machine-local connection
  O->>C: Register project; resolve configured runtime and check image
  C-->>O: Saved definition, zero environments
  O->>C: Existing launch intent
  C->>K: Journaled exact realization
  K-->>C: Owned Pod/claim facts
  C->>K: Install rules, read back, compare
  C->>E: Open current boot and start existing services
  C->>H: Existing route/session enrollment
  O->>E: Real task edits file and runs tests
  O--xE: Disconnect client A
  B->>H: Continue exact task in Slack
  H->>E: Existing restricted session and driver
  E-->>H: Native result and verifiable file/test outcome
  B->>E: Official client/Remote resumes same thread
  O->>C: Explicit retained replacement
  C->>K: Terminate old compute, reuse claims
  C->>E: Fresh admission and existing service recovery
  B->>E: Resume exact retained thread and verify file
  O->>C: Confirm remove A
  C->>K: UID-bound cleanup of A
  K-->>C: A absent, B and external resources unchanged
```

## Preconditions and action

Use the finite WP-026 local k3d matrix, synthetic repository and canaries.
Every action and check follows the execution mode and evidence requirements in
the package's qualification rules. No separate VM environment is required.
Missing required automation or owner-manual evidence is a visible blocker.
Keep client B free of project A checkout and local Docker. Obtain real upstream
auth/MFA and the owner's Slack app through their existing private setup paths.
No provider credential or device code belongs in the report.

The useful task writes a small function and a deterministic unit test, executes
it and saves the result in the managed workspace. A second turn changes the
function and corresponding test. Compare actual repository contents and a
fresh test command, not the model's success statement alone. Record the exact
upstream thread identity privately for comparison; report only same/different
and sanitized synthetic fixture identifiers.

## Acceptance scenarios

```gherkin
Scenario: Workstation-independent same-task continuation
  Given client A launched project A and its real task changed and tested a file
  And project B is independently performing work
  When client A disconnects and Slack and client B continue the exact task
  Then both observe the same repository change and upstream thread
  And a new useful edit and deterministic test succeeds
  And project B is unchanged by A lifecycle operations

Scenario: Recovery preserves state and uncertainty
  Given a known environment has durable Git and Codex state
  When compute is safely replaced while a turn response is uncertain
  Then the same claims and thread are recovered under a fresh compute generation
  And no unacknowledged user turn is automatically resubmitted
  And the owner can choose the next ordinary action

Scenario: Rejected control cannot cross boundaries
  Given Slack and a primary container have their limited current authority
  When either supplies a new image mount namespace or raw runtime command
  Then the request is rejected before any unauthorized effect
  And normal authorized work remains available

Scenario: Strong work continues without the original native client
  Given the external namespace program observation and policy service are current
  And installed rules match the compiled plan for the exact current boot
  When client A disconnects and Slack requests Fresh from its saved definition
  Then the existing Controller admits a fresh strong environment in the cluster
  And its real task changes a file and passes the independent deterministic test
  And exactly one app-server is proven in the matching container incarnation

Scenario: Control loss preserves admitted protection
  Given a task is running under its verified namespace program
  When Controller API or engine observation becomes unavailable
  Then no new admission or credential release occurs
  And admitted work continues under the installed kernel policy
  And policy service loss blocks hostname routes while explicit IP grants remain
  And observed program drift cuts existing connections with drop-all then requests normal stop
  And any replacement waits for positive stop proof and fresh admission
```

## Alternate and misuse paths

Missing image/input fails without hidden build/copy fallback. Wrong runtime or
namespace UID fails before mutation. Lost launch response uses the same
operation identity. A node partition blocks a successor until the cluster establishes death and safe
release; recovery then proceeds automatically. A revoked
provider credential affects only its owning path. A foreign same-label resource
is never adopted or removed. These paths map to K02, K06 and K11-K30.
K33-K35 cover strong admission, the full attack corpus, both modes under
component loss/drift, physical identity reuse, resource bounds and exact cleanup.

## Metrics and evidence

Use NFR-PLATFORM-OPS-005 timing/resource budgets and NFR-PLATFORM-REL-004 retention
assertions. TC-ACC-BACKEND-KUBERNETES-001 verifies real-client behavior;
the other four backend TESTCASEs cover the boundaries and operations.
A successful command exit, open port or handshake is insufficient.
