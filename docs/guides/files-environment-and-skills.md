# Files, environment, instructions, skills, and MCP

Spacesuit gives Codex the project's real toolchain and selected context inside
the environment. Those inputs improve what work can happen inside the boundary;
they do not grant host files, credentials, routes, devices, privilege, or an
engine unless the matching capability is also accepted.

## Development tools

Put stable operating-system packages and large toolchains in the verified
environment image. Use hooks and replaceable caches for dependencies that
change with the repository. Every declared tool requirement has an identity,
kind, expected version, and an argv check that runs inside the environment.

```yaml
# Schema 1 excerpt: $defs/ToolRequirement[]
- id: node
  kind: runtime
  version: 24.x
  check: [node, --version]
- id: chromium
  kind: browser
  version: "140"
  check: [chromium, --version]
- id: terraform
  kind: infrastructure
  version: 1.12.x
  check: [terraform, version, -json]
```

A same-named host executable never satisfies a check. Missing binaries, wrong
versions, incompatible architectures, and missing shared libraries block
readiness instead of triggering a host fallback. Installing a container client
does not grant an engine; installing a cloud or Kubernetes client does not
grant identity or network access.

## Project and personal files

Files committed to the managed workspace arrive with the selected revision and
follow the official Codex discovery rules. Project instructions, local skills,
and project MCP configuration are ordinary repository content: they may direct
tools inside the environment, but they cannot change the accepted plan.

Host-selected input uses exactly one mechanism:

- copied input is an owned snapshot;
- generated input is controller-owned content;
- live input is a read-only view;
- environment input maps one named host value; and
- context input is a typed file, environment, or Git-backed projection.

Each mechanism has explicit sources and targets. Overlapping normalized
targets, unsafe traversal, platform path ambiguity, or an unavailable read-only
mechanism fails before publication.

## Reusable Git-backed context

Teams can keep instructions, skills, MCP configuration, Codex configuration,
or other selected files in an additional Git repository. A declaration names a
credential-free URL, branch/tag/commit ref, include and exclude selectors,
environment target, unique precedence, refresh trigger, immutable cache, and
fail-closed drift behavior.

```yaml
# Schema 1 excerpt: $defs/CapabilitiesTree
capabilities:
  enabled: true
  hostInputs:
    enabled: true
    contexts:
      enabled: true
      items:
        - id: team-skills
          kind: git-skills
          remoteUrl: https://github.com/acme/codex-context.git
          exactRef:
            kind: tag
            value: spacesuit-v1
          hostFetchAuthentication:
            credential:
              kind: credential
              id: acme-context-read
            scope: host-fetch-only
          target:
            base: environment-home
            path: .codex/skills/team
          includes:
            - review/**
          excludes:
            - archive/**
          precedence: 20
          localOverlays:
            - id: owner-skill-overrides
              source:
                base: host-home
                path: .config/spacesuit/skill-overrides
              includes:
                - review/**
              excludes: []
              explicitOverrides:
                - review/SKILL.md
              precedence: 30
              overrideMode: explicit-paths-only
              sourceAuthority: host-owner-configuration-only
          authoritySource: host-owner-configuration-only
          cacheMode: immutable-by-commit-and-content-digest
          driftPolicy: fail-closed
          refresh: explicit
  credentials:
    enabled: true
    secrets:
      enabled: true
      items:
        - id: acme-context-read
          source:
            kind: host-environment
            name: SPACESUIT_CONTEXT_GITHUB_TOKEN
          target:
            channel: runtime-forward
            consumer: github.com
          lifetime: operation
          refresh: create
  engines:
    enabled: false
    host:
      access: deny
```

Spacesuit resolves the ref to one commit, verifies the selected content digest,
and binds publication to both identities. The first implementation uses a
bounded temporary checkout and retains no controller-side repository or cache
service. If the ref moves or selected bytes differ, the projection fails closed
until an eligible refresh resolves and accepts the new identity. A running
environment is never silently changed.

Precedence is deterministic across all context items. A local overlay may
replace only the exact non-pattern paths listed in `explicitOverrides`; it
cannot win by copy order. In the example, both sources select
`review/SKILL.md`, and only that exact path may be replaced by the overlay.
Imported repository content cannot select a host
path, credential, overlay, command, precedence, refresh policy, or environment
network route. Optional fetch authentication remains in the host controller
and is never projected with the repository.

An eligible context refresh revalidates the same accepted authority and
publishes atomically; it does not broaden the source selection or target.

## Skills and instructions

A repository-owned layout can stay simple:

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

Image-provided or projected skill trees use their configured environment
targets and precedence. Skill scripts execute with ordinary environment
authority. They receive no host filesystem access, secret, route, device,
privilege, or engine merely because an instruction asks for one.

## MCP servers

An MCP server that needs workspace files or the project toolchain runs as a
declared environment service with an immutable image, typed argv, health
contract, resource limits, retention, and explicit secret references. An
external MCP service separately needs an exact egress route and credential. A
host-local MCP service needs an explicit host-service route.

Spacesuit does not import every server from the host's Codex configuration or
expose an ambient localhost listener. A Git-backed `git-mcp` context can carry
selected MCP configuration, but importing that configuration does not create
its services, secrets, or routes. Review a server's effective connections and
credentials, not only the names of its tools.

## Diagnose a missing capability

Start with `spacesuit status --format json` for tool and service readiness,
then use `spacesuit policy` to compare requested, effective, realized, and
verified authority. `spacesuit logs` provides bounded lifecycle events without
copying a missing tool or context from the host as a fallback.

See [custom environments](custom-environment.md),
[authentication, secrets, and Git](auth-and-git.md), and
[capabilities and authority](../concepts/capabilities-and-authority.md).
