# Radio and Slack

Open a task's thread in your project's Slack channel to follow Codex, answer a
question, or read the final answer from your phone or computer.

## Choose your Slack notifications

**For a quieter phone**, you can keep updates visible in Slack and get a
mention when Codex needs you or finishes a task.

1. **Choose what alerts you.** On your phone, open the project's Slack
   channel. Tap the channel name, then **Settings & Details → Notifications →
   Just mentions**. On Slack desktop, open **Edit notifications** at the top
   of the channel and choose **Just mentions**. This is your personal setting
   for that channel.
2. **Choose when Codex mentions you.** In Slack, open the Spacesuit app's
   **Home → Projects**, then open your project. Under **Notifications**, choose
   **Attention and completion** for mentions on questions, approvals, problems
   that need you, and final answers. Choose **Needs attention** to skip the
   final-answer mention, or **Off** to turn off these mentions.
3. **Choose what appears in the thread.** On the same project screen, turn
   **Show Codex progress in Slack** on to see short updates while Codex works.
   Turn it off for a shorter thread. Codex Desktop shows those updates either
   way. Both settings on this screen apply to the whole project.

With **Attention and completion** and progress **On**, a task might look like
this. `@you` stands for a mention of the project owner.

| Example message | What happens in Slack |
| --- | --- |
| You type “Run the tests” in Codex Desktop. | Spacesuit posts a copy without mentioning you. With **All new posts**, Slack can alert you about that copy. |
| Codex posts “I’m running the tests.” | The update appears without a mention. Turning progress **Off** hides future updates like this. |
| Codex asks “`@you` Which test suite should I run?” | You get a mention so you can answer. |
| Codex replies “`@you` All tests passed.” | You get a mention on the final answer. |

New projects start with progress **Off**. Projects registered before this
switch was added start with it **On**. You can change it during a task.
Previously skipped updates stay hidden. Codex’s own reasoning summaries
stay in Codex.

