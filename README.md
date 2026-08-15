<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/spacesuit-mark-dark.svg">
    <img src="docs/assets/spacesuit-mark.svg" width="360" alt="">
  </picture>
</p>

<h1 align="center">Spacesuit</h1>

<p align="center">
  <strong>The fully equipped, policy-controlled development environment for coding agents.</strong>
</p>

<p align="center">
  <strong>Everything your agent needs. Exactly the access you allow.</strong>
</p>

<p align="center">
  Spacesuit puts you in Mission Control. Give Codex a complete,
  project-defined Linux workstation, decide what can cross its boundary, and
  direct the work through the official Codex experience or through Radio in
  Slack—wherever you are.
</p>

<p align="center">
  <a href="docs/getting-started/first-project.md">Get started</a>
  &middot;
  <a href="docs/concepts/how-it-works.md">How it works</a>
  &middot;
  <a href="docs/concepts/mission-control.md">Mission Control</a>
  &middot;
  <a href="docs/guides/radio-and-slack.md">Radio</a>
  &middot;
  <a href="docs/security/model.md">Security</a>
  &middot;
  <a href="docs/README.md">Documentation</a>
</p>

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="docs/assets/spacesuit-hero-vertical.svg">
    <img src="docs/assets/spacesuit-hero.svg" width="1280" alt="Spacesuit gives Codex a fully equipped managed development environment inside an explicit authority boundary, with the owner directing work locally or through Radio in Slack">
  </picture>
</div>

## Spacesuit in 30 seconds

Spacesuit gives each project a complete development workstation: managed Git
state, toolchains, language servers, debuggers, browsers, databases, services,
caches, credentials, instructions, skills, and MCP servers. The workstation is
reproducible and durable, while the authority outside it is explicit.

The official native Codex interface stays upstream. Its exact matching harness
and every model-launched tool run inside the selected environment. VS Code can
attach to the same `/workspace`, processes, services, and Git state through the
standard Dev Containers workflow.

When you leave your desk, **Radio** carries prompts, progress, results,
attachments, steering, and interruption through Slack. The connection is
outbound from your machine to Slack: no public listener, VPN, Spacesuit cloud
service, or custom client is required.

## You are Mission Control

The agent does the work; you define the mission and the limits. Spacesuit keeps
four responsibilities with the owner:

- **Equip it.** Choose the exact source, image, tools, services, state, and
  development targets the work needs.
- **Authorize it.** Grant host inputs, credentials, routes, ports, engines,
  devices, and external identities through one typed configuration tree.
- **Direct it.** Work in the official Codex TUI, alongside it in VS Code, or
  from Slack through Radio. Observe, follow up, steer, interrupt, or stop.
- **Verify it.** Inspect the requested and effective authority, realized
  resources, health, ownership, and recovery evidence.

Mission Control is the complete owner experience, not a server or a second
agent UI. Radio is its optional communication medium. Radio can direct work
inside the already accepted environment boundary; it cannot remotely grant
new authority, change configuration, approve escalation, or select and mutate
environment lifecycle.

## How it works

1. **Describe the workstation and its authority.** `spacesuit.yaml` defines the
   managed workspace, toolchain, services, durable state, interfaces, and every
   permitted connection beyond the environment.
2. **Compile and verify one plan.** The native controller resolves that
   configuration into a typed, redacted plan, creates only supported resources,
   and tests claimed allow and deny paths before releasing sensitive inputs.
3. **Choose the right control surface.** Open the official native Codex TUI,
   attach VS Code, run a bounded headless job, or continue the same Codex thread
   through Radio. Every path uses the same environment and outer policy.

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="docs/assets/spacesuit-architecture-vertical.svg">
    <img src="docs/assets/spacesuit-architecture.svg" width="1280" alt="Spacesuit architecture: official Codex, VS Code, and optional Slack Radio converge on one managed environment, while the native controller compiles spacesuit.yaml into a verified plan enforced by the selected runtime and explicit resource adapters">
  </picture>
</div>

