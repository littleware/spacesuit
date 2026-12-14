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

Spacesuit mounts the selected file read-only at
`/home/<runtime-user>/.codex/auth.json` by default. Switching accounts on the
Mac updates the source. The existing Runtime Controller checks environments in
turn. It compares the login and workspace visible at that path with the account
served by Codex. Activity in another project does not reset the check. Once
Codex is idle, a difference causes Spacesuit to restart only its app-server.
The container, SSH shells and other processes continue running. A Codex client
may need to reconnect. Rotating tokens for the same login and workspace leaves
the app-server running.

A direct file bind can keep the old file after Codex replaces it by rename.
To pick up account switches across replacements, enable the read-only grant for
the configured filename. This also trusts whoever can change that filename to
select its target through a symbolic link.

```yaml
authentication:
  codex:
    access: read-only
    follow_symlink: true
```

On Docker the Controller reopens the selected host filename and publishes a
complete credential into a private read-only directory visible to the project.
The auth grant includes only that file. A running environment created with the
old file bind needs one planned recreation to adopt the new mount. Subsequent
account switches preserve the container and its SSH shells.

Keep the source in a stable location such as the normal Codex home.
Docker must see the updated filename. On macOS with OrbStack, a bind from
the system temporary directory could keep reporting the old file after
replacement with a symlink. An unreadable update leaves the last complete
publication in place. Verify the serving account before starting work that
depends on a switch.

All environments following the same source pick up the switch. Each waits for
its own active Codex work to finish. A separate source gives an environment an
independent account. If you can reach the owning host over SSH, run
`codex login --device-auth` there as the user who owns the selected Codex file
and complete sign-in in a browser. The Slack `@Spacesuit /remote pair` command
handles remote pairing. The shared login remains under the host user's control.

On Kubernetes the Controller observes the selected cluster file. An explicit
`spacesuit project register --refresh-sources` imports an updated host login.

To permit writes back to this exact shared file, opt in explicitly.

```yaml
authentication:
  codex:
    mode: live
    access: read-write
```

For an independent snapshot, select copy mode:

```yaml
authentication:
  codex:
    file: ~/.codex/auth.json
    mode: copy
```

Copy mode captures a stable, non-empty source and publishes it atomically with
private permissions. Later host changes require an explicit authentication
refresh, and changes in the container do not flow back to the host. Credential
bytes cross only the private Controller input channel and never enter receipts
or command output.

Codex keyring-only or ephemeral authentication has no file to project. Select
the upstream file store or name an explicit official auth file when this
projection is required.

## GitHub CLI and connector

Git operations and GitHub tools authenticate separately.

| Task | Recommended tool | Authentication |
| --- | --- | --- |
| Clone, fetch or push a private repository | Git | SSH key or HTTPS credential |
| Work with issues, pull requests or reviews | Codex's GitHub connector, enabled by default | Connected GitHub login and repository access for the app |
| Run an operation the connector lacks or work in a CLI-only project | GitHub CLI (`gh`) | Separate CLI login or optional `GH_TOKEN` |

The connector needs no GitHub token in the environment. Using it does not
sign in Git or the GitHub CLI.

### Connect the right GitHub account

1. In the ChatGPT workspace used by Codex, open **Settings → Plugins →
   GitHub**. Connect the GitHub login that has access to the repository.
   If you use personal and work logins, use **Connect another account** when
   available. [Manage connected accounts](https://help.openai.com/en/articles/20001494-connecting-and-managing-app-accounts-in-chatgpt).
2. Open [GitHub's installation settings](https://github.com/apps/chatgpt-codex-connector/installations/select_target)
   while signed in with the intended login. Choose the repository **owner**.
   For an organization repository, choose the organization even if you
   already installed the app on your user account. Choose **Only select
   repositories**, select the repositories you need and request administrator
   approval if prompted.
3. In a fresh project session, ask Codex to use the GitHub connector with
   the intended login to report the state of a known private pull request.
   Include the full `OWNER/REPO` and PR number. Repeat for each owner you
   work with. A successful CLI lookup only verifies the CLI account.

The [project switch](../reference/configuration.md#github-access) controls
connector availability. It does not choose a GitHub login or grant access.
A private repository can return 404 even when both logins appear connected.
Check the login's repository permissions and the owner's installation for
that repository. Allow a few minutes for new grants to appear.
[Troubleshoot missing repositories](https://help.openai.com/en/articles/11145903-connecting-github-to-chatgpt).

### Use the GitHub CLI

For operations the connector does not support or projects that require a
specific CLI identity, the Spacesuit base image includes `gh`. Use
`gh auth login` inside the environment or supply
`authentication.hosts.github.com.github_token` explicitly. To keep the
connector out of this project's tool list, set
`agents.codex.github_connector: false` in `.devcontainer/spacesuit.yaml`.

Check the account and repository from an environment terminal. Replace
`OWNER/REPO` with the intended repository.

```console
gh api user --jq .login
gh repo view OWNER/REPO --json nameWithOwner
```

Use `gh pr view 42 --repo OWNER/REPO` to target a pull request independently
of the current checkout. Check the active account before writing. Spacesuit
does not switch identities or retry failed actions with other credentials.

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
      # Optional, only if gh also needs a token in the environment.
      # github_token: ${GH_TOKEN}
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
