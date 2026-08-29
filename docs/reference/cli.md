# Command-line reference

This page documents the Spacesuit host-control contract `1.0.0`. `spacesuit`
is a native host controller: it resolves and verifies an environment, then
uses the official Codex client and environment-side app-server. It does not
replace the Codex terminal interface or provide a generic host-side agent
runner.

Commands are parsed as argument arrays without shell interpolation. Typed
`launch` and `connect` overrides are owner-authored authority for that
invocation and are validated exactly like
`.devcontainer/spacesuit.yaml`. Other commands, selectors, environment
variables, and output options cannot add authority.

## Front door

```text
spacesuit
spacesuit connect
```

Inside an initialized project, bare `spacesuit` is exactly the same operation
as `spacesuit connect`: both discover the same project, create or reuse the
same environment, and open the installed official native Codex CLI through the
same verified path.

```text
spacesuit init
```

`init` previews and atomically creates exactly the project settings, Compose
service, customization Dockerfile, Docker ignore, Dev Containers adapter, and local
gitignore under `.devcontainer/`. It refuses every existing or conflicting
target. It does not compile a plan, contact Docker, create an environment, read
credentials, or start Codex.

## Environment and Codex operations

| Command | Purpose |
| --- | --- |
| `spacesuit launch` | Create or reuse the environment and start its image-owned Codex app-server without attaching a native client. |
| `spacesuit connect` | Launch when needed and attach the installed official native Codex TUI. Bare `spacesuit` is identical. |
| `spacesuit codex (--prompt TEXT \| --prompt-file FILE \| --stdin) -- [Codex exec options]` | Invoke official headless Codex with exactly one prompt source and preserve unrelated options as literal arguments. |
| `spacesuit exec -- PROGRAM [ARG...]` | Run one argument vector inside the selected environment; no shell is implied. |
| `spacesuit stop` | Stop selected compute while retaining state according to its declared disposition. |

For a restricted local start, the controller creates one persistent primary
container behind closed admission. It runs and removes a short-lived setup
instance of the already-selected project image before releasing project
execution or credentials. One bounded per-project native controller process
keeps admission, policy DNS, pass-through routing, and the authenticated Remote
tunnel alive. A required provider cell that cannot prove this sequence fails.

The Windows setup executable adds only Spacesuit's own `bin` directory to the
current-user PATH; it never edits the machine PATH. Spacesuit does not replace
the official native Codex installation or maintain a second native-client
cache. Interactive use is `spacesuit connect`; headless use selects one
Spacesuit prompt source and passes unrelated official `codex exec` options
after `--`.

`exec` receives only the workspace, project image, projections, credentials,
and capabilities in the accepted plan. Model-generated commands never enter a
host runner.

## Read-only views

| Command | Purpose |
| --- | --- |
| `spacesuit --version` | Report product/build identity and supported configuration, state, journal, machine-output, and host-control schema versions without project or backend access. |
| `spacesuit list` | List known records at global or project scope. |
| `spacesuit status` | Return the selected environment's typed compatibility and lifecycle view. |
| `spacesuit policy` | Render the redacted requested, effective, realized, verified, and residual authority view for a project or environment. |
| `spacesuit logs` | Read a bounded number of controller and lifecycle records. |
| `spacesuit auth status` | Report configured authentication-source and projection availability without values. |
| `spacesuit doctor inspect` | Inspect local operations stores and selected recorded compatibility without mutation. |

Read-only operations do not start a runtime to improve the result. Missing
required facts remain null or unverified; stale receipts are never presented
as current success.

`policy` performs the fresh read-only Docker inspection needed for realized
authority. `status` and `doctor inspect` report typed stored compatibility and
leave unavailable facts `unverified`. Raw host-engine access is expanded
authority and voids verified policy containment.

## Synchronization, state, and recovery

| Command | Purpose |
| --- | --- |
| `spacesuit sync` | Refresh only eligible configured projections for the selected environment and publish them atomically. |
| `spacesuit auth refresh` | Refresh configured authentication projections for the selected environment. |
| `spacesuit export --destination <new-archive.tar>` | Stream the proven-owned workspace to one create-new local tar archive and emit its typed digest receipt. |
| `spacesuit recover inspect` | Compare the host journal, immutable receipts, and fresh provider inspection and return supported recovery actions. |
| `spacesuit recover apply` | Apply one exact recovery action from the current inspection result. |
| `spacesuit reset` | Remove explicitly selected resettable scopes while retaining the environment identity. |
| `spacesuit remove` | Remove the selected environment and only the authorized, proven-owned scopes. |
| `spacesuit recreate` | Recreate selected replaceable scopes after exact preview and authorization. |
| `spacesuit gc preview` | Inventory ownership-proven cleanup candidates without mutation. |
| `spacesuit gc apply` | Remove only the authorized candidates that still pass ownership and liveness checks. |

`sync` refreshes the generated project projection. A configured workspace has
one optional ref, resolved to an exact commit when the workspace is acquired.