Spacesuit manages the environment and its outer authority boundary. It does not
replace the Codex TUI, implement the Codex application protocol or model API,
or fall back to running agent tools on the host. Native and environment-side
Codex releases must be an exact validated pair; Radio uses a verified official
Codex SDK inside the environment.

## What you can build with it

| Outcome | What Spacesuit provides |
| --- | --- |
| A serious agent workstation | Custom images or reproducible builds, tools, hooks, services, health checks, browsers, debuggers, caches, and persistent state |
| Managed project state | Remote or local-only Git workspaces that remain independent from the host checkout and survive compute replacement |
| Explicit outside access | Typed, reviewable grants for files, credentials, DNS, egress, ingress, engines, devices, privilege, and Kubernetes identity |
| Human and agent collaboration | Official native Codex plus standard VS Code Dev Container attachment to the same files, processes, services, and Git state |
| Real container development | Deliberate host-engine or environment-private-engine access, image builds, isolated registries, and Compose-style services |
| Governed external targets | Exact k3d and AKS development targets with explicit routes, identity, namespace, RBAC, ownership, and cleanup |
| Parallel and automated work | Headless Codex, independent environment revisions, bounded concurrency, cancellation, and reusable worker pools |
| Anywhere communication | Slack-first Radio with threaded turns, attachments, native notifications, progress, results, steering, interruption, and named-job cancellation |
| Durable operations | Doctor, compatibility reporting, checkpoints, exports, recovery, updates, rollback, and ownership-proven cleanup |

## Supported platforms

| Native host | Local runtime | Managed environment |
| --- | --- | --- |
| macOS on Apple Silicon | OrbStack or Docker Desktop | Linux arm64 or amd64 when the image supports it |
| macOS on Intel | OrbStack or Docker Desktop | Linux amd64 |
| Windows 11 x64, native invocation | Docker Desktop Linux containers | Linux amd64 |

External k3d and AKS clusters are development targets reached from these local
environments; Spacesuit does not run its own environment inside Kubernetes.
Radio uses the official Slack clients on iPhone, iPad, macOS, and Windows,
while the trusted Spacesuit Radio service runs on the supported host.

See the exact [platform matrix](docs/reference/platform-matrix.md).

## Quick start

Install the signed native Spacesuit artifact from a configured, verified
release channel and one supported local runtime. Follow the platform setup for
[macOS](docs/getting-started/macos.md) or
[Windows 11](docs/getting-started/windows.md), including signature and
checksum verification.

Initialize a project, inspect the host, review the effective policy, and open
the official Codex experience:

```console
cd path/to/project
spacesuit doctor inspect
spacesuit init
spacesuit policy
spacesuit
```

Bare `spacesuit` is exactly equivalent to `spacesuit open`: it resolves,
creates or reuses the selected environment, verifies the Codex pair and
boundary, and launches the unmodified official Codex TUI. `spacesuit init`
only previews and writes its minimal project contract; it does not start an
environment or access credentials.

Authority stays in the project contract. This focused excerpt enables Radio
while explicitly denying host-engine access:

```yaml
# Schema 1 excerpt: $defs/CapabilitiesTree
capabilities:
  enabled: true
  engines:
    enabled: false
    host:
      access: deny
  radio:
    enabled: true
```

The [first-project journey](docs/getting-started/first-project.md) contains a
complete schema-valid configuration and the editor workflow.

### Put Radio on the air

<div align="center">
  <picture>
    <source media="(max-width: 800px)" srcset="docs/assets/spacesuit-radio-vertical.svg">
    <img src="docs/assets/spacesuit-radio.svg" width="1200" alt="Spacesuit Radio topology: the trusted host opens outbound WSS and HTTPS connections to Slack cloud, which carries messages to ordinary Slack clients; a narrow official Codex SDK driver connects the host Radio controller to the bound project environment">
  </picture>
</div>

1. Create a workspace-local Slack app from the supplied
   [Spacesuit Radio manifest](docs/examples/slack-app-manifest.yaml), enable
   Socket Mode, install it in your workspace, and invite it to one private,
   non-Slack-Connect project channel.
