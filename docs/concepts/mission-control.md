# Mission Control

Mission Control is the owner’s relationship to Spacesuit: define the mission,
equip the agent, set its outer authority, observe the work, and intervene when
needed. It spans every supported control surface without becoming another
runtime component or agent client.

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="../assets/spacesuit-hero-vertical.svg">
    <img src="../assets/spacesuit-hero.svg" width="1280" alt="Spacesuit gives the owner the direct clients of one agent harness, or optional Slack Radio for any harness. Today the Codex CLI, Codex Desktop, and a phone paired through Codex Remote control the official Codex app-server inside one primary environment with explicit authority gates. A Claude Agent SDK harness for Claude Code and Claude Desktop and a Pi harness for Pi clients are planned">
  </picture>
</div>

## What the owner controls

The owner chooses:

- the project and exact Git source;
- the Compose image or explicit project build, project toolchain and
  instructions, and durable state;
- the credentials, files, routes, ports, engines, devices, privilege, and
  external identities that may cross the environment boundary;
- the interface used for a task: official native Codex, VS Code, headless
  execution, or Radio;
- when to follow up, steer, interrupt, stop, export, reset, or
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
If that proof is unavailable, Spacesuit admits no new work and delivers no new
credentials. Work already admitted keeps running under its installed rules and
stays reachable; it is stopped only when those rules are observed to have
changed.

This is control of the system around the agent, not a promise that a probabilistic
model will obey every instruction perfectly. Review, tests, branch protection,
and normal engineering judgment still matter.

## Local control

At the workstation, the official native Codex TUI is the full-fidelity agent
interface. VS Code can attach to the same environment through the standard Dev
Containers flow. The Spacesuit CLI owns environment selection, policy,
lifecycle, diagnostics, recovery, and other outer operations.

Spacesuit does not replace the Codex UI or implement a private Codex protocol.
When selected, official Codex Remote connects to a behavior-compatible official
app-server inside the environment through a controller-owned authenticated raw
tunnel whose WebSocket endpoint exists only on host loopback. It creates no
container port publication or general forwarding path. Remote is optional, and
Radio does not depend on it.

## Remote control through Radio

Radio keeps Mission Control connected through Slack. An ordinary message starts
or resumes a turn; native actions can resolve required inner approvals, answer
G1R-accepted experimental app-server questions, request status, steer or
interrupt the active turn, or cancel a named queued job. Every approval remains
inside the frozen outer plan, and ordinary text never approves anything.
Results, attachments, and native Slack notifications return in the bound
thread.

Slack and official Codex clients can attach to and continue the same canonical
app-server thread at any time. Spacesuit does not require a prior disconnect or
reject an attachment because another client is present. The fence serializes
Radio mutations only; Spacesuit does not enumerate, exclude, or lock official
clients. Upstream may keep both connections or cleanly displace an earlier
client, which can later reconnect to the exact thread. Slack remains a provider
projection rather than conversation storage.

Radio deliberately has less outer authority than the local CLI. It cannot
change `.devcontainer/spacesuit.yaml`, grant capabilities, approve escalation,
manage secrets, or run arbitrary host commands. Registered environment
selection and explicitly enabled Controller lifecycle controls remain bounded
by the accepted configuration and exact ownership. Those
limits keep a compromised Slack account from becoming a remote host-control
credential.

Mission Control is the umbrella experience. [Radio](radio.md) is one optional
communication medium within it, and Slack is Radio’s first transport.

## Shared behavior across clients

Radio's shared core owns task state, attention, ordering, pagination, routing,
authorization, pending questions and approvals, response retrieval, notification
policy and lifecycle rules. A client adapter handles its connection and
identity, translates native interactions, renders the shared view and delivers
content. Provider credentials, raw payloads and markup stay inside that adapter.

Future Discord, Matrix and other clients should expose the same qualified
workflows through their closest native surfaces. A provider without an App Home
can present the same task view through its supported messages or controls;
it does not implement another task registry or a different lifecycle policy.
Capability differences are explicit. Slack remains the current implementation;
this boundary does not add other client implementations.
