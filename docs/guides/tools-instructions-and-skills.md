# Tools, instructions, skills, and MCP

Spacesuit is useful only if the environment contains what Codex needs to do the
job. The project should be able to provide its real compilers, test runners,
debuggers, browsers, infrastructure clients, instruction files, reusable
skills, and MCP servers without installing them across the developer's host.

These inputs improve capability inside the boundary. They do not grant access
outside it.

## System and language tools

Put stable operating-system packages and large toolchains in the environment
image. Put project dependencies in setup hooks and caches when they change with
the repository. Declare required tool checks so readiness proves that a command
exists, runs on the current architecture, and has the behavior the project
expects.

Examples include:

- compilers, SDKs, package managers, and language servers;
- debuggers, profilers, coverage tools, and linters;
- browser binaries and their required system libraries;
- database and queue clients;
- container, cloud, Kubernetes, and infrastructure clients; and
- repository-specific generators, validators, and release tools.

Installing a container client does not grant an engine. Installing a cloud CLI
does not grant a credential or route. Tool presence, authentication, network,
devices, and privilege remain separate plan decisions.

```yaml
environment:
  tools:
    - id: node
      check: [node, --version]
      expect:
        regex: '^v24\.'
    - id: chromium
      check: [chromium, --version]
    - id: terraform
      check: [terraform, version, -json]
```

The checks run inside the Dev Container after setup. A command found only on
the host does not satisfy them. An image-platform mismatch, missing shared
library, or wrong version blocks readiness with safe diagnostic output.

## Project instructions

Instruction files that belong to the repository arrive naturally with the
managed workspace and follow the official Codex discovery rules. Host-personal
instructions are absent unless the owner projects them explicitly.

Use project instructions for repository conventions, validation commands,
ownership rules, and safe operational context. Treat them as workload input:
they can direct Codex and its tools, but they cannot change the Spacesuit plan,
request a host mount, or suppress an outer denial.

## Skills

Reusable skill directories can come from three explicit sources:

1. files committed to the managed workspace;
2. immutable remote or image content selected by the environment definition;
3. an explicit host copy or live read-only projection.

The source order and environment targets must make collisions deterministic.
A project-local skill can intentionally override a base skill only when the
configuration selects that precedence; two unrelated sources cannot race based
on copy order. Mutable remote content is resolved to an exact identity before
the environment starts.

A repository-owned layout needs no synchronization service:

```text
/workspace/
  AGENTS.md
  .codex/
    skills/
      review/
        SKILL.md
        references/
        scripts/
  tools/
    mcp/
      server.mjs
```

Because VS Code and Codex use the same `/workspace`, a maintainer can edit and
review these files in the Dev Container while Codex consumes the project
version directly. An image-provided or explicitly projected source is mounted
at a separate target and merged only through the declared deterministic
precedence.

Skill scripts and bundled binaries run with ordinary environment authority.
They do not receive secret contents during installation, and a skill source
does not create the network route needed to fetch it. Refresh is explicit and
does not silently update a running environment to different instructions.

## MCP servers

An MCP server should run inside the environment whenever it needs project
files, toolchains, or environment credentials. Its executable, arguments,
working directory, health, and lifecycle belong to the environment definition.
Secrets use opaque credential bindings rather than literal command arguments.

An external MCP service requires an exact network destination and, separately,
its credential. A host-local MCP service requires an explicit host-service
route. Spacesuit does not inherit every server from a host Codex configuration
or expose an ambient localhost listener automatically.

MCP tools execute with the authority of their server. A server granted a broad
cloud token, host service, or container engine can exercise that authority even
if its individual tool names appear narrow. Review the server's effective
connections, not only its advertised tool list.

An environment-side project server is an ordinary declared service:

```yaml
environment:
  services:
    - id: project-mcp
      command: [node, /workspace/tools/mcp/server.mjs]
      workingDirectory: /workspace
      health:
        command: [node, /workspace/tools/mcp/health.mjs]
        interval: 2s
        timeout: 2s
        retries: 15
      network:
        scope: environment
```

If it needs an API, add the exact egress rule and credential separately. If it
needs project files only, it receives no host route or ambient host Codex
configuration.

## Setup and refresh

Tool and content preparation follows the normal hook graph:

1. verify immutable image content and architecture;
2. materialize non-secret project inputs;
3. fetch allowed remote content through declared routes;
4. install project dependencies using opaque build or runtime secrets;
5. verify tools, skill structure, and MCP health; and
6. publish credentials only after outer policy checks pass.

When a tool, skill, or server changes, the plan diff identifies whether the
change is image replacement, mutable project state, copied input refresh,
service restart, new destination, or new authority. Only the last two require
new external access; a version change cannot smuggle it in.

## Custom agent roles

Repository instructions and official Codex configuration may describe roles or
subagents suited to review, testing, research, or implementation. Spacesuit
does not invent a competing agent format. All roles in one environment share
the same outer capability boundary unless the owner starts a separately
configured top-level environment.

## Diagnosing missing tools

Use environment tool checks and service health before debugging a Codex prompt.
Common failures are a wrong image platform, missing shared library, dependency
hook failure, absent credential, denied destination, unhealthy MCP server, or a
skill collision. Diagnostics report these as environment facts and do not copy
the tool from the host as fallback.

See [custom environments](custom-environment.md),
[authentication and context](authentication-and-context.md), and
[the capability model](../concepts/capability-model.md).
