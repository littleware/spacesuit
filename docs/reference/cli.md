# Command-line reference

`spacesuit` prepares selected local inputs and asks the Runtime Controller to
launch and manage default-allow environments. CLI and Slack share that Controller
inventory and lifecycle. The CLI can then attach the official Codex client to the
environment-side app-server. Docker strong/default-deny networking uses native
host enforcement. Kubernetes uses its installed Controller and namespace engine.

Commands are parsed as argument arrays without shell interpolation. Typed
project overrides accepted by `launch`, `codex`, and `exec` are owner-authored
inputs and are validated exactly like `.devcontainer/spacesuit.yaml`.
Selectors, environment variables, and output options cannot add authority.

## Front door

```text
spacesuit
spacesuit launch
spacesuit launch --wait-ready
spacesuit launch --connect
spacesuit launch --pair
spacesuit launch --project C:\path\to\project
spacesuit launch --registered-project PROJECT_ID --session NAME --connect
spacesuit launch --format json
```

Inside an initialized project tree, bare `spacesuit` is exactly the same
operation as `spacesuit launch`: both discover the nearest initialized
ancestor, create or reuse its default environment, start the image-owned app-
server, and return without attaching a client. From elsewhere, use `--project
<path>` to select the initialized project root. Add `-c` or `--connect` to
`launch` when the same command should also open the installed official native
Codex CLI. Launch prints a concise human summary by default. Use `--format
json` only when a script needs the complete typed result.

In normal mode, ordinary launch returns when the workspace and selected inputs
are usable and the protected runtime process has started, while the Controller
finishes project, SSH and configured client services.
The result says `workspace-ready` with services pending. Saved-project `exec` can
use that workspace immediately. Desktop/SSH waits for verified services on first
connection. Use `--wait-ready` when a script needs full readiness; `--connect` and
`--pair` imply it. Strong mode always waits for full admission and readiness.
Already-ready environments return the usual ready result. Local launch also waits
when it needs to publish an enabled collaboration configuration.

Interactive human-output launch shows an activity indicator and elapsed time
through preparation and waiting, including long clones. Runtime-owned
default-allow Docker clones also show measured receiving/resolving progress and
an approximate time remaining for that clone phase when enough samples are
available. Later setup and unmeasured steps show remaining time as unknown.
These estimates add no launch probes or waits. JSON and redirected output
contain no terminal animation.

Use `--registered-project PROJECT_ID` with `launch`, `codex`, `exec`, or `remote`
to select a saved project without a checkout. The saved runtime supplies the
connection; a new client discovers the project among its trusted named runtimes.
This selection uses the Controller's saved inputs and does not capture local
credentials or refresh live sources. Local project overrides and `--rebuild`
require a checkout. `status`, `stop`, and `remove` keep `--project PROJECT_ID`.

The first interactive human-output launch offers Codex Remote pairing. Asking
does not require full readiness: accepting waits for services before setup;
declining preserves early workspace-ready completion and does not enable Remote.
The offer does not repeat for that retained environment. Noninteractive and JSON
launches never prompt. Use `--pair` to accept guided Remote setup without the
yes/no question, optionally together with `--connect`; use human output because pairing credentials are not JSON
launch records. The phone must use the container's ChatGPT account, with MFA
enabled. A code authorizes access to the environment, not just one thread.

```text
spacesuit init [--project PATH]
```

`init` uses the current directory as its target root unless `--project <path>`
selects another directory. It previews and atomically creates exactly the
project settings, Compose service, customization Dockerfile, Docker ignore,
Dev Containers adapter, and local gitignore under `.devcontainer/`. It refuses
every existing or conflicting target. It does not compile a plan, contact
Docker, create an environment, read credentials, or start Codex.

## Environment and Codex operations

