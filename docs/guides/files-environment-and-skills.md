# Files, environment, instructions, skills, and MCP

Spacesuit gives Codex the project image, workspace, and only the host inputs
selected in `.devcontainer/spacesuit.yaml`. An instruction cannot grant a host
file, credential, route, device, privilege, or engine that the project did not
configure.

## Development tools

Install stable operating-system packages and large toolchains in
`.devcontainer/Dockerfile`. Use the repository's normal package manifests and
lockfiles for dependencies that change with the source tree. Codex runs all
checks inside the project container; a same-named host executable is never a
fallback.

Installing a container client does not grant a host or private engine.
Installing a cloud or Kubernetes client does not grant identity, kubeconfig,
or network access. Those are separate project settings.

## Personal Codex instructions

Spacesuit copies your local Codex `AGENTS.md` and `AGENTS.override.md` into the
environment's Codex home by default. It uses `CODEX_HOME` when set to a non-empty
value, otherwise your native home directory's `.codex` folder. Only those two
files are selected; adjacent configuration, credentials, and history are not
included by this setting.

Upstream Codex loads a non-empty personal override in preference to personal
`AGENTS.md`, then layers repository and nested instructions. Spacesuit preserves
the original filenames and bytes and leaves repository instruction files alone.
Missing files are a normal no-op, and empty files retain Codex's usual behavior.

To opt out in `.devcontainer/spacesuit.yaml`:

```yaml
agents:
  codex:
    personal_instructions: false
```

A local launch or managed reconnect captures changes and deletions, including
when the environment uses a remote Controller. Start a new Codex session to load
the refreshed guidance; existing sessions retain their instruction context.
Disabling propagation removes unchanged copies previously managed by Spacesuit.
Conflicting, modified, linked, or otherwise unsafe targets are preserved and
reported as errors. Copied files use mode `0600`; this setting does not sync
environment edits back to your host.

## Project instructions

Repository files already under `/workspace` follow the official Codex
instruction-discovery rules. `instructions.files` can additionally project
selected project files and ensures the configured project instruction is
referenced first from `AGENTS.md`:

```yaml
instructions:
  files:
    - source: .devcontainer/SPACESUIT_PROJECT.md
      target: SPACESUIT_PROJECT.md
      precedence: 0
    - source: AGENTS.md
      target: AGENTS.md
      precedence: 1
```

Targets are normalized and collision-checked before publication.

## Skills

Skills can come from project folders, explicit host overlays, or an exact Git
ref:

```yaml
skills:
  project_folders: [.skills]
  host_overlay_folders: [~/.codex/skills]
  sources:
    - url: https://github.com/example/team-skills.git
      ref: tag:v1.2.3
      collections: [rust]
      include: [rust/**]
      authentication_host: github.com
```

Git sources resolve to one exact commit before publication. Host overlays and
Git authentication are explicit; imported content cannot choose another host
path, credential, target, or network route. Skill scripts execute with the
ordinary authority of the project container.

A conventional project layout remains simple:

```text
/workspace/
  AGENTS.md
  .codex/
    skills/
      review/
        SKILL.md
        references/
        scripts/
```

## Environment values, files, and mounts

- `environment.values`, `environment.json`, `environment.include`, and
  `environment.contents` produce explicit environment variables.
- `seed.files` copies bounded inputs; `seed.generate` creates declared
  non-secret content.
- `mounts.read_only` and `mounts.read_write` grant distinct live host-path
  access.

Secret references are resolved only for their declared consumer and never
written back to project configuration, plans, logs, or diagnostics. Missing,
overlapping, unstable, or unsafe sources fail closed.

## MCP servers

Configure upstream Codex MCP settings under `agents.codex.configuration`. A local MCP
server must already exist in the project image. An external server also needs
its exact egress and credential configuration; a host-local server needs an
explicit host-service route. Spacesuit does not import ambient host MCP
servers or expose a general localhost bridge.

## Diagnose a missing input

Use `spacesuit status --format json` for current environment state and
`spacesuit policy` for requested, effective, realized, and verified authority.
`spacesuit logs` reports bounded lifecycle events without copying host content
as a fallback.

See [custom environments](custom-environment.md),
[authentication, secrets, and Git](auth-and-git.md), and
[capabilities and authority](../concepts/capabilities-and-authority.md).
