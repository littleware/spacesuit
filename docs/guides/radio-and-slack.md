# Radio and Slack

Slack is the first Radio transport. You use the ordinary Slack client on your
phone, tablet, Mac, Windows PC, or the web. A small workspace-local Slack app
is the integration identity that lets the trusted Spacesuit controller receive
and post messages; it is not a replacement Slack client.

Radio uses Slack’s cloud service exactly for the problem it solves well:
addressability, stored threads, attachments, and native notifications across
devices. Spacesuit does not host an endpoint between Slack and your machine.

## Connection model

The Radio controller initiates both connections from the supported Spacesuit
host:

- outbound DNS plus TCP 443 to open and maintain Slack Socket Mode WSS;
- outbound DNS plus TCP 443 to Slack Web API HTTPS for history, messages, and
  files.

There is no public request URL, inbound firewall rule, public DNS record, port
forward, VPN, or Spacesuit relay. Socket Mode is still a connection to Slack’s
cloud; “socket” describes how Slack delivers app events over the host-initiated
WebSocket.

Slack documents this topology in [Using Socket Mode](https://docs.slack.dev/apis/events-api/using-socket-mode/).
Socket Mode apps cannot be listed in the public Slack Marketplace, so each v1
owner creates and installs a workspace-local app from the reusable manifest.

## Prerequisites

You need:

- a Slack workspace in which you can create and install an app;
- one private channel that is not shared through Slack Connect;
- a supported Spacesuit host that can remain awake and reach Slack;
- a selected Spacesuit project and environment with `capabilities.radio.enabled`
  set to `true`; and
- host-local credential handles for the Slack app-level and bot tokens.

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

Register both tokens through the host-local credential workflow. Keep only
their opaque handles in commands and configuration; never paste token values
into `spacesuit.yaml`, the environment, a shell history, a Git repository, or
a Slack message.

Enable the disclosed provider boundary and start the opt-in Radio service.
These are global host operations; they do not require a selected project or
environment:

```console
spacesuit radio enable \
  --app-credential-handle-id slack-radio-app \
  --bot-credential-handle-id slack-radio-bot \
  --disclosure-version slack-radio-plaintext-v1
spacesuit radio start
```

`enable` stores host-only credential references and records acceptance of the
Slack plaintext boundary. `start` validates the exact granted scopes, opens the
outbound connections, and reports `online` only after the connection and token
contract are proven. Login autostart is an explicit owner choice; ordinary
Spacesuit use remains daemonless when Radio is disabled.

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
turn establishes the opaque upstream session reference; later messages resume
it rather than reconstructing context from Slack history.

## Talk to Codex

Send an ordinary message in the bound thread:

```text
Find the cause of the failing checkout integration test and propose a fix.
```

Radio posts an immediate receipt with the stable Radio job ID, project,
environment, ref, and policy fingerprint. It coalesces progress and posts the
final response in the same thread. If Codex asks a question in its final prose,
reply normally; that reply is the next turn.

While a turn is active, ordinary new messages queue in Slack timestamp order.
They are never injected into a running terminal process.

## Control grammar

Controls must begin with an exact mention of the bound app followed by one
lowercase command:

```text
@spacesuit status
@spacesuit steer Focus on the database transaction boundary.
@spacesuit interrupt
@spacesuit cancel radio-job-01J...
```

- `status` is read-only and works even when the driver is unhealthy.
- `steer` targets the exact active Codex turn and fails visibly when there is
  no active turn.
- `interrupt` targets the exact active turn. Completion or failure can win a
  race that was already terminal.
- `cancel` removes the named pending or queued Radio job. For that exact active
  job it requests the accepted Codex interrupt operation.

A malformed leading app mention is rejected, not turned into a prompt. A
control message with files is also rejected. Mentions later in prose, quotes,
or code remain ordinary prompt content.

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
Progress posts are coalesced to at least five seconds apart; receipts, final
results, and failures are not delayed by that interval. The complete retained
scope and key lifecycle are listed in [state and files](../reference/state-and-files.md).

## Notifications, disconnects, and offline work

Slack’s native clients decide when and how to notify you. Spacesuit posts the
receipt, progress, result, or failure; it does not claim that an operating
system displayed a push notification.

If the host or provider disconnects, Radio persists accepted bounded work,
reconnects, and reconciles original messages after its per-conversation
watermark. It deduplicates retries and reports any retention or permission gap
it cannot fill. Expired work is reported rather than executed unexpectedly.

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
spacesuit radio uninstall
```

`stop` closes the active connector without deleting the binding. `unbind`
removes the selected project-thread association. `disable` closes Radio and
prevents dispatch while leaving ordinary local Spacesuit operation intact.
`panic` is the high-priority local containment path: it closes connectors,
rejects pending dispatch, requests cancellation of Radio-owned work, and locks
Radio until local recovery.

`uninstall` is the separately authorized destructive path. It revokes provider
credentials, deletes the OS-stored Radio content key, and removes only proven
Radio-owned ciphertext and state; it makes no storage-media secure-erase
claim.

Revoke or rotate both Slack tokens when credential exposure is suspected.

## Security boundary

Radio does not provide end-to-end encryption. Slack can process and retain the
messages, files, responses, and metadata sent through it. A compromised paired
Slack account can submit the closed Radio action set and cause bounded work or
denial of service; it cannot change the resolved plan, add a route or mount,
approve escalation, select an environment, or obtain the host-only Slack
tokens through the agent environment.

Read [Radio](../concepts/radio.md), [Mission Control](../concepts/mission-control.md),
[authority guarantees](../security/authority-guarantees.md), and
[troubleshooting](../operations/troubleshooting.md).