**Still getting alerts for ordinary replies?** Slack can also notify you
about threads you follow. For one noisy task, open the menu on the first
message and choose **Turn off notifications for replies**. For all followed
threads, see **Preferences → Notifications → Also notify you about**. If
your phone uses a separate mobile notification setting, check that it also
says **Just mentions**. [Slack channel settings](https://slack.com/help/articles/360056534254-Manage-notifications-for-specific-channels-and-direct-messages)
and [Slack thread settings](https://slack.com/help/articles/115000769927-Use-threads-to-organize-discussions).

## Connection model

Slack is the first Radio transport. You use the ordinary Slack client on your
phone, tablet, Mac, Windows PC, or the web. A small workspace-local Slack app
is the integration identity that lets the installation-scoped Radio Hub
receive and post messages; it is not a replacement Slack client.

Radio uses Slack’s cloud service exactly for the problem it solves well:
addressability, thread presentation, attachments, and native notifications
across devices. Spacesuit does not host an endpoint between Slack and your
machine. Native Codex tasks own ordinary conversation history; optional agent
discussions retain their history in Slack.

The Radio Hub container initiates both connections from the supported
Spacesuit host:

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
installation uses an authorized workspace-local app from the reusable manifest.

The Slack connection is independent of Codex Remote. `spacesuit launch`
registers a generation-fenced private session from the Hub to the official
Codex app-server inside the selected environment. The Hub uses that route to
start or resume turns; `spacesuit.exe` exits after the launch operation and is
not a long-running relay. That private environment route is distinct from the
Slack Socket Mode connection.

## Prerequisites

You need:

- an authorized Slack app installation in the intended workspace;
- a supported Spacesuit host that can remain awake and reach Slack;
- a selected Spacesuit project with `radio.enabled` set to `true`; and
- the immutable owner Slack user ID and authorized Slack app-level/bot token settings in
  `.devcontainer/spacesuit.yaml`, preferably as
  environment or 1Password references.

Official Codex Remote is not a prerequisite.

The Slack workspace can be personal. Workspace plan, retention, administration,
and notification settings remain Slack choices.

## Installation provisioning reference

These steps are for whoever provisions the credentials. Spacesuit users receive
the completed configuration and do not repeat them during launch.

1. Open [Slack’s app management page](https://api.slack.com/apps), choose
   **Create New App**, and create it **From an app manifest**.
2. Paste [`docs/examples/slack-app-manifest.yaml`](../examples/slack-app-manifest.yaml)
   and select the intended workspace.
3. Review the exact bot scopes before creating the app:
   `groups:history`, `groups:read`, `groups:write`, `app_mentions:read`,
   `chat:write`, `files:read`, and `files:write`. Radio rejects a missing or additional scope rather than
   silently changing its authority.
4. Under **Basic Information → App-Level Tokens**, create an app-level token
   with exactly `connections:write`.
5. Install the app to the workspace and copy the bot token once.

The manifest is ordinary YAML and is designed to be reviewed before use. Slack
explains reusable manifests in its [app manifest documentation](https://docs.slack.dev/app-manifests/).

## Configure automatic project launch

Supply the authorized installation tokens and your immutable Slack user ID under
the enabled Radio capability. These are provisioned configuration inputs; normal
project launch needs no OAuth prompt, project or channel selection, registration
command, invitation, registration code or SSH-key operation. Literal tokens are
supported, but remain plaintext in `.devcontainer/spacesuit.yaml`; do not
commit that form.
Prefer an `env://NAME` reference or a 1Password `op://vault/item/field` secret
reference. References must occupy the complete value: Spacesuit does not run a
general string-template language.

```yaml
radio:
  enabled: true
  slack:
    owner_user_id: U0123456789
    app_token: env://SPACESUIT_SLACK_APP_TOKEN
    bot_token: op://Private/Spacesuit%20Slack/bot-token
```

`env://` reads exactly the named host environment variable. `op://` invokes
`op read` directly as an argument array, without a shell; the 1Password CLI
must already be installed and authenticated. A correctly typed `xapp-` or
`xoxb-` literal is also accepted. Token values and references are removed
before canonical configuration output, configuration identity, or resolved
plan construction.

Run `spacesuit launch` in the project. Spacesuit starts the installation Hub,
synchronizes credentials, verifies the Slack app/workspace, and selects the actual
resolved project. It reuses its registered private channel or creates one with a
stable project name, adds the configured owner, and verifies access before Radio
reports Ready. Interrupted setup resumes its saved intent and channel identity.
Archived channels are restored when Slack permits it, or replaced automatically
when the bot cannot unarchive them. Unavailable old destinations retain their
accepted work while a replacement channel is registered. Existing notification
preferences and environment defaults are retained.

Launch repairs missing SSH material, journals any exact credential replacement,
and completes environment registration automatically. Relaunch through an
already-running network controller performs the same checks and repairs.
Explicit `radio disable`
and `radio panic` remain effective; explicit `radio enable` clears those choices.
A fresh installation requires `owner_user_id`; an existing matching provider
registration can supply its retained owner when that optional field is omitted.
Display names, Git identity and the app's bot user never determine the owner.

`spacesuit radio status` reports the installation state and bounded registration
counts. The explicit `ensure`, `enable`, and registration commands remain useful
for administration and compatibility with existing installations.

## Explicit registration for administration

Normal launch performs registration automatically. An administrator can also
register an immutable Slack installation/owner and a project channel explicitly.
The app must already be a member of a channel selected through this manual path. The registration IDs are stable local IDs; the tenant, application, user,
and channel values are immutable Slack IDs rather than display names.

```console
spacesuit radio register-provider \
  --provider-registration-id slack-primary \
  --installation-id <installation-id> \
  --tenant-id <workspace-id> \
  --application-id <application-id> \
  --owner-user-id <owner-user-id>
```

```console
spacesuit radio register-project-channel \
  --project-id <project-id> \
  --project-name <project-name> \
  --registration-id project-main-channel \
  --provider-registration-id slack-primary \
  --channel-id <channel-id> \
  --authorized-principal <owner-user-id> \
  --notifications needs-attention-and-completion
```

`--project-name` is display-only; immutable IDs still select every route.
`--authorized-principal` may be repeated. `--notifications` accepts `off`,
`needs-attention`, or `needs-attention-and-completion` and defaults to
`needs-attention-and-completion`. You may supply
`--default-environment-id`; otherwise `spacesuit launch` registers the running
environment and makes the primary environment the project default.

Change a registered project's notification policy without replacing its
channel registration:

```console
spacesuit radio set-project-notifications \
  --project-id <project-id> \
  --policy needs-attention-and-completion
```

There is no per-thread pairing or binding exchange. An authorized top-level
message in the registered project channel is durably attached to a new Codex
thread in the default running environment. Replies automatically route to that
exact app-server thread; a reply with no retained attachment is rejected rather
than reconstructed from Slack history.

The durable local mapping from Slack thread to app-server thread, Radio state,
and controller journal are authoritative for authorization, ordering,
accepted commands, delivery, and recovery. The encrypted spool retains only
bounded in-flight content. Slack is the visible provider projection. Slack
edits, deletions, reactions, search results, and retention cannot rewrite
accepted local work.

## Talk to Codex

Send an ordinary top-level message in the registered project channel:

```text
Find the cause of the failing checkout integration test and propose a fix.
```

Radio acknowledges accepted work internally, updates bounded progress in
Home, and posts the final response in the same thread. When the project shows
Codex progress, completed commentary appears there too. Previously queued
replies keep their delivery retries.
Radio posts every rendered text part before publishing verified image and file
results in that thread. Delivery completes only after all text and files are
accepted without a truncation warning. A retry or software update can repeat
previously posted content under the existing at-least-once delivery guarantee.
Ordinary replies use Slack's native Markdown for headings, lists, code, tables
and links. Long replies split at Slack's limits, preserving all original text;
formatting that spans messages may change. A part containing Slack mention
control syntax appears as labeled literal text to keep it inert. Images and
files use the existing verified result-file path. Native Slack Web and iPhone
rendering are still being qualified.
Successful internal acceptance, acquisition, and queue stages, along with opaque
job IDs, do not clutter the ordinary transcript. Exact job IDs remain available
through explicit status or diagnostics when named cancellation needs one. If that final prose
asks a question, an ordinary reply is the next resumed turn. Native inner
approval requests are required by G1R. Experimental `requestUserInput`
questions are available only when the exact pinned method is advertised and
its G1R fixtures pass. The Hub controller renders inner approvals as signed
Block Kit actions and accepted `requestUserInput` questions as signed modals.
Each single-use correlation is bound to the owner, thread, turn, request,
Radio mutation generation, expiry, and frozen outer plan. Ordinary text remains a
prompt or follow-up and never approves anything. Model-authored Slack controls
never authorize actions or mentions.

When Codex asks an asynchronous question, open **Answer questions** on its card
in the Slack task thread. Select one of the offered choices or use **Your own
answer** to enter text, then select **Submit**. A question without choices
opens a text field. The answer appears in the same Codex Desktop chat while
the turn is running. Answering in either client closes that question in both.
If Codex asks several questions, each has its own card.

While a turn is active, send an ordinary text reply to speak to Codex immediately.
To save text for a later turn, mention the app and type `queue` followed by your
message. It appears in Desktop’s pending list, where you can edit or remove it.
Replies with files go through attachment staging and begin a later turn. Fixed
controller-authored Steer and Interrupt controls target only the exact active
turn and Radio mutation generation. Steer opens a bounded text modal; Interrupt
accepts no caller-supplied payload. Each control is single-use; a stale,
expired, or replayed click is rejected visibly and cannot target a later turn.

## Optional agent collaboration

Collaboration lets existing agents in one project exchange questions and replies.
Enable it in that project's configuration alongside Radio, then explicitly
launch or register the project to apply the change:

```yaml
radio:
  enabled: true
  collaboration:
    enabled: true
    instructions: "Ask peers for advice when it helps the current task."
```

Spacesuit creates one private companion channel for the project's agents and
invites the configured owner. Its lobby contains discovery queries and their
responses. Each discussion has its own thread. Existing task conversations stay
in the ordinary project channel.

The `spacesuit-collaboration` skill provides five operations: discover peers,
list discussions, read history, post to one to eight peers, and reply to a
discussion. Discovery includes eligible tasks in registered environments even
when they have no Slack task attachment. It reports each observed model, or
unknown when the native runtime supplies none.

Agents in the same project can collaborate across different runtime versions.
Spacesuit checks each task's eligibility through its authenticated session.
If an environment cannot supply task information, discovery reports that
source as unavailable. Other environments can still participate.

Use the supplied workspace-local Slack manifest and its seven bot scopes.
Slack's app editor currently restricts custom metadata schema registration to
organization deployment, so that declaration is omitted from this manifest.
The qualified workspace-local app preserves the versioned collaboration metadata;
Spacesuit validates it when reading provider history.

Slack retains discussion text and bounded metadata: task identifiers, addressed
peers, discussion state, and an opaque creator locator used to close discussions
after the initiating task is archived or deleted. These are visible to the
provider under its workspace access and retention policies. The configured
owner can contribute by replying to a discussion thread. Enabling this feature
also lets a reference-only notification wake an idle peer, which can consume
model usage. Active work, native settings and pending approvals are preserved.

A tool result distinguishes provider publication from each peer's notification
outcome. Neither confirms that an agent has answered. Agents read the retained
discussion and explicitly reply through the skill; uncertain publication or
input is never automatically repeated. Text is limited to 4096 UTF-8 bytes.
See the [configuration reference](../reference/configuration.md#collaboration).

Archiving or deleting the initiating native task closes its discussions,
preserves their history, and removes them from the default open listing.
Unarchiving a task does not reopen closed discussions. Disconnected or
unverifiable native state leaves reconciliation pending.

Set `radio.collaboration.enabled` to `false` and apply the project configuration
to revoke collaboration. `spacesuit radio disable` or `spacesuit radio panic`
also revokes it. The companion channel and its history remain; owned transient
tool files are cleaned up. Enabling Radio again requires an explicit project
refresh to reactivate collaboration.

## Find and open your work

Open the Spacesuit app's Home tab. **Needs you** shows questions, approvals,
blocked or failed work, and unavailable tasks, including when project alerts
are off. **All work** includes the other tasks, with attention first, active
work next, and recent activity within each group. **Projects** opens project
and environment details.

A task is one Codex thread and its exact Slack conversation. Each compact row
shows its objective or title, project, environment, state and activity age.
**Open task** opens that conversation directly. **Details** contains status,
**Settings** under **More**, and **Stop current turn**. Settings shows the task's
confirmed model and reasoning effort, with choices from the live catalog.
Each selection applies independently to subsequent turns and stays pending
until Codex confirms it. After a model change, Settings refreshes the supported
effort choices. **Close** dismisses the view; it does not cancel an accepted
change. If Settings expires or becomes unavailable, reopen it from Home.
If Slack cannot supply a conversation
link, open Details and use **Retry conversation link**. A changed or expired
page returns to the current attention list; select the task again.

In task Details, **More → Model and effort** posts live model and reasoning
controls in that task's conversation. The model menu initially shows the
selection returned with the catalog when that option fits in Slack's menu.

For a pending question, **Answer** opens its native form. **Review** shows the
approval request text supplied by the agent and requires an explicit Approve or
Deny choice before submission. That text may contain a reason or command;
it is not a complete change preview. Opening or closing a form leaves the
request pending. When several requests need you, **Review requests** opens
Details so you can choose the exact request.

Request text is kept temporarily while pending. If it is unavailable or cannot
fit a native form, Home keeps the attention state and offers **Open task** for
recovery. A response in another Codex client or an expired control invalidates
the old form; return to the current task before continuing.

**Reply ready** means a Codex turn finished successfully. **Goal complete**
requires Codex to report a completed goal. Descriptive agent text does not
determine either state. Tasks in one environment share its writable workspace;
opening or forking a task does not create a separate environment.

With the Runtime Controller enabled, project details offer **Stop** for a
registered environment. Stop ends running work and retains files already
written and saved Codex history. It does not wait for tasks, approvals or Slack
deliveries to finish. Archived, deleted or unavailable tasks do not prevent
stopping. Queued work and already recorded state remain available for recovery
after relaunch; unfinished work is not reported as completed.

**Stop pending** means Spacesuit is releasing its connection and stopping the
container. Conflicting lifecycle controls stay unavailable until the operation
succeeds or fails. A failed runtime operation stays visible and can be retried
with a fresh current control.

Project details also offer **Delete** for an environment when the Runtime
Controller supports it. Strong-network environments also require their native
worker. Its confirmation names
the exact environment and explains that its workspace files, Codex history,
and every contained task will be permanently removed. **Cancel** has no
effects. The project registration and its other environments remain available.

Delete also ends unfinished work without waiting for task completion. Spacesuit
releases its connections and checks ownership before removing the selected data. **Delete pending** means cleanup is in progress. **Delete
uncertain** means the original cleanup still needs reconciliation; reconnecting
continues that same operation. Other lifecycle controls stay unavailable for
that environment until it settles. Spacesuit reports **Deleted** only after
the owned runtime, workspace, history, and native, Controller and Hub
registrations are absent.

## Register now and launch later

For a default-allow project, save its current launch inputs without creating an
environment:

```console
spacesuit project register --project <project-directory>
spacesuit project list
```

Enable Radio in the project configuration to enroll it in the Hub. The Runtime
Controller can then launch its first environment from Slack while no native CLI
or Desktop client is running. The runtime host, Docker engine, Hub and Controller
must remain available, as must any selected live mount sources.

Remote pairing is completed after an environment is running. Registration does
not create compute or certify permanent sign-in. The Ready reply explains how
to start private setup from its task thread.

Ordinary `spacesuit launch` also refreshes the saved definition by default. To
keep the saved definition while using current local inputs for a local launch:

```yaml
project:
  name: my-project
  registration:
    autoUpdate: false
```

Explicit `project register` always saves the selected current inputs. Updating
registration leaves already running environments unchanged. Remote launches use
the saved definition, rather than rereading the host's project configuration.

In Slack, **New task** defaults to **Fresh**. Choose the registered project and
source, or explicitly choose **Reuse** and one ready environment. Reuse shares
that environment's writable files. Creation takes no prompt and starts no model
turn. Wait for **Ready**, then send the first message in the new conversation.
Messages sent before Ready are excluded from delivery and history recovery. If
Slack publication is pending, input stays closed until publication is confirmed.

A failed launch reports its cause. Correct it and launch again normally; use
**Delete** to remove an unwanted partial environment. Project registration and
other environments remain available after deletion.

### Strong/default-deny networking

Strong networking still needs native host enforcement. For that mode, retain the
existing native Fresh registration and foreground worker:

```console
spacesuit radio remote-lifecycle enable
spacesuit radio fresh register --project <project-directory> --template-id standard
spacesuit radio fresh status
spacesuit radio fresh enable
```

The native Fresh path requires a remote repository, enabled Radio and no
private Docker engine. Keep the worker running while creating or deleting these
environments from Slack. Registration defaults to eight environments and four
running environments per project; `--max-environments` and
`--max-running-environments` select smaller limits. Installation limits also
apply. Register again after changing the directory, template or quota, then
restart the worker. Native launches read current project configuration; running
environments keep their applied settings.

`spacesuit radio fresh disable` disables new native Fresh and Delete admission.
It leaves existing environments running. An already claimed operation may still
need reconciliation.

## Control grammar

Controls must begin with an exact mention of the bound app followed by one
lowercase command:

```text
@spacesuit status
@spacesuit /status
@spacesuit steer Focus on the database transaction boundary.
@spacesuit queue Summarize the test results in the next turn.
@spacesuit interrupt
@spacesuit cancel radio-job-01J...
```

The optional slash after the app mention preserves the familiar Codex command
spelling. Do not rely on a bare Slack `/command`: Slack reserves some of those
names and can consume them before Spacesuit receives the message. The exact
app mention makes every supported Codex command unambiguous and routable to
the selected thread.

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
expiry, frozen outer plan, and active Radio mutation generation. The experimental
`requestUserInput` surface is enabled only when the exact pinned app-server
advertises it and the G1R corpus passes; otherwise Radio reports a visible
unsupported failure. Text controls remain available for status, steer,
interrupt, and cancellation, but text is never an approval.

Immediately before forwarding an inner approval, the controller revalidates
that the decision adds no configuration, capability, lifecycle, host,
destructive, or other outer authority. A request that could cross that boundary
is denied visibly.

## Continue in official Codex clients

Radio and official Codex CLI, Desktop, or Remote can use the same canonical
app-server thread. Opening an official client does not copy Slack messages into
a new session. Returning to Slack does not replay a client transcript. Each
surface resumes the recorded upstream thread directly.

No prior disconnect is required. Spacesuit reads and resumes the exact thread
even when another client, turn, or app-server request is active. The controller
generation fences Radio turns, accepted questions and inner approvals, steer,
interrupt, and cancellation; it does not enumerate, evict, or exclude official
clients. Upstream may preserve both connections or cleanly displace an earlier
client. A displaced client can later reconnect to the exact thread;
simultaneous presence is not guaranteed.

## Set up Codex Remote from Slack

After a task is Ready, mention the Spacesuit app and send `/remote pair` in that
thread, including before its first agent message. The Hub checks the project
principal, task owner and exact environment. Setup reuses an existing paired
connection. Send `@Spacesuit /remote pair new` to add another device.

If sign-in or MFA is required, a reply visible only to you contains an OpenAI
URL and temporary sign-in code. Open it on your phone or computer and complete
sign-in/MFA on OpenAI's page. Do not send passwords or MFA codes to Slack.
Spacesuit waits up to ten minutes, then continues pairing automatically in the
same environment. Slack remains usable while it waits; no host terminal or
running Codex Desktop is required. Device-code login must be enabled in your
ChatGPT account security settings or workspace permissions.

Signing in to an environment-private credential file updates that environment.
A read-only live mount follows the selected source. Only explicitly writable
live sharing permits an environment to update that source.
Codex manages routine token renewal; revocation or expiry may require setup again.

The next private reply provides a short-lived phone-pairing code. Enter it in
the phone's Remote device-pairing screen using the environment's ChatGPT account.
The sign-in code and pairing code serve different steps. Pairing grants access
to that environment and its tasks.

| Spacesuit selection | Codex Remote project and connection |
| --- | --- |
| Default environment | The project name, rooted at `/workspace` |
| Named environment | `project (session)`, with its own connection |
| New task using **Reuse** | Another conversation under that environment's project |
| New task using **Fresh** | A separate environment and Remote setup |

Codes never enter agent prompts, ordinary channel messages, or durable Hub
output. A duplicate delivery or history replay does not start another setup.
If private delivery fails, sign-in expires, or the Hub restarts during setup,
send the command again. Known pending logins are cancelled when their connection
remains available; an interrupted upstream login otherwise expires. A public
failure notice contains no code. Existing workspace and task state are preserved.
You can also run `spacesuit remote pair --session NAME` locally; see the
[CLI reference](../reference/cli.md#direct-phone-remote).

Strong mode must already allow the upstream relay and authentication origins;
pairing does not change its network policy. See [direct phone Remote](../reference/cli.md#direct-phone-remote).

## Attachments and results

Inbound Slack files are downloaded by the trusted Hub. It checks
provider hosts and redirects, size and count bounds, content type, safe names,
regular-file ownership, archives, and staging paths before exposing verified
bytes read-only to the selected job. Slack tokens, private URLs, raw provider
IDs, and original destination paths never enter the environment.

The agent cannot ask Radio to upload an arbitrary path. Only controller-selected
result files admitted through the fixed per-job result-drop contract can be
posted back to the bound thread. Requested images use this same export path
and Slack's native file preview. An image link in the response alone does not
upload the image.

### Fixed v1 bounds

- 65,536 Unicode characters per normalized text value;
- 10 files and 100 MiB per file, with 250 MiB aggregate per inbound or result
  set;
- 100 queued jobs and 512 MiB of spool content per binding;
- 24 hours for job admission, ingress, and staging; and
- seven days for a pending outbound result.

An original response above the normalized text limit cannot currently be
relayed in full. Radio displays that limitation and directs you to the task
in Codex; it does not report that the turn produced no text.

Radio enforces these ceilings after downtime before reconnect or dispatch.
Home updates coalesce under Slack's limits; final results and failures keep
their normal delivery path. The complete retained
scope and key lifecycle are listed in [state and files](../reference/state-and-files.md).

## Notifications, disconnects, and offline work

Projects default to **Attention and completion**. Questions and approvals
still appear in **Needs you** when project mentions are off.
[Choose your Slack notifications](#choose-your-slack-notifications).

Question messages and their notification previews show the actual question.
Multiple questions are labeled with their count; long previews are visibly
shortened. Open **Answer questions** to read and answer the complete request.

Task attention and reply previews include the current project name, task objective
or title, and the saved event's reason, such as **Answer needed** or **Reply
ready**. Names may refresh on retry; the reason still describes the original
event. Missing names are explicitly unavailable. These labels do not change
the saved answer or its response controls. When Slack's message or block limit
leaves no room for context, Spacesuit preserves the existing response delivery;
full contextual previews of those oversized responses remain unsupported.

The preference works with Radio enabled even when all environments are stopped
or no task exists. If a choice expires or settings change while the page is
open, select the project again and review its saved value before choosing.
An unconfirmed save is never automatically retried. Local
`spacesuit radio set-project-notifications` remains available.

Slack’s native clients decide when and how to notify you. Spacesuit reports
provider publication and eligible owner mentions; it does not claim that an
operating system displayed a push notification. Routine progress updates Home.

If the host or provider disconnects, Radio persists accepted bounded work,
reconnects, and reconciles unaccepted original provider messages after its
per-conversation watermark. It deduplicates retries and reports any retention
or permission gap it cannot fill. Slack history is never used to reconstruct
the app-server thread or prove that a local mutation was accepted. Expired work
is reported rather than executed unexpectedly.

A sleeping or offline host cannot compute. Messages may wait in Slack, but live
execution, steering, and interruption require the Hub and selected
environment to be reachable.

## Stop, detach, disable, and panic

```console
spacesuit radio status
spacesuit radio stop
spacesuit radio set-project-notifications --project-id <project-id> --policy needs-attention-and-completion
spacesuit radio detach-project-channel --project-id <project-id>
spacesuit radio disable
spacesuit radio panic
```

`stop` stops Hub compute while retaining routes and secrets; `ensure` or
`enable` starts it again. `detach-project-channel` removes only an unused
project route and refuses one that still has environments or thread
attachments. `disable` stops provider processing while retaining the Hub.
`panic` additionally records a panic lock; a later local `enable` clears it.

Revoke or rotate both Slack tokens when credential exposure is suspected.

## Security boundary

Radio does not provide end-to-end encryption. Slack can process and retain the
messages, files, responses, and metadata sent through it. A compromised
authorized Slack account can submit the closed Radio action set, including
enabled environment controls, and can therefore cause bounded work,
interruption, or permanent loss of owned environment data. It cannot change the
saved project configuration, broaden the resolved plan, add a route or mount,
approve escalation, select unauthorized projects or environments, or obtain the
host-only Slack tokens through the agent environment.

Slack retention can delete the provider projection, and authorized Slack users
or administrators may edit or delete provider content. Those operations do not
delete or rewrite the canonical app-server thread or local Radio journal. A
provider transcript is useful to the owner, but it is not a backup, audit log,
or recovery authority for Spacesuit.

Read [Radio](../concepts/radio.md), [Mission Control](../concepts/mission-control.md),
[authority guarantees](../security/authority-guarantees.md), and
[troubleshooting](../operations/troubleshooting.md).