| Command | Purpose |
| --- | --- |
| `spacesuit runtime add NAME [--context CONTEXT] [--radio] [--format human\|json]` | Set up the Kubernetes cluster selected by the kubeconfig context as the named runtime, or reconcile and upgrade it, and record its connection on this machine. A project selects it with `runtime: NAME`. Add `--radio` to provision the optional Radio Hub. Repeating setup without this flag preserves an already provisioned Hub. |
| `spacesuit project register [--project PATH] [--rebuild] [--refresh-sources] [--format human\|json]` | Save selected project inputs for later runtime launching without creating an environment. Enroll the project with the Hub when Radio is enabled. `--refresh-sources` explicitly updates Kubernetes live sources in place from this host. Human output is the default. |
| `spacesuit project list [--format human\|json]` | List saved Controller project definitions. Human output is the default. |
| `spacesuit project unregister PROJECT_ID [--format human\|json]` | Forget a saved launch definition while retaining existing environments. Human output is the default. |
| `spacesuit launch [--project PATH] [--session NAME] [-c\|--connect] [--format human\|json]` | Create or reuse the selected environment and start its image-owned Codex app-server. Human output is the default; select JSON explicitly for automation. Add `-c` or `--connect` to attach the installed official native Codex TUI. Bare `spacesuit` is the non-attaching form. |
| `spacesuit codex [--project PATH] [--session NAME] (--prompt TEXT \| --prompt-file FILE \| --stdin) -- [Codex exec options]` | Invoke official headless Codex with exactly one prompt source and preserve unrelated options as literal arguments. |
| `spacesuit exec [--project PATH] [--session NAME] [--use-applied-config] -- PROGRAM [ARG...]` | Run one argument vector inside the selected environment; no shell is implied. |
| `spacesuit stop [--session NAME]` | Stop selected compute while retaining state according to its declared disposition. |

Launch refreshes the saved project definition by default. Set
`project.registration.autoUpdate: false` to use current local inputs for that
launch while preserving the saved definition for later Slack launches. Explicit
`project register` always updates the saved definition; it does not change
already running environments.

Kubernetes registration seeds absent selected live sources in the installation's
shared source claim. Existing sources are retained unless `--refresh-sources` is
specified. Ordinary launch and attachment never upload an older host copy.
File refresh preserves the bound inode. Live changes apply to environments sharing
that source; source publication does not itself restart Codex.

For launch, omitting `--session` is shorthand for `--session default`. A named
session is an independent environment for the same project. Readable container
names include the project, the session when present, and a short derived
identity suffix that prevents ambiguous valid names from colliding. Names are
descriptive only: immutable Spacesuit IDs and ownership labels remain the
authority for lifecycle operations.

For a restricted local start, the controller creates one persistent primary
container behind closed admission. It runs and removes a short-lived setup
instance of the already-selected project image before releasing project
execution or credentials. One bounded per-project native controller process
keeps admission, policy DNS, pass-through routing, and the authenticated Remote
tunnel alive. A required provider cell that cannot prove this sequence fails.

The Windows setup executable adds only Spacesuit's own `bin` directory to the
current-user PATH; it never edits the machine PATH. Spacesuit does not replace
the official native Codex installation or maintain a second native-client
cache. Interactive use is `spacesuit launch --connect`; headless use selects
one Spacesuit prompt source and passes unrelated official `codex exec` options
after `--`.

For configured Kubernetes `exec`, `--use-applied-config` uses the selected
session's currently applied running configuration even when local or saved inputs
differ. It preserves root/ownership and runtime security checks, makes no
configuration changes, and fails if startup or setup is needed. It also works
with `--registered-project ID` without a local checkout. The normal command keeps
its existing preparation/launch behavior. The Controller makes the input decision;
command I/O then goes directly to the Runtime. This option is Kubernetes-only;
Docker reports it as unsupported before effects, while normal Docker exec is unchanged.
Do not combine it with `--repo`, `--ref`, `--branch`, `--config-overlay` or `--set`,
which request changed invocation inputs. Existing project/session selection,
output format and supervision limits remain available.

`exec` receives only the workspace, project image, projections, credentials,
and capabilities in the accepted plan. Model-generated commands never enter a
host runner.

