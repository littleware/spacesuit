# Authentication, secrets, and Git

Spacesuit admits only the identity material named by `spacesuit.yaml`. It does
not copy the host home directory, inherit the host environment, or expose an
ambient credential store. Authentication and reachability are separate:
projecting a credential never creates the network route needed to use it.

Secret bytes stay outside authored configuration and the resolved plan. The
configuration names a typed source and a typed delivery target; the host
controller resolves the value only when the accepted plan permits delivery.

## Codex authentication

Codex authentication is a one-way projection for the official Codex app-server/runtime.
Use the official per-user Codex home, or name one explicit host auth file. The
target shape is fixed so the projection cannot be redirected to another
consumer.

For the pinned Codex `0.149.0` runtime, the upstream default credential-store
mode is `file`: `auth.json` under `CODEX_HOME`, or under the native user home's
`.codex` directory when `CODEX_HOME` is unset. Spacesuit follows that source
resolution and does not scrape an OS keyring. If the owner explicitly selects
Codex's `keyring`, `auto`, or `ephemeral` store and no official auth file
exists, the file projection is unavailable; select Codex's file store or name
an explicit official Codex auth file when this projection is required.

```yaml
# Schema 1 excerpt: $defs/CapabilitiesTree
capabilities:
  enabled: true
  credentials:
    enabled: true
    authentication:
      enabled: true
      items:
        - id: codex-owner
          source:
            kind: official-codex-home
          target:
            kind: codex-authentication-file
            consumer: official-codex
            permissions: "0600"
            direction: host-to-environment
  engines:
    enabled: false
    host:
      access: deny
```

Spacesuit snapshots a stable, non-empty source and sends its opaque bytes only
over the stdin pipe of a non-TTY exec into the proven primary environment. It
publishes the file atomically as `/home/<runtime-user>/.codex/auth.json` with
mode `0600`; the auth directory is mode `0700`. The source path and bytes never
appear in command arguments or receipts. Spacesuit does not interpret, merge,
refresh, or log the upstream credential. It only re-snapshots the configured
host source at its declared synchronization points. A missing or failed
replacement retains the previous complete projection when one exists;
environment changes never flow back to the host.

## Git workspace authentication

A remote workspace names one HTTPS or SSH URL and may reference one opaque
credential ID. The ID selects owner-configured host state; it is not a token,
private key, or credential-manager command.

```yaml
# Schema 1 excerpt: $defs/RemoteWorkspaceConfiguration
workspace:
  mode: remote
  repository:
    remote:
      kind: https
      url: https://github.com/acme/api.git
    credential:
      kind: credential
      id: github-acme-read
  ref:
    kind: branch
    value: main
  submodules: false
  lfs: false
```

Spacesuit resolves the selected ref to one exact commit before publishing the
managed workspace. Credentials are delivered only through the configured Git
adapter and never embedded in a URL, argv, generated repository file, or log.
An HTTPS credential does not become SSH-agent access, and an SSH credential
does not disable host-key verification. If another tool needs source-provider
API access, give that tool its own secret projection and route rather than
assuming Git authentication covers it.

Additional Git-backed instruction, skill, MCP, Codex-configuration, and file
sources use the context projection described in
[files, environment, and skills](files-environment-and-skills.md). Their URL is
credential-free; optional fetch authentication is a separate host-only opaque
reference.

## Runtime secrets

Supported sources are a typed host file, named host environment variable,
stdin binding, OS credential-store entry, configured-manager entry,
owner-local command registration, or typed generator. Supported targets are a
runtime secret file, runtime secret environment variable, runtime forward, or
provider secret store.

This example exposes a manager-backed value as a session environment binding:

```yaml
# Schema 1 excerpt: $defs/CapabilitiesTree
capabilities:
  enabled: true
  credentials:
    enabled: true
    secrets:
      enabled: true
      items:
        - id: package-token
          source:
            kind: configured-manager
            managerId: team-1password
            entryId: acme-package-read
          target:
            channel: runtime-secret-environment
            name: NPM_TOKEN
          lifetime: session
          refresh: session-start
  engines:
    enabled: false
    host:
      access: deny
```

`configured-manager` is the generic adapter for systems such as 1Password; the
provider and entry must already be configured by the owner. Literal plaintext
values are not a supported source.

An owner may also register a command-backed source outside the project. The
project refers only to that registration:

```yaml
# Schema 1 excerpt: $defs/SecretProjection
id: short-lived-cloud-token
source:
  kind: command
  ownerCommandId: cloud-token-read
  executionBoundary: host-controller-only
  commandAuthority: owner-configured-host-only
  consent: required-at-plan-acceptance
  timeoutMilliseconds: 5000
  stdoutMaxBytes: 16384
  stdoutPolicy: bounded-secret-value-only
  stdoutTransform: none
  stderrPolicy: discard-without-capture
  exitPolicy: zero-only
  invocationLifecycle: refreshable
target:
  channel: runtime-secret-file
  path:
    base: absolute
    path: /run/secrets/cloud-token
  permissions: "0400"
lifetime: refreshable
refresh: explicit
```

The accepted plan must capture explicit owner consent and the registered typed
argv before the command can run. The host controller invokes that argv
directly, never through a shell, enforces the timeout and stdout byte bound,
accepts only exit code zero, and discards stderr without capture. It never logs
argv or output. Repository content cannot define the command or provide
consent. A `one-time` command source is instead restricted to
`lifetime: operation` and `refresh: never`.

## Kubernetes identity

Kubernetes context projection belongs to
`capabilities.kubernetesIdentity`, not the general credentials subtree. It
declares the complete external target: one controller context, constrained
referenced roots, credential mechanism, exact environment target, server and
cluster identity, namespace, version range, selected environment tools,
refresh behavior, a closed namespace Role/quota/limit/network boundary, and
any AKS-specific access path. The source identity is never the project
identity: after verification the project receives only a short-lived token for
the controller-created service account. See [external Kubernetes targets](kubernetes-targets.md).

## Refresh and revocation

```console
spacesuit auth status
spacesuit auth refresh
```

`spacesuit auth status` is plan-free at global, project, or environment scope
and reports safe source and publication facts without values. `spacesuit auth
refresh` is environment-scoped, requires that environment's accepted plan
fingerprint, and atomically replaces only eligible configured authentication
projections. It cannot add a projection absent from that plan or change a
source, target, consumer, or capability.

Removing a grant closes new work and attachment until the old projection is
withdrawn and the realized environment is inspected. Revoking the host source
does not necessarily revoke tokens already issued by an external service, so
use that service's revocation controls as well.

Radio's Slack app credentials are different: `spacesuit.yaml` contains the two
token settings as literals or recommended `env://`/`op://` references;
`spacesuit radio enable` resolves them without prompting and stores the values
under native OS credential handles. They are redacted before plan compilation,
and Slack pairing data remains host-local. See
[Radio and Slack](radio-and-slack.md).

See [network control](network-control.md),
[configuration](../reference/configuration.md), and
[state and files](../reference/state-and-files.md).
