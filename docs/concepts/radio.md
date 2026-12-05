# Radio

Radio is Spacesuit’s optional, transport-separated communication subsystem. It
lets one owner continue a Codex thread from familiar Slack clients without a
Spacesuit mobile app, public callback endpoint, inbound port, VPN, or
Spacesuit-hosted cloud service.

## The v1 connection

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="../assets/spacesuit-radio-vertical.svg">
    <img src="../assets/spacesuit-radio.svg" width="1200" alt="Spacesuit Radio topology: when Radio is enabled, the optional installation-scoped Hub opens outbound WSS and HTTPS connections to Slack and reaches registered project environments through private authenticated sessions; Discord, Matrix, Telegram, and Teams are planned as separate providers with their own connections, and of these only Matrix offers end-to-end encrypted rooms">
  </picture>
</div>

The owner creates a workspace-local Slack app from the supplied manifest and
configures its two tokens in `.devcontainer/spacesuit.yaml` as literals or
recommended `env://`/`op://` references. Local `radio enable` resolves them
without a token prompt and installs them in Hub-only secret storage. The owner
registers the immutable Slack installation and one or more project channels by
ID. The Hub maintains the outbound Socket Mode and Web API connections,
authenticates each registered route, orders work, and persists bounded delivery
state.

The Hub controller drives the accepted official Codex app-server through the
generation-fenced private environment session registered by `spacesuit launch`
to start or resume turns, stream progress, steer, and interrupt. It
represents required native inner approvals only inside the frozen outer plan.
It represents experimental `requestUserInput` questions only when the exact
pinned release advertises them and their G1R fixtures pass. With official Codex
Remote disabled, the app-server uses standard input and output through backend
exec/attach and exposes no listener. If Remote is enabled, an authenticated
controller-owned backend raw tunnel exposes its WebSocket only on host loopback
without a container port publication or general forwarding path. The app-server
and every model-launched tool remain inside the selected environment.

## Registered routes, one line of authority

One registered Slack installation may serve multiple projects. Each project
route names one private non-Slack-Connect channel, its authorized Slack user
IDs, and an optional default running environment. Each authorized top-level
message is durably attached to one Codex thread; replies resolve that attachment
automatically. A fenced Radio generation rejects replayed or stale Radio
mutations. Official clients remain upstream-owned and are not enumerated,
evicted, or locked out by Radio.

The app-server thread is the source of truth for the Codex conversation. The
durable Hub Radio state and controller journal are the source of truth for
accepted commands, ordering, authorization, delivery, and cross-client
attachment state. The
encrypted spool holds bounded in-flight content under hard retention limits;
it is not a transcript. The Slack thread is a provider projection and input
surface, not canonical storage. Edits and deletions never rewrite accepted
work; reactions and messages from other users or bots never become commands.

## Conversation and control

An authorized top-level message in a registered project channel starts a new
Codex thread; an ordinary reply resumes that exact thread.
If a turn is running, ordinary text steers it immediately. To schedule a later
turn, use `@spacesuit queue <text>`. Codex shares that pending item with Desktop. Fixed controller-authored Steer and
Interrupt controls target the exact active turn; Steer opens a bounded text
modal and Interrupt accepts no caller text. The Hub controller renders native
inner approvals as signed Block Kit actions and G1R-accepted experimental
`requestUserInput` questions as signed modals. Each single-use correlation is
bound to the owner, thread, turn, request, Radio mutation generation, expiry, and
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

Official Codex clients and Slack may attach to the same exact thread at any
time. Spacesuit does not require a prior disconnect and never rejects an
attachment only because another client is connected, a turn is active, or an
app-server request is pending. The Radio journal fences Radio mutations only.
The upstream app-server or client transport may keep both connections or
cleanly displace an earlier client; a displaced client can reconnect to the
same authoritative thread. Simultaneous client presence is not guaranteed, and
continuation never copies a transcript or creates a second thread.

## Environment management

Environment management is separate from conversation turns and inner approvals.
When remote lifecycle is enabled locally, signed Hub controls let the authorized
owner select registered projects and environments and request supported Runtime
Controller operations. **Fresh** creates an environment from a saved prepared
project definition; **Reuse** selects an existing ready environment. **Stop**
retains saved files and history. **Delete** requires a separate confirmation
identifying the environment and the permanent removal of its workspace, Codex
history, and contained tasks.

The Controller independently validates current capability, registration,
ownership, mutation fences, and quota. Remote requests cannot supply arbitrary
configuration, mounts, images, network grants, privileges, secret inputs, or host
commands. Unsupported operations remain unavailable; ordinary prose and inner
approvals cannot grant lifecycle authority. See the
[environment controls](../guides/radio-and-slack.md) in the Slack guide.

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