### Launch image rebuild

`launch --rebuild` forces one Compose project-image build before launch. It
requires a local checkout and `container.compose_build: true`; it cannot be
combined with `--registered-project`. All sessions of the project share the
stable project-derived image. Without `--rebuild`, an opted-in project builds
only when that image is missing. Spacesuit performs no Dockerfile or build-context
staleness check, and BuildKit still reuses its ordinary cache. Kubernetes does
not build project images and rejects `--rebuild`; publish the selected image first.

### Project overrides

These flags are accepted by `launch`, `codex`, and `exec` with a checkout, but
cannot be combined with `--registered-project`:

| Flag | Effect |
| --- | --- |
| `--repo URL` | Replace the workspace repository URL and select remote workspace mode. |
| `--ref KIND:VALUE` | Select a nonempty acquisition ref of kind `branch`, `tag`, `commit`, `remote-ref`, or `pull-request`. Requires a remote workspace or `--repo`. |
| `--branch NAME` | Select `branch:NAME`; cannot be combined with `--ref`. |
| `--config-overlay PATH` | Merge a partial YAML object. A relative path is resolved from the selected project root. |
| `--set PATH=VALUE` | Apply a dot-field-path assignment with a YAML/JSON value. Repeat the flag for multiple assignments; later assignments win. `null` removes a field. Paths cannot traverse arrays or non-object values. |

Precedence is direct repository/ref flags, then ordered `--set` assignments,
then the overlay, then the project file, then defaults. All inputs pass the same
public configuration schema and secret-handling rules. The flags do not edit
`.devcontainer/spacesuit.yaml`. Ordinary launch still refreshes the saved project
definition unless `project.registration.autoUpdate: false`, so an override can
also affect later launches from that saved definition. Changing the repository
or ref selects acquisition for a new checkout; it does not reset a surviving
checkout.

For an initialized project with a remote workspace:

```text
spacesuit launch --ref branch:main
spacesuit launch --set container.resources.cpu_milli=3000
```

### Codex maintenance

| Command | Effect |
| --- | --- |
| `spacesuit codex [--project PATH \| --registered-project PROJECT_ID] [--session NAME] update [--format human\|json\|jsonl]` | Request immediate background preparation of the latest verified official stable Codex release for the selected existing environment. Inspect status for activation or deferral. |
| `spacesuit codex [--project PATH \| --registered-project PROJECT_ID] [--session NAME] status [--format human\|json\|jsonl]` | Show current and available releases, preparation/activation phase, next check, bounded reason, and independent image-preparation status without launching environment work. |

`codex update` and `codex status` need no prompt source. Put project and session
selectors before the subcommand; only `--format` is also accepted after it.
Both commands target an existing environment. An accepted update request means
background preparation was requested, not that activation has completed.
Human output is the default. Both `json` and `jsonl` currently emit one JSON
object followed by a newline, not the headless event stream. See
[update and rollback](../operations/update-and-rollback.md) for activation policy.

## Direct phone Remote

```text
spacesuit remote pair [--project PATH] [--session NAME] [--new-device]
spacesuit remote status [--project PATH] [--session NAME]
spacesuit remote disable [--project PATH] [--session NAME]
```

These commands target the existing app-server; they never start a second one
or create an environment. `pair` enables persistent upstream Remote access and
reuses an existing paired connection. If no device is paired, it prints a
short-lived manual code and its expiry. Enter it in the phone's Remote
device-pairing screen. Use `--new-device` to add another device to an already
paired environment. Request setup again if an unused code expires. `status` reports the
relay connection state, not proof that a phone is paired. `disable` stops Remote
access without stopping the environment or revoking previously paired devices.

Codex Desktop is not the relay for this path. Enrollment and device grants are
owned by Codex and retained with its authentication and session storage.
Supported retained Spacesuit restart restores the app-server and enrollment;
an out-of-band Docker restart currently does not restore the environment's
app-server/SSH processes. See [recovery](../operations/recovery.md).

