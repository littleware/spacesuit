# Radio and Slack

Slack is the first Radio transport. You use the ordinary Slack client on your
phone, tablet, Mac, Windows PC, or the web. A small workspace-local Slack app
is the integration identity that lets the trusted Spacesuit controller receive
and post messages; it is not a replacement Slack client.

Radio uses Slack’s cloud service exactly for the problem it solves well:
addressability, thread presentation, attachments, and native notifications
across devices. Spacesuit does not host an endpoint between Slack and your
machine, and Slack is not the canonical conversation store.

## Connection model

The Radio controller initiates both connections from the supported Spacesuit
host:

- outbound DNS plus TCP 443 to open and maintain Slack Socket Mode WSS;
- outbound DNS plus TCP 443 to Slack Web API HTTPS for history, messages, and
  files.

There is no public request URL, inbound firewall rule, public DNS record, port
forward, VPN, or Spacesuit relay. Socket Mode is still a connection to Slack’s
cloud; “socket” describes how Slack delivers app events over the host-initiated
WebSocket. Controller-authored Block Kit action and modal payloads return over
that same Socket Mode connection, so they add no callback endpoint.

Slack documents this topology in [Using Socket Mode](https://docs.slack.dev/apis/events-api/using-socket-mode/).
Socket Mode apps cannot be listed in the public Slack Marketplace, so each v1
owner creates and installs a workspace-local app from the reusable manifest.

The Slack connection is independent of Codex Remote. The native Rust Radio
controller starts or attaches to the official Codex app-server inside the
selected environment through backend exec/attach. When Remote is off, the
app-server uses standard input and output and opens no listener. When Remote is
enabled, a controller-owned authenticated backend raw tunnel exposes its
WebSocket only on host loopback, without a container port publication or
general forwarding path. That local product transport is not the Slack Socket
Mode connection.

## Prerequisites

You need:

- a Slack workspace in which you can create and install an app;
- one private channel that is not shared through Slack Connect;
- a supported Spacesuit host that can remain awake and reach Slack;
- a selected Spacesuit project and environment with `capabilities.radio.enabled`
  set to `true`; and
- Slack app-level and bot token settings in `spacesuit.yaml`, preferably as
  environment or 1Password references, plus host-local OS credential handles.

Official Codex Remote is not a prerequisite.

The Slack workspace can be personal. Workspace plan, retention, administration,
and notification settings remain Slack choices.

## Create the Slack app

1. Open [Slack’s app management page](https://api.slack.com/apps), choose
   **Create New App**, and create it **From an app manifest**.
2. Paste [`docs/examples/slack-app-manifest.yaml`](../examples/slack-app-manifest.yaml)
   and select the intended workspace.
3. Review the exact bot scopes before creating the app:
   `groups:history`, `app_mentions:read`, `chat:write`, `files:read`, and
   `files:write`. Radio rejects a missing or additional scope rather than
   silently changing its authority.
4. Under **Basic Information → App-Level Tokens**, create an app-level token
   with exactly `connections:write`.
5. Install the app to the workspace and copy the bot token once.
6. Invite the Spacesuit app to the private project channel.

The manifest is ordinary YAML and is designed to be reviewed before use. Slack
explains reusable manifests in its [app manifest documentation](https://docs.slack.dev/app-manifests/).

## Store credentials and enable Radio

Configure both tokens under the enabled Radio capability. Literal tokens are
supported, but remain plaintext in `spacesuit.yaml`; do not commit that form.
Prefer an `env://NAME` reference or a 1Password `op://vault/item/field` secret
reference. References must occupy the complete value—Spacesuit does not run a
general string-template language.

```yaml
capabilities:
  enabled: true
  radio:
    enabled: true
    slack:
      appToken: env://SPACESUIT_SLACK_APP_TOKEN
      botToken: op://Private/Spacesuit%20Slack/bot-token
```

`env://` reads exactly the named host environment variable. `op://` invokes
`op read` directly as an argument array, without a shell; the 1Password CLI
must already be installed and authenticated. A correctly typed `xapp-` or
`xoxb-` literal is also accepted. Token values and references are removed
before canonical configuration output, configuration identity, or resolved
plan construction.

Enable the disclosed provider boundary and start the opt-in Radio service.
These are global host operations; they do not require a selected project or
environment:

```console
spacesuit radio enable \
  --app-credential-handle-id slack-radio-app \
  --bot-credential-handle-id slack-radio-bot \
  --disclosure-version slack-radio-plaintext-v1 \
  --start-at-login
spacesuit radio start
```

`enable` reads and resolves the two configured values without prompting,
stores the resolved tokens under the two declared native credential handles,
and records acceptance of the Slack plaintext boundary. Running `enable`
again synchronizes rotated configured values. `start` launches the user service; `radio status`
reports `connecting`, `online`, `rate-limited`, `reconciling`, `degraded-gap`,
`unauthorized`, or `offline` as the service proves and maintains the exact
connection and token contract. The optional `--start-at-login` flag installs only a
current-user Windows Run entry or macOS LaunchAgent and requires no elevation.
Omit it for manual startup. Login autostart is an explicit owner choice;
ordinary Spacesuit use remains daemonless when Radio is disabled.

## Pair the owner and bind a thread

Pairing proves the immutable Slack workspace, app, user, and private channel
locally before a message can control work.

```console
spacesuit radio pair-begin
```

The command returns a twelve-character, one-use challenge and an intent ID.
The challenge expires after five minutes. Post it as an original message in
the intended private channel, then confirm the one observed candidate locally:

```console
spacesuit radio pair-confirm --pairing-intent-id <intent-id>
```

Review the immutable workspace, app, owner-user, and channel identifiers, not
display names or email addresses. The result returns a pairing ID. Select the
intended project and environment, then bind that pairing to a stable binding
ID:

```console
spacesuit radio bind \
  --pairing-id <pairing-id> \
  --binding-id project-main
```

Spacesuit creates the bot-authored root message. Only original messages from
the paired owner in that exact thread are eligible. The first successful Codex
turn establishes the canonical app-server thread reference; later messages
resume it rather than reconstructing context from Slack history.

The durable local mapping from Slack thread to app-server thread, Radio state,
and controller journal are authoritative for authorization, ordering,
accepted commands, delivery, and recovery. The encrypted spool retains only
bounded in-flight content. Slack is the visible provider projection. Slack
edits, deletions, reactions, search results, and retention cannot rewrite
accepted local work.

## Talk to Codex

Send an ordinary message in the bound thread:

```text
Find the cause of the failing checkout integration test and propose a fix.
```

Radio acknowledges accepted work internally, then streams or coalesces bounded
progress and posts the final response in the same thread. Successful internal
acceptance, acquisition, and queue stages—and opaque job IDs—do not clutter the
ordinary transcript. Exact job IDs remain available through explicit status or
diagnostics when named cancellation needs one. If that final prose
asks a question, an ordinary reply is the next resumed turn. Native inner
approval requests are required by G1R. Experimental `requestUserInput`
questions are available only when the exact pinned method is advertised and
its G1R fixtures pass. The host controller renders inner approvals as signed
Block Kit actions and accepted `requestUserInput` questions as signed modals.
Each single-use correlation is bound to the owner, thread, turn, request,
controller generation, expiry, and frozen outer plan. Ordinary text remains a
prompt or follow-up and never approves anything. Model-authored Slack markup
is inert.

While a turn is active, ordinary new messages queue in accepted local order.
They are never injected into a running terminal process. Fixed
controller-authored Steer and Interrupt controls target only the exact active
turn and controller generation. Steer opens a bounded text modal; Interrupt
accepts no caller-supplied payload. Each control is single-use; a stale,
expired, or replayed click is rejected visibly and cannot target a later turn.

## Control grammar

Controls must begin with an exact mention of the bound app followed by one
lowercase command:

```text
@spacesuit status
@spacesuit steer Focus on the database transaction boundary.
@spacesuit interrupt
@spacesuit cancel radio-job-01J...
```

- `status` is read-only and works even when the app-server is unhealthy.
- `steer` targets the exact active Codex turn and fails visibly when there is
  no active turn.
- `interrupt` targets the exact active turn. Completion or failure can win a
  race that was already terminal.
- `cancel` removes the named pending or queued Radio job. For that exact active
  job it requests the accepted Codex interrupt operation.

A malformed leading app mention is rejected, not turned into a prompt. A
control message with files is also rejected. Mentions later in prose, quotes,
or code remain ordinary prompt content.

Slack active-turn controls, inner-approval actions, and supported question modals are
controller-authored controls. Every payload is signed and reauthenticated
against the immutable owner, workspace, app, channel, thread, action identity,
expiry, frozen outer plan, and active controller generation. The experimental
`requestUserInput` surface is enabled only when the exact pinned app-server
advertises it and the G1R corpus passes; otherwise Radio reports a visible
unsupported failure. Text controls remain available for status, steer,
interrupt, and cancellation, but text is never an approval.

Immediately before forwarding an inner approval, the controller revalidates
that the decision adds no configuration, capability, lifecycle, host,
destructive, or other outer authority. A request that could cross that boundary
is denied visibly.

## Continue in official Codex Remote

Radio and official Codex Remote can use the same canonical app-server thread.
Opening Remote does not copy Slack messages into a new session. Returning to
Slack does not replay a terminal transcript. Both resume the recorded upstream
thread directly.

One fenced controller lease serializes turns, accepted questions and inner
approvals, steer, interrupt, and cancellation. Status reports whether Slack or
Remote currently owns active control. A handoff requires no active turn or
pending app-server request, advances the controller generation, and only then
admits a mutation from the new surface. Read-only presentation may continue on
both surfaces only when the accepted G1R corpus proves an official read-only
TUI mode. Otherwise, the Remote TUI disconnects before Radio becomes
controller.

## Attachments and results

Inbound Slack files are downloaded by the trusted host controller. It checks
provider hosts and redirects, size and count bounds, content type, safe names,
regular-file ownership, archives, and staging paths before exposing verified
bytes read-only to the selected job. Slack tokens, private URLs, raw provider
IDs, and original destination paths never enter the environment.

The agent cannot ask Radio to upload an arbitrary path. Only controller-selected
result files admitted through the fixed per-job result-drop contract can be
posted back to the bound thread.

### Fixed v1 bounds

- 65,536 Unicode characters per normalized text value;
- 10 files and 100 MiB per file, with 250 MiB aggregate per inbound or result
  set;
- 100 queued jobs and 512 MiB of spool content per binding;
- 24 hours for job admission, ingress, and staging; and
- seven days for a pending outbound result.

Radio enforces these ceilings after downtime before reconnect or dispatch.
Progress posts are coalesced to at least five seconds apart; final
results, and failures are not delayed by that interval. The complete retained
scope and key lifecycle are listed in [state and files](../reference/state-and-files.md).

## Notifications, disconnects, and offline work

Slack’s native clients decide when and how to notify you. Spacesuit posts
progress, result, or failure; it does not claim that an operating
system displayed a push notification.

If the host or provider disconnects, Radio persists accepted bounded work,
reconnects, and reconciles unaccepted original provider messages after its
per-conversation watermark. It deduplicates retries and reports any retention
or permission gap it cannot fill. Slack history is never used to reconstruct
the app-server thread or prove that a local mutation was accepted. Expired work
is reported rather than executed unexpectedly.

A sleeping or offline host cannot compute. Messages may wait in Slack, but live
execution, steering, and interruption require the host controller and selected
environment to be reachable.

## Stop, disable, and panic

```console
spacesuit radio status
spacesuit radio stop
spacesuit radio unbind --binding-id project-main
spacesuit radio disable
spacesuit radio panic
spacesuit radio uninstall preview
spacesuit radio uninstall apply --authorization radio-uninstall:<preview-digest>
```

`stop` closes the active connector without deleting the binding. `unbind`
removes the selected project-thread association. `disable` closes Radio and
prevents dispatch while leaving ordinary local Spacesuit operation intact.
`panic` is the high-priority local containment path: it closes connectors,
rejects pending dispatch, requests cancellation of Radio-owned work, and locks
Radio until local recovery.

`uninstall preview` performs no mutation and returns an authorization bound to
the exact credential handles, autostart entry, and owned-file inventory.
`uninstall apply` accepts only that unchanged authorization, requires the
service to be stopped, removes login autostart, revokes provider credentials,
deletes the OS-stored Radio content key, and then removes the individually
revalidated owned files. It refuses unknown or changed files and makes no
storage-media secure-erase claim.

Revoke or rotate both Slack tokens when credential exposure is suspected.

## Security boundary

Radio does not provide end-to-end encryption. Slack can process and retain the
messages, files, responses, and metadata sent through it. A compromised paired
Slack account can submit the closed Radio action set and cause bounded work or
denial of service; it cannot change the resolved plan, add a route or mount,
approve escalation, select an environment, or obtain the host-only Slack
tokens through the agent environment.

Slack retention can delete the provider projection, and authorized Slack users
or administrators may edit or delete provider content. Those operations do not
delete or rewrite the canonical app-server thread or local Radio journal. A
provider transcript is useful to the owner, but it is not a backup, audit log,
or recovery authority for Spacesuit.

Read [Radio](../concepts/radio.md), [Mission Control](../concepts/mission-control.md),
[authority guarantees](../security/authority-guarantees.md), and
[troubleshooting](../operations/troubleshooting.md).
