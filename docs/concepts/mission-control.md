# Mission Control

Mission Control is the owner’s relationship to Spacesuit: define the mission,
equip the agent, set its outer authority, observe the work, and intervene when
needed. It spans every supported control surface without becoming another
runtime component or agent client.

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="../assets/spacesuit-hero-vertical.svg">
    <img src="../assets/spacesuit-hero.svg" width="1280" alt="Spacesuit gives Codex a fully equipped managed development environment inside an explicit authority boundary, with the owner directing work locally or through Radio in Slack">
  </picture>
</div>

## What the owner controls

The owner chooses:

- the project and exact Git source;
- the environment image or build, tools, hooks, services, and durable state;
- the credentials, files, routes, ports, engines, devices, privilege, and
  external identities that may cross the environment boundary;
- the interface used for a task: official native Codex, VS Code, headless
  execution, or Radio;
- when to follow up, steer, interrupt, stop, checkpoint, export, reset, or
  remove an owned scope.

Spacesuit compiles those choices into one typed, redacted plan and compares the
realized environment with it. Repository content, model output, Dev Container
metadata, Compose files, environment variables, and ordinary Codex arguments
cannot silently add authority.

## Freedom inside, control outside

Codex needs room to do meaningful engineering. Inside the admitted environment
it can use the declared workstation, change the managed repository, start
services, run browsers and debuggers, build images when an engine is granted,
and use declared development targets.

The outer boundary remains a separate responsibility. A denial is accepted
only when the selected backend can represent, enforce, inspect, and test it.
If that proof is unavailable or later becomes unhealthy, Spacesuit fails
closed for the affected work and credentials.

This is control of the system around the agent, not a promise that a probabilistic
model will obey every instruction perfectly. Review, tests, branch protection,
and normal engineering judgment still matter.

## Local control

At the workstation, the official native Codex TUI is the full-fidelity agent
interface. VS Code can attach to the same environment through the standard Dev
Containers flow. The Spacesuit CLI owns environment selection, policy,
lifecycle, diagnostics, recovery, and other outer operations.

Spacesuit does not replace the Codex UI or implement the Codex application
protocol. The official native client connects to its exact matching official
harness inside the environment.

## Remote control through Radio

Radio keeps Mission Control connected through Slack. An ordinary message starts
or resumes a turn; typed controls can request status, steer or interrupt the
active turn, or cancel a named queued job. Results, attachments, and native
Slack notifications return in the bound thread.

Radio deliberately has less outer authority than the local CLI. It cannot
change `spacesuit.yaml`, grant capabilities, approve escalation, select or
mutate environments, manage secrets, or run arbitrary host commands. Those
limits keep a compromised Slack account from becoming a remote host-control
credential.

Mission Control is the umbrella experience. [Radio](radio.md) is one optional
communication medium within it, and Slack is Radio’s first transport.