Remote requires ChatGPT authentication and account MFA; API-key-only login is
not supported by upstream. When sign-in is missing or enrollment requires MFA,
setup displays OpenAI's device sign-in URL and a user code. Open the URL, enter
that code, and complete sign-in/MFA on OpenAI's page. Keep the CLI open; it waits
up to ten minutes and then continues pairing automatically. Device-code login
must be enabled in the account's security settings or workspace permissions.
The sign-in code and subsequent phone-pairing code are different credentials.
Never paste either into an agent prompt or public channel.

Signing in changes the environment's Codex credentials. Existing optional auth
sharing stays as configured: Docker live mode also writes the selected host auth file;
copy mode and unshared credentials remain local to the environment. Codex owns
routine token renewal. If access is revoked, sign-in expires, or setup is
interrupted, run the same setup command again; it preserves workspace and tasks.
An interrupted CLI may leave an upstream login to expire. Setup never logs out
first or automatically replays task input.
Kubernetes live authentication writes the selected shared cluster file. Host
refresh is explicit; cluster renewal does not depend on the originating machine.

Pairing belongs to an environment. Its default session uses the Spacesuit
project name for the Codex project rooted at `/workspace`; named sessions use
`project (session)`. Tasks reusing an environment share this project and Remote
connection. Fresh environments have separate connections. Registration saves
launch inputs with no compute; complete Remote setup after launch.

Strong mode preserves the existing admitted policy. The default ChatGPT model
and authentication routes cover `chatgpt.com:443` and `auth.openai.com:443`.
With a custom model, explicitly allow the Remote relay origin in
`network.egress` before launch. HTTPS and WSS use TCP port 443; Remote needs no
public inbound port. Later pairing commands reuse the running network
controller and never restart it or broaden its authority.

## Read-only views

| Command | Purpose |
| --- | --- |
| `spacesuit --version` | Report product/build identity and supported configuration, state, journal, machine-output, and host-control schema versions without project or backend access. |
| `spacesuit list` | List Controller-owned environments and registered projects at global or project scope. |
| `spacesuit status [--session NAME]` | Report committed lifecycle, a bounded current compute/process observation, and historical verification separately. |
| `spacesuit status --deep [--session NAME]` | Inspect full runtime compatibility and current enforcement. |
| `spacesuit policy` | Render the redacted requested, effective, realized, verified, and residual authority view for a project or environment. |
| `spacesuit logs` | Read a bounded number of controller and lifecycle records. |
| `spacesuit auth status` | Report configured authentication-source and projection availability without values. |
| `spacesuit doctor inspect` | Inspect local operations stores and selected runtime compatibility without launching or repairing workloads. |

`list` reads the existing Controller inventory, including registered projects
with no environments. `--format json` returns `spacesuit.list/v3`; each project
contains environment entries with `environmentInstance` and the Controller's
`environment` facts, plus an optional `providerObservation` holding typed
physical facts when the runtime supplies them. Every runtime uses this one
format. The Controller must be reachable for this query.

Read-only operations do not start a runtime to improve the result. Missing
required facts remain null or unverified; stale receipts are never presented
as current success.

`policy` performs the fresh read-only Docker inspection needed for realized
authority. Ordinary `status` separates current compute/process observations
from recorded lifecycle and historical verification. `status --deep` and
`doctor inspect` use the selected runtime's compatibility inspection; missing
facts remain `unverified` and inspection failures remain visible. Raw host-engine access is expanded
authority and voids verified policy containment.

## Diagnostic bundles

