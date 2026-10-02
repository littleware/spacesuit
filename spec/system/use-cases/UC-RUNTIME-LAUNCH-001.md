---
id: UC-RUNTIME-LAUNCH-001
aliases: []
type: use-case
title: Register now and launch later through the same Controller
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-28'
modules_involved: [host-control, configuration-policy, projections, workspace, backend-docker, radio, codex]
supports: [HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH]
---

# Register now and launch later

## Register without creating an environment

```mermaid
sequenceDiagram
    participant U as Owner
    participant C as Native CLI
    participant R as Runtime Controller
    participant H as Existing Hub
    U->>C: Set up or register project
    C->>C: Read selected inputs and prepare image
    C->>R: Register prepared project and mount bindings
    R->>R: Validate and atomically save current definition
    R-->>C: Project registered
    opt Hub integration enabled
        C->>H: Enroll through existing project API
        H-->>C: Authorized route recorded
    end
    C-->>U: Registration result
    Note over R,H: No environment or agent turn created
    Note over C: CLI exits
```

Native launch refreshes this registration by default. With autoUpdate false it
uses current local inputs for that launch while preserving the saved remote
definition. Explicit register always updates it. If Hub enrollment fails after
Controller registration, report incomplete setup and allow normal registration
again. No distributed transaction or rollback is introduced.

## Launch later with no native client

```mermaid
sequenceDiagram
    participant U as Owner in Slack
    participant H as Hub
    participant R as Runtime Controller
    participant D as Existing Docker lifecycle
    participant E as New environment
    U->>H: Create environment for registered project
    H->>H: Authorize using existing project route
    H->>R: Launch selected project
    R->>R: Select saved inputs and record operation
    R->>D: Run shared lifecycle
    D->>E: Create workspace, apply inputs, start services
    E-->>R: Service and connection facts
    R-->>H: Environment result
    H->>E: Establish existing authenticated session
    H-->>U: Ready or specific failure
    U->>H: Send ordinary task message
    H->>E: Existing agent message path
    Note over H,E: Existing Remote pairing continues the same task
```

Native launch joins the same Controller operation after local preparation.
The runtime host, engine, prepared image and live mount sources must remain
available. The Hub cannot supply arbitrary commands, mounts or policy.
Default-allow needs no native worker; strong mode remains host-dependent.

## Manage, retry and remove

```mermaid
flowchart TD
    C[Native CLI] --> R[Existing Runtime Controller]
    H[Slack through Hub] --> R
    R --> I[Select from Controller inventory]
    I --> O{Requested operation}
    O -->|Launch, start, stop or maintenance| L[Shared lifecycle]
    O -->|Remove| X[Remove selected environment and owned resources]
    L --> S[Return status or specific failure]
    S -->|Fix cause and launch again| R
    X --> P[Keep project registration and unrelated environments]
```

The Controller uses its existing journal and exact ownership inspection after
an interruption. A lost reply does not authorize another environment. Normal
removal handles unwanted partial state; full removal is the default, explicit
flags retain selected components. Existing authorization/confirmation applies,
but teardown does not wait for agent work to finish.

```gherkin
Given an authorized owner registered a project with no environments
And the runtime remains available after native clients exit
When the owner creates an environment from Slack and sends a file task
Then the environment performs that task through the existing agent path
And the CLI can select it from the same Controller inventory
And existing Remote pairing continues the same task
```

An unauthorized project request, foreign-resource deletion, or missing required
input fails visibly without broadening authority or changing policy. Registration
changes alone never restart existing work or block healthy client attachment.
