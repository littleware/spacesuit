# Radio

Radio is Spacesuit’s optional, transport-separated communication subsystem. It
lets one owner continue a Codex thread from familiar Slack clients without a
Spacesuit mobile app, public callback endpoint, inbound port, VPN, or
Spacesuit-hosted cloud service.

## The v1 connection

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="../assets/spacesuit-radio-vertical.svg">
    <img src="../assets/spacesuit-radio.svg" width="1200" alt="Spacesuit Radio topology: the trusted host opens outbound WSS and HTTPS connections to Slack cloud, then its native Rust controller reaches the one official Codex app-server inside the project environment through standard input and output with no listener">
  </picture>
</div>

The owner creates a workspace-local Slack app from the supplied manifest and
configures its two tokens in `.devcontainer/spacesuit.yaml` as literals or recommended
`env://`/`op://` references. Local `radio enable` resolves them without a token
prompt, redacts them before plan construction, and stores them in the
operating-system credential store. The host controller maintains the outbound
Socket Mode and Web API connections, authenticates the
exact Slack identity and bound thread, orders work, and persists bounded
delivery state.

The native Rust controller drives the accepted official Codex app-server
directly to start or resume turns, stream progress, steer, and interrupt. It
represents required native inner approvals only inside the frozen outer plan.
It represents experimental `requestUserInput` questions only when the exact
pinned release advertises them and their G1R fixtures pass. With official Codex
Remote disabled, the app-server uses standard input and output through backend
exec/attach and exposes no listener. If Remote is enabled, an authenticated
controller-owned backend raw tunnel exposes its WebSocket only on host loopback
without a container port publication or general forwarding path. The app-server
and every model-launched tool remain inside the selected environment.

## One binding, one line of authority

V1 binds one allowlisted owner, one workspace-local Slack app, one private
non-Slack-Connect channel, one bot-created root thread, one project, and one
selected environment. The canonical app-server thread reference is recorded
after the first successful turn. One fenced local lease and controller
generation prevent overlapping writers across Slack and official Codex Remote.

The app-server thread is the source of truth for the Codex conversation. The
durable host Radio state and controller journal are the source of truth for
accepted commands, ordering, authorization, delivery, and handoff. The
encrypted spool holds bounded in-flight content under hard retention limits;
it is not a transcript. The Slack thread is a provider projection and input
surface, not canonical storage. Edits and deletions never rewrite accepted
work; reactions and messages from other users or bots never become commands.

## Conversation and control

An ordinary owner message in the bound thread starts or resumes a Codex turn.
If a turn is already running, the message queues as the next turn unless the
owner explicitly selects the steer action. Fixed controller-authored Steer and
Interrupt controls target the exact active turn; Steer opens a bounded text
modal and Interrupt accepts no caller text. The host controller renders native
inner approvals as signed Block Kit actions and G1R-accepted experimental
`requestUserInput` questions as signed modals. Each single-use correlation is
bound to the owner, thread, turn, request, controller generation, expiry, and
frozen outer plan. Ordinary text remains a prompt or follow-up and never
approves anything. Model-authored markup never creates a control.

A question in ordinary final prose is not a server request. The owner's next
ordinary message answers it as a later resumed turn.

Exact leading app mentions select the closed control grammar:

```text
@spacesuit status
@spacesuit steer <instruction>
@spacesuit interrupt
@spacesuit cancel <job-id>
```

Malformed controls are rejected visibly. Attachments on a control message are
also rejected rather than ignored or reinterpreted. Model-authored text cannot
create Slack controls, buttons, mentions, or rich-action payloads.

The owner may hand control to official Codex Remote and later return to Slack.
Both surfaces resume the same app-server thread. Status shows the current
active controller. Handoff requires no active turn or pending app-server
request, persists the journal boundary, then advances the fenced controller
generation. Unless G1R proves an official read-only TUI mode, the Remote TUI
disconnects before Radio becomes controller. Handoff never copies a transcript
or creates a second thread.

## Availability and privacy

Slack provides the clients, a provider-retained transcript projection, threads,
files, and notifications.
The Spacesuit host must still be awake, online, and running Radio for work to
execute or be interrupted. Radio durably reconciles unambiguous messages after
a reconnect and reports retention gaps; it never guesses.

Slack receives the plaintext content and metadata sent through Radio and is
subject to workspace administration, retention, disclosure, availability,
rate limits, and notification settings. V1 Slack Radio is not end-to-end
encrypted. The detailed [Radio and Slack guide](../guides/radio-and-slack.md)
explains setup and operations; [security limitations](../security/limitations.md)
defines the trust boundary.