Preview freezes the diagnostic records in one bounded local pending snapshot.
Creation writes those exact previewed bytes without collecting new observations.
A new preview replaces the pending snapshot; successful creation removes it.
Use the same config path, project/environment selectors and destination for both
commands. Changed contents or inputs require a new preview and consent. See the
[diagnostic guide](../operations/doctor-and-diagnostics.md#diagnostic-bundles).

| Command | Effect |
| --- | --- |
| `spacesuit doctor bundle-preview DESTINATION [--config PATH] [--project PROJECT_ID] [--environment ENVIRONMENT_ID]` | Preview the exact local diagnostic manifest, exclusions, uncompressed byte count, destination identity, digest, and consent ID. Emits JSON. |
| `spacesuit doctor bundle-create DESTINATION --consent CONSENT_ID [--config PATH] [--project PROJECT_ID] [--environment ENVIRONMENT_ID]` | Require the unchanged preview and matching consent before creating a local gzip-compressed tar archive. Never overwrites an existing destination or uploads a bundle. |

Doctor bundle commands take a positional destination, not `--destination`, and
have no `--format` or `--session` option. `--config` defaults to
`.devcontainer/spacesuit.yaml`; `--project` selects a recorded project ID, not a
checkout path. Select `--environment` explicitly when multiple registered
environments are present. Consent binds the preview to its destination and
selected records. Typed records are bounded to
64 MiB uncompressed; arbitrary files, credentials, prompts, user content,
process-environment blocks, and memory/crash artifacts are excluded. See
[diagnostic bundles](../operations/doctor-and-diagnostics.md#diagnostic-bundles).

## Synchronization, state, and recovery

| Command | Purpose |
| --- | --- |
| `spacesuit sync [--session NAME]` | Refresh only eligible configured projections for the selected environment and publish them atomically. |
| `spacesuit auth refresh [--session NAME]` | Refresh configured authentication projections for the selected environment. |
| `spacesuit export [--session NAME] --destination <new-archive.tar>` | Stream the proven-owned workspace to one create-new local tar archive and emit its typed digest receipt. |
| `spacesuit recover inspect [--session NAME]` | Compare the host journal, immutable receipts, and fresh provider inspection and return supported recovery actions. |
| `spacesuit recover apply [--session NAME]` | Apply one exact recovery action from the current inspection result. |
| `spacesuit reset [--session NAME]` | Remove explicitly selected resettable scopes while retaining the environment identity. |
| `spacesuit remove [--project NAME] [--session NAME] [-c\|--component compute,workspace,codex-session,engine] [--dry-run] [-y\|--yes] [--format human\|json]` | List the current or named project's environments and choose one or more interactively. `--session NAME` selects one directly. Omitted components means all four. Shared services remain. |
| `spacesuit remove hub [--dry-run] [-y\|--yes] [--format human\|json]` | Remove only the Radio Hub workload while retaining its installation configuration, authentication, routes, journals, and named volumes. |
| `spacesuit remove runtime NAME [--retain-state] [--dry-run] [-y\|--yes] [--format human\|json]` | Uninstall the named runtime and all its owned data after exact preview and confirmation. `--retain-state` stops compute and preserves state for reinstall. |
| `spacesuit remove controller [--dry-run] [-y\|--yes] [--format human\|json]` | Remove only the Runtime Controller workload while retaining its installation state and named volumes. |
| `spacesuit remove all [--dry-run] [-y\|--yes] [--format human\|json]` | Remove every project environment, both shared workloads, and their now-unused system network. No project, session, or component selector is accepted. Protected installation state, images, and project definitions remain. |
| `spacesuit recreate [--session NAME]` | Recreate selected replaceable scopes after exact preview and authorization. |
| `spacesuit gc preview [--session NAME]` | Inventory ownership-proven cleanup candidates without mutation. |
| `spacesuit gc apply [--session NAME]` | Remove only the authorized candidates that still pass ownership and liveness checks. |

For a failed default-allow launch, correct the reported cause and run `launch`
again. Use ordinary `remove` to discard an unwanted partial environment. The
`recover` commands apply to native strong-network operations.

`sync` refreshes the generated project projection. A configured workspace has
one optional ref, resolved to an exact commit when the workspace is acquired.

`export` never overwrites a destination. It reinspects immutable workspace
ownership immediately before streaming and records the archive digest in the
operation journal and receipt.
For Kubernetes, the selected environment must be running; export uses its existing
Pod and does not start a stopped environment.

`stop` is not `remove`. Durable workspace, Codex-session, service, engine,
controller-journal, and Radio state remain separate from replaceable compute
and caches.

For `remove`, `--project` is a registered project name shown by `spacesuit
list`, not a filesystem path. This permits cleanup outside the project tree.
Without `--session`, the command lists only that project's environments with
their session names, IDs and states in a checkbox list. Use arrow keys to move,
Space to check or uncheck an environment, and Enter to continue. All boxes start
unchecked; Escape or submitting no checked boxes cancels. Selected environments are
previewed before one confirmation. With no environments, the command reports
that fact and changes nothing. For scripts, select one explicitly with
`--session NAME` to bypass the list; use `--session default` for the default
environment. Adding `--yes` also skips the remaining confirmation.
`--yes` skips confirmation but never selects environments, and `--dry-run`
shows the chosen previews without removing resources.
The only selectable environment components are `compute`, `workspace`,
`codex-session`, and `engine`. Partial component removal retains the lifecycle
record; full environment removal deletes that inert record after all four
components are absent. `remove hub`, `remove controller`, and `remove all` use
the current project's saved installation, or the default Docker installation
outside a project. `remove all` destroys every environment's managed workspace
and Codex-session history in that installation. It retains Spacesuit
installation configuration and authentication, Hub/Controller durable named
volumes, images, build cache, the installed binary, and project
`.devcontainer` files. On Kubernetes, the shared source claim, system claims,
namespaces, and node engine remain installed. `remove runtime NAME` is the
separate command for completely uninstalling that installation.

`spacesuit config schema` describes the embedded configuration schema. Export
its exact JSON Schema with `spacesuit config schema --format json`.

## Headless work

Headless Codex runs in the foreground of the invoking process and returns one
bounded terminal result. It uses the same accepted environment and image-owned
official runtime as interactive use. Native commands use human output by default:
`codex` prints the completed agent response, `codex update` prints its outcome,
and `exec` preserves the program's stdout and stderr. Select `--format json` or
`--format jsonl` explicitly for machine output. JSON/JSONL output, timeouts, signals,
final results, and backpressure remain typed and bounded. V1 has no separate
durable asynchronous run registry or `follow`, `wait`, or `cancel` command
family. Radio owns its own queued-job controls.

For foreground Kubernetes `codex` and `exec`, press Ctrl+C to cancel that
invocation. Spacesuit force-stops the exact command process with SIGKILL, even
when input or output is blocked. A cancelled result requires confirmed exit and
the original execution's numeric exit code. Spacesuit does not infer a signal
from values such as 137 or 130. Missing exit confirmation is a non-retryable
unknown-completion failure. A confirmed stop without its numeric result also
fails without a fabricated terminal record. This stop does not guarantee that an
interrupted headless Codex thread can resume; ordinary interactive interruption
is unchanged. Closing a connection, reaching the native wait deadline, or
exhausting output capacity does not request cancellation and may leave the
admitted command running. Uncertain work is never replayed automatically.

Reusable worker pools and their command family are deferred. Concurrent work
uses independent top-level environments.

## Kubernetes development

No Spacesuit command manages a project's own target cluster; hosting Spacesuit
itself in a cluster uses `spacesuit runtime add`. Configure the
optional top-level `kubeconfig` seed when a container needs host cluster access;
the agent runs `k3d`, `kubectl`, and any other cluster commands directly.

## Updates

The host controller has no self-update command. Update through the package
manager that installed Spacesuit, or run `install` from a newer verified native
package. Roll back by installing an older verified package through the same
channel. Launch never updates the native installation. `agents.codex.auto_update`
defaults to true and checks for newer verified official standalone Codex releases
in the background, normally every 24 hours. Ordinary launch and connection do
not perform release discovery or download. Use `codex update` to request an
immediate background check and `codex status` to inspect progress. Image
preparation is independent of the runtime package update. See
[update and rollback](../operations/update-and-rollback.md).

## Radio

Radio commands use the current project's saved runtime. Commands naming a project
use that project's registration. Kubernetes Hub and Controller stop/start operate
independently and retain their state. Their images are pinned by runtime setup;
use `spacesuit runtime add` for installation image updates. Radio `--image` overrides
apply to Docker.

Radio is an opt-in installation-scoped operation family. Slack is the v1
transport. The Radio Hub container owns the provider credentials, outbound
Socket Mode/Web API connections, project-channel routes, and bounded delivery
state. `spacesuit launch` registers an enabled project's private environment
session with that Hub; the native launcher does not remain running as a Radio
relay.

| Command | Scope | Effect |
| --- | --- | --- |
| `spacesuit radio ensure [--image IMAGE]` | Installation | Ensure the installation-scoped Hub container is running without enabling provider processing. |
| `spacesuit radio enable [--image IMAGE]` | Installation (reads current project configuration) | Ensure the Hub, resolve the configured literal, `env://`, or `op://` Slack tokens without prompting, install them in Hub-only secret storage, and enable Radio. |
| `spacesuit radio status [--format human\|json]` | Installation | Report whether the Hub is absent, starting, unhealthy, or healthy; a healthy Hub reports its ready/enabled/panic state and bounded provider, project, environment, thread, attachment, and outbox counts. Human output is the default. |
| `spacesuit radio remote-lifecycle enable [--image IMAGE]` | Installation | Explicitly start the separate privileged Runtime Controller and wait for it to become healthy. The image override applies only to this invocation. |
| `spacesuit radio remote-lifecycle disable` | Installation | Remove the Runtime Controller workload and its engine-socket mount while leaving the unprivileged Hub and retained controller state unchanged. |
| `spacesuit radio remote-lifecycle status` | Installation | Report the Runtime Controller container's actual absent, starting, healthy, or unhealthy state. |
| `spacesuit radio register-provider --provider-registration-id ID [--provider-kind slack] --installation-id ID --tenant-id ID --application-id ID --owner-user-id ID [--credential-ref ID]` | Installation | Register one immutable Slack installation and owner against installed Hub credentials. `--provider-kind` defaults to `slack`; `--credential-ref` defaults to `slack-primary`. |
| `spacesuit radio register-project-channel --project-id ID --project-name NAME --registration-id ID --provider-registration-id ID --channel-id ID --authorized-principal USER_ID [--authorized-principal USER_ID...] [--default-environment-id ID] [--notifications off\|needs-attention\|needs-attention-and-completion]` | Installation | Register one immutable project channel, its owner-authored Mission Control display name, authorized Slack users, optional default running environment, and notification policy. The display name never participates in routing. |
| `spacesuit radio set-project-notifications --project-id ID --policy off\|needs-attention\|needs-attention-and-completion` | Installation | Change one registered project's notification policy; project registration defaults to notifications for attention and completion. |
| `spacesuit radio detach-project-channel --project-id ID` | Installation | Detach a project channel only when it has no retained environment or thread attachments. |
| `spacesuit radio stop` | Installation | Stop the Hub workload while retaining registered routes and secrets. |
| `spacesuit radio disable` | Installation | Disable provider processing while retaining the Hub and its state. |
| `spacesuit radio panic` | Installation | Disable and panic-lock Radio until a local `enable`. |

Docker remote lifecycle is opt-in and independent of ordinary Radio thread control.
Only the local `remote-lifecycle enable` command activates the Compose profile
that mounts runtime-engine authority. Disabling it removes that controller and
its engine-socket mount; it does not stop the Hub or running project
environments.

There is no per-thread pair/bind step. After provider and project-channel
registration, `spacesuit launch` registers the running environment and makes a
primary environment the project default. An authorized top-level message in
the registered channel is durably attached to a new Codex thread; replies route
to that exact thread automatically. Slack events and agent processes cannot
invoke the installation administration commands.

Radio and official Codex clients attach to and continue the same app-server
thread without copying a transcript or creating a new Codex session. Spacesuit
does not require a prior disconnect and does not reject an attachment because a
client, turn, or app-server request is already active. The Radio fence rejects
overlapping or stale Radio mutations but does not exclude official clients.
Upstream may keep both connections or cleanly displace an earlier client, which
can later reconnect to the exact thread. Simultaneous presence is not
guaranteed.

### Native Radio Fresh worker

| Command | Effect |
| --- | --- |
| `spacesuit radio fresh register --project PATH --template-id ID [--max-environments N] [--max-running-environments N]` | Register a configured project/repository template with the native host worker. Defaults are eight total and four running environments per project; installation limits also apply. |
| `spacesuit radio fresh enable` | Run the foreground native worker for registered Fresh and confirmed Delete requests until interrupted. |
| `spacesuit radio fresh disable` | Revoke admission of new native Fresh/Delete operations without stopping existing environments. An already claimed operation may require reconciliation. |
| `spacesuit radio fresh status` | Report the locally registered template count and generation, or that the host is unregistered. This is not proof that the worker is running. |

This is the optional native Docker path retained for strong/default-deny
networking, not another Hub daemon switch. Ordinary default-allow
Controller-owned launching does not require it. It requires a remote repository,
enabled Radio, and no private Docker engine. Enable remote lifecycle, register
the template, and keep `radio fresh enable` running for native Fresh/Delete
operations. Re-register after changing the project directory, template, or
quota, then restart the worker. Quotas must be positive and the running limit
cannot exceed the total. These four commands have no `--format` option. See
[Fresh work in Slack](../guides/radio-and-slack.md).

## Destructive confirmation and authorization

Every `remove` form computes an exact ownership-proven preview before mutation.
Human apply shows it before confirmation; JSON apply writes it to stderr before
mutation and embeds the same preview in one closed result payload. `--dry-run`
performs zero mutation. Environment,
Hub, and Controller removal require interactive confirmation or `-y`/`--yes`.
Interactive `remove all` requires the exact typed phrase `remove all`; `--yes`
is the explicit noninteractive acknowledgement. Removal has no public
authorization-token ceremony.

`reset`, `recreate`, `recover apply`, and `gc apply` retain authorization bound
to the exact operation, scope, accepted plan where applicable, and current
candidate set. A request without its required confirmation or authorization
performs zero mutation. Authorization for another operation or a changed
candidate set cannot be replayed.

## Output and color

Human output is the terminal default. Contract v1 selects machine output with:

```text
spacesuit status --format json
spacesuit logs --format jsonl
```

`--format json` emits one versioned result. `--format jsonl` emits ordered
versioned envelopes. Machine stdout is payload-only; progress and diagnostics
use stderr unless selected as typed events. Machine modes force color off.
Human color is also disabled by `--no-color`, by any present `NO_COLOR`
variable (including an empty value), or independently for a redirected stream.

Stable typed errors distinguish configuration, prerequisite, policy, backend,
Codex, timeout, cancellation, destructive refusal, and internal failures. See
[machine output](machine-output.md).

## Scope and environment variables

Every request normalizes to one closed global, project, or environment scope.
The `launch`, `codex`, and `exec` commands discover the nearest ancestor
containing `.devcontainer/spacesuit.yaml` when `--project` is omitted. An
explicit `--project <path>` selects that exact initialized project root.
Initialization uses `--project <path>` as its target root. Removal instead uses
`--project <registered-name>` to select existing state. Environment identities
come from Spacesuit records, and omitted sessions normalize to literal
`default`. Conflicting scopes are rejected rather than resolved by precedence.

Host environment variables do not grant capabilities or enter the environment
implicitly. A named host variable can supply a secret only through an explicit
configured secret source, and its value never appears in argv, plans, logs,
diagnostics, exports, or evidence.

See [configuration](configuration.md),
[doctor and diagnostics](../operations/doctor-and-diagnostics.md), and
[cleanup](../operations/cleanup.md).