2. Store the app-level and bot tokens through host credential handles. Tokens
   never enter the environment or `spacesuit.yaml`.
3. Enable and start Radio locally, create a one-use pairing challenge, post it
   in the private channel, confirm the observed immutable Slack identity
   locally, and bind the bot-created thread to the selected environment.
4. Send an ordinary message in that thread to start or resume a Codex turn.
   Slack delivers the reply and its native notification on your other devices.

The complete [Radio and Slack guide](docs/guides/radio-and-slack.md) defines
the exact setup, commands, thread grammar, attachments, offline behavior, and
privacy boundary.

## One workflow, end to end

Start a feature in its own managed revision. Ask Codex to run the application
and database, reproduce a failure in a browser, inspect logs, change the code,
and run the real test suite. Attach VS Code to the same `/workspace` to inspect
the changes, use the language server, or stop at a breakpoint. If the project
needs images or a deployment rehearsal, grant a private engine and registry or
one exact external k3d or AKS target—without granting either implicitly.

Leave the desk and continue in the bound Slack thread. Radio posts a receipt,
coalesced progress, and the final result; you can follow up, steer the active
turn, interrupt it, or cancel a named queued job. Return later and inspect the
same Git state and operation receipts. Stop or replace compute without losing
durable work, then checkpoint, export, or remove only the scopes you select.

## Security model and limits

Codex has broad freedom inside its development environment. Controls that must
resist repository content or model-launched processes are enforced by trusted
components outside that environment and verified before sensitive material is
delivered. If a requested denial cannot be represented, enforced, and tested
on the selected backend, Spacesuit refuses to admit the workload.

Spacesuit limits undeclared access; it does not claim VM-grade isolation, host
compromise protection, hostile multi-tenant security, deterministic model
obedience, or data-loss prevention. A deliberately granted host path,
credential, route, engine, device, port, or external identity carries its real
authority.

Radio adds Slack as a trusted provider boundary. Slack receives the plaintext
messages, files, results, and associated metadata sent through Radio; v1 Slack
Radio is not end-to-end encrypted. The host must be awake, online, and running
Radio to execute or steer work. Provider outages, retention, rate limits, and
notification settings remain Slack behavior.

Read the [security model](docs/security/model.md), [authority guarantees](docs/security/authority-guarantees.md),
and [known limitations](docs/security/limitations.md).

## Documentation

- **Start:** [macOS](docs/getting-started/macos.md),
  [Windows](docs/getting-started/windows.md), and
  [your first project](docs/getting-started/first-project.md)
- **Understand:** [Mission Control](docs/concepts/mission-control.md),
  [how it works](docs/concepts/how-it-works.md),
  [the Codex boundary](docs/concepts/codex-boundary.md),
  [capabilities and authority](docs/concepts/capabilities-and-authority.md),
  [environments and state](docs/concepts/environments-and-state.md), and
  [Radio](docs/concepts/radio.md)
- **Configure:** [project configuration](docs/reference/configuration.md),
  [custom environments](docs/guides/custom-environment.md),
  [workspaces](docs/guides/workspaces.md),
  [authentication and Git](docs/guides/auth-and-git.md), and
  [files, environment, and skills](docs/guides/files-environment-and-skills.md)
- **Connect:** [Radio and Slack](docs/guides/radio-and-slack.md),
  [host integration](docs/guides/host-integration.md),
  [network control](docs/guides/network-control.md), and
  [external Kubernetes targets](docs/guides/kubernetes-targets.md)
- **Operate:** [CLI reference](docs/reference/cli.md),
  [diagnostics](docs/operations/doctor-and-diagnostics.md),
  [recovery](docs/operations/recovery.md), and
  [cleanup](docs/operations/cleanup.md)
- **Project:** [contribution guide](docs/project/contributing.md),
  [release evidence](docs/project/release-evidence.md), and
  [responsible disclosure](docs/security/reporting.md)

Browse the complete [documentation index](docs/README.md).

## License

Spacesuit is licensed under the [Apache License 2.0](LICENSE).