`export` never overwrites a destination. It reinspects immutable workspace
ownership immediately before streaming and records the archive digest in the
operation journal and receipt.

`stop` is not `remove`. Durable workspace, Codex-session, service, engine,
controller-journal, and Radio state remain separate from replaceable
compute and caches.

## Headless work

Headless Codex runs in the foreground of the invoking process and returns one
bounded terminal result. It uses the same accepted environment and image-owned
official runtime as interactive use. JSON/JSONL output, timeouts, signals,
final results, and backpressure remain typed and bounded. V1 has no separate
durable asynchronous run registry or `follow`, `wait`, or `cancel` command
family. Radio owns its own queued-job controls.

Reusable worker pools and their command family are deferred. Concurrent work
uses independent top-level environments.

## Kubernetes development

There is no Kubernetes-specific Spacesuit command family. Configure the
optional top-level `kubeconfig` seed when a container needs host cluster access;
the agent runs `k3d`, `kubectl`, and any other cluster commands directly.

## Updates

The host controller has no self-update command. Update through the package
manager that installed Spacesuit, or run `install` from a newer verified native
package. Roll back by installing an older verified package through the same
channel. Launch and connect never update the native installation. An opted-in
`agents.codex.auto_update` policy checks for a newer verified official
standalone Codex release inside the environment before a Spacesuit-managed
connection; it does not refresh the selected image. See
[update and rollback](../operations/update-and-rollback.md).

## Radio

Radio is an opt-in local operation family. Slack is the v1 transport, using an
owner-created Slack app, outbound Socket Mode/Web API connections, and an
official Codex app-server inside the selected environment. The native Rust
controller drives app-server standard input and output over backend exec/attach
when Remote is off, so Radio requires no app-server listener. When official
Codex Remote is enabled, a controller-owned authenticated backend raw tunnel
exposes its WebSocket only on host loopback as a separate protected transport,
with no container port publication or general forwarding path.

| Command | Scope | Effect |
| --- | --- | --- |
| `spacesuit radio enable [--start-at-login]` | Global (reads current configuration) | Resolve its literal, `env://`, or `op://` Slack token settings without prompting, store them under the declared host OS-credential handles, record the fixed plaintext disclosure, and optionally install a no-elevation current-user login entry. |
| `spacesuit radio start` | Global | Start the user-scoped connector and establish a healthy outbound provider connection. |
| `spacesuit radio pair-begin` | Global | Create a cryptographically random, one-use 12-character challenge that expires after five minutes. |
| `spacesuit radio pair-confirm` | Global | Locally review and atomically confirm the one immutable Slack installation, owner, and private non-Connect channel candidate. |
| `spacesuit radio bind` | Environment | Bind a new bot-authored Slack thread to one project, environment, accepted plan, canonical app-server thread, and fenced controller lease. |
| `spacesuit radio status` | Global | Show redacted connector, pairing, binding, app-server transport and server-request capability, active controller generation, queue, spool, environment, and reconciliation health. |
| `spacesuit radio unbind` | Environment | Remove one exact binding without altering environment authority. |
| `spacesuit radio stop` | Global | Stop the connector without deleting retained Radio state. |
| `spacesuit radio disable` | Global | Disable dispatch while retaining owned state and its OS-stored content key. |
| `spacesuit radio panic` | Global | Close provider routes, reject queued dispatch, cancel Radio-owned work where safe, and require local re-enable. |
| `spacesuit radio uninstall preview` | Global | Without mutation, inventory the exact credentials, login entry, and proven-owned Radio files and issue an authorization bound to that inventory. |
| `spacesuit radio uninstall apply --authorization <id>` | Global | If the service is stopped and the preview is unchanged, remove login autostart, revoke credentials, destroy the content key, and remove only the revalidated files. |

Only `bind` consumes an accepted environment-plan fingerprint; `bind` and
`unbind` are the only environment-scoped Radio actions. Only `uninstall`
requires destructive authorization. Slack events and agent processes cannot
invoke this lifecycle surface.

Radio and official Codex Remote continue the same app-server thread. Handoff is
a controller state transition, not transcript copying or a new Codex session.
The fenced lease serializes active turns, supported app-server questions and
inner approvals, steer, interrupt, and cancellation across both surfaces.
Handoff requires no active turn or pending app-server request.

## Destructive authorization

`remove`, `reset`, `recreate`, `recover apply`, `gc apply`, and
`radio uninstall apply` require authorization bound to the
exact operation, scope, accepted plan where applicable, and current candidate
set. A noninteractive request without that authorization returns a refusal and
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
Project discovery starts from exactly one
`.devcontainer/spacesuit.yaml`; environment
identities come from Spacesuit records. Conflicting scopes are rejected rather
than resolved by precedence.

Host environment variables do not grant capabilities or enter the environment
implicitly. A named host variable can supply a secret only through an explicit
configured secret source, and its value never appears in argv, plans, logs,
diagnostics, exports, or evidence.

See [configuration](configuration.md),
[doctor and diagnostics](../operations/doctor-and-diagnostics.md), and
[cleanup](../operations/cleanup.md).
