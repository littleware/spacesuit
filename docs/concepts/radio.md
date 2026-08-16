# Radio

Radio is Spacesuit’s optional, transport-separated communication subsystem. It
lets one owner continue a Codex thread from familiar Slack clients without a
Spacesuit mobile app, public callback endpoint, inbound port, VPN, or
Spacesuit-hosted cloud service.

## The v1 connection

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="../assets/spacesuit-radio-vertical.svg">
    <img src="../assets/spacesuit-radio.svg" width="1200" alt="Spacesuit Radio topology: the trusted host opens outbound WSS and HTTPS connections to Slack cloud, which carries messages to ordinary Slack clients; a narrow official Codex SDK driver connects the host Radio controller to the bound project environment">
  </picture>
</div>

The owner creates a workspace-local Slack app from the supplied manifest. The
host controller stores its tokens in the operating-system credential store,
maintains the outbound Socket Mode and Web API connections, authenticates the
exact Slack identity and bound thread, orders work, and persists bounded
delivery state.

The environment-side driver uses an accepted official Codex SDK to start or
resume turns, stream progress, steer, and interrupt. It receives no Slack
credential or provider URL. The Codex harness and every model-launched tool
remain inside the selected environment.

## One binding, one line of authority

V1 binds one allowlisted owner, one workspace-local Slack app, one private
non-Slack-Connect channel, one bot-created root thread, one project, and one
selected environment. The opaque Codex session reference is recorded after
the first successful turn. One fenced local lease prevents overlapping writers
to that session.

The provider thread is a communication view, not the source of truth for Codex
history or local execution. Edits and deletions never rewrite accepted work;
reactions and messages from other users or bots never become commands.

## Conversation and control

An ordinary owner message in the bound thread starts or resumes a Codex turn.
If a turn is already running, the message queues as the next turn rather than
being injected into the active process. A final response can ask a question;
the owner answers with another ordinary message.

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

## Availability and privacy

Slack provides the clients, message storage, threads, files, and notifications.
The Spacesuit host must still be awake, online, and running Radio for work to
execute or be interrupted. Radio durably reconciles unambiguous messages after
a reconnect and reports retention gaps; it never guesses.

Slack receives the plaintext content and metadata sent through Radio and is
subject to workspace administration, retention, disclosure, availability,
rate limits, and notification settings. V1 Slack Radio is not end-to-end
encrypted. The detailed [Radio and Slack guide](../guides/radio-and-slack.md)
explains setup and operations; [security limitations](../security/limitations.md)
defines the trust boundary.
