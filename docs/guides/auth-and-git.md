# Authentication, secrets, and Git

Spacesuit admits only identity material named in
`.devcontainer/spacesuit.yaml`. It does not copy the host home directory,
inherit the complete host environment, or expose an ambient credential store.
Authentication and reachability are separate: a credential never creates its
network route.

Token settings accept a literal, `env://NAME`, `${NAME}`, or `op://`
whole-value reference. Environment or 1Password references are recommended.
Resolved values never enter canonical configuration, plans, command output,
logs, diagnostics, or generated project files.

## Codex authentication

Use the official host Codex authentication file:

```yaml
authentication:
  codex: host
```

Or select one explicit host file:

```yaml
authentication:
  codex:
    file: ~/.codex/auth.json
```

Selected Codex authentication defaults to a live read-write mount at
`/home/<runtime-user>/.codex/auth.json`. The rest of the Codex home is independent.
Host and container writes share that selected file. Its source must remain
accessible to the Docker engine; running the native CLI is not required.

To use a one-way snapshot instead:

```yaml
authentication:
  codex:
    file: ~/.codex/auth.json
    mode: copy
```

`mode: live` selects the default explicitly. Copy mode captures a stable,
non-empty file and writes it atomically with private permissions. Container
changes do not write back to the host, and later host changes are not streamed
into running environments. Use `spacesuit auth refresh` for the selected
environment. Live refresh checks the applied binding; replacing a source file
may require reconfiguration to bind the replacement inode, depending on the
Docker host. Publishing a changed mode alone does not remount running compute.

Credential bytes never appear in command output or receipts. No AWS/AKS-specific
synchronization or Kubernetes shared-volume management is part of this feature.

Codex keyring-only or ephemeral authentication has no file to project. Select
the upstream file store or name an explicit official auth file when this
projection is required.

## Git workspace authentication

A remote workspace names its credential-free URL and starting ref directly:

```yaml
workspace:
  mode: remote
  repository:
    url: https://github.com/example/api.git
    ref: branch:main
    shallow: true
    depth: 1
    submodules: false
    lfs: false

authentication:
  hosts:
    github.com:
      token: ${GIT_TOKEN}
      github_token: ${GH_TOKEN}
```

The host name selects the matching credential. Spacesuit resolves the ref to
one exact commit before publishing the managed workspace. HTTPS credentials
are delivered through the Git credential channel rather than embedded in a
URL, argv, repository file, or log. `github_token` also supplies `GH_TOKEN`
inside the environment for the GitHub CLI.

For SSH, name one private key and its matching `known_hosts` file:

```yaml
workspace:
  mode: remote
  repository:
    url: git@github.com:example/api.git
    ref: branch:main

authentication:
  hosts:
    github.com:
      private_key_file: ~/.ssh/id_ed25519
      known_hosts_file: ~/.ssh/known_hosts
```

The two files must share one directory and the host-key file must be named
`known_hosts`. Acquisition uses only that key, disables agent and interactive
fallback, requires host-key verification, and removes its private temporary
material. The selected pair is also projected read-only to the environment;
it does not grant another host or repository.

Exact-ref Git skill sources use `authentication_host` to select the same host
record:

```yaml
skills:
  sources:
    - url: https://github.com/example/team-skills.git
      ref: tag:v1.2.3
      authentication_host: github.com
```

## Runtime environment secrets

Use an interpolated value when the target program expects an environment
variable:

```yaml
environment:
  values:
    API_TOKEN: ${API_TOKEN}
  contents:
    - source: ~/.config/example/license
      variable: EXAMPLE_LICENSE
```

`values` accepts literal scalars or whole-value references. `contents` reads
one explicit host file and exports its contents under the named variable.
`environment.include` reads explicit dotenv files; `environment.inherit`
controls bounded ambient inheritance and exclusions.

Use `seed.files` when a tool requires a file rather than an environment
variable. Seed targets and permissions are explicit, collision-checked, and
one-way.

## Kubeconfig

The optional top-level `kubeconfig` block can copy one config file or the
complete `.kube` directory, select an existing context, and rewrite only
loopback API-server addresses for container-to-host access. Spacesuit does not
create Kubernetes or invent cluster credentials. See [Kubernetes development
from Spacesuit](kubernetes-targets.md).

## Refresh and revocation

Launch and explicit synchronization re-resolve only the inputs already named
by the accepted project configuration and replace complete targets atomically.
A refresh cannot add a source, target, consumer, route, or capability.

Removing a credential closes new work until the old projection is withdrawn
and realized state is inspected. Revoke already-issued external tokens through
their issuing service as well.

Radio's Slack tokens use the same literal or interpolated setting forms but are
installed in Hub-only secret storage by `spacesuit radio enable`. See
[Radio and Slack](radio-and-slack.md).

See [network control](network-control.md),
[configuration](../reference/configuration.md), and
[state and files](../reference/state-and-files.md).
