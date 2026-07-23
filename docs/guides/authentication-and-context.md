# Authentication and context

Spacesuit moves only the identity material named by `spacesuit.yaml`. It does
not copy a home directory, inherit the host environment wholesale, or assume
that every credential available to the developer should also be available to
the environment.

Authentication and reachability are separate decisions. A Git credential does
not create a network route to a Git host. A Kubernetes context does not grant a
target identity. A cloud token does not make a host configuration directory
visible. Each required connection needs both its credential and its capability.

## What can enter an environment

| Input | Typical source | Environment form | Important boundary |
| --- | --- | --- | --- |
| Codex authentication | Official host Codex auth file | Opaque owned secret file | One-way synchronization only |
| Git HTTPS identity | Configured host credential source | Host-scoped credential helper data | Limited to named Git hosts |
| Git SSH identity | Selected agent or key material | Agent forwarding or restrictive file | Limited to declared hosts and keys |
| Cloud identity | Environment, file, or credential manager entry | Opaque file or environment binding | No ambient profile directory |
| Kubernetes context | Selected kubeconfig context | Rewritten minimal context and referenced files | No unrelated clusters or users |
| Project secret | File, environment name, stdin binding, or manager entry | Opaque file, environment binding, or provider channel | Secret bytes never enter the plan |
| Non-secret context | Host file, generated content, or selected environment value | Copy, live read-only view, or generated file | Explicit source, target, and lifetime |

The exact source types and target mechanisms are closed configuration records.
Inline secret values are invalid. This keeps secrets out of committed YAML,
command histories, process arguments, generated project files, and plan diffs.

## Codex authentication

The official host Codex authentication file is treated as an opaque source.
Spacesuit reads a stable, non-empty snapshot into restrictive owned secret
storage and exposes it only to the matching official harness. It does not
interpret, refresh, merge, or log the contents.

```yaml
capabilities:
  credentials:
    enabled: true
    codex:
      enabled: true
      source: host
```

`source: host` selects the official per-user location for the native Codex
client. An explicit alternative path must be host-home-relative or
host-absolute and remains a typed host source; project-relative paths are
invalid.

Synchronization is deliberately conservative:

1. Resolve the configured host path without following an unsafe path change.
2. Read a stable snapshot and verify that it is non-empty.
3. Write a new owned secret atomically with `0400` or `0600` permissions.
4. Publish the new version only after ownership and permission inspection.
5. Preserve the previous complete version until replacement succeeds.

If the source is missing, unreadable, empty, or changes while it is being read,
Spacesuit reports source availability without revealing content. It retains the
last complete environment snapshot or injects none. It never replaces usable
authentication with a partial or empty file. Changes made inside the
environment do not flow back to the host.

## Git over HTTPS

HTTPS credentials are selected per Git host. This matters when a workspace
uses one source host while setup hooks fetch from another package or source
host. Each host is declared independently, and its credential is sent only to
that host through the configured Git mechanism.

```yaml
capabilities:
  credentials:
    enabled: true
    git:
      enabled: true
      hosts:
        - id: source
          host: github.com
          transport: https
          source:
            kind: credential-store
            entry: github.com/acme
        - id: internal
          host: git.example.test
          transport: https
          source:
            kind: host-environment
            name: INTERNAL_GIT_TOKEN
```

The environment receives host-scoped helper material, not a token embedded in
the remote URL or command line. A credential for `github.com` is not offered to
`git.example.test`.

The workspace clone happens inside managed state, so the host checkout's
credential helper output, remote URL rewrites, and local Git configuration are
not inherited unless explicitly projected. A failed host match is an
authentication error; Spacesuit does not retry by exposing a broader store.

## Git over SSH

SSH access selects the exact forwarding or key mechanism, known-host policy,
and permitted destination hosts. Forwarding an agent is a powerful live grant:
processes in the environment may ask that agent to sign for any key it exposes.
Where practical, prefer a dedicated key or agent containing only the identities
required by the project.

```yaml
capabilities:
  credentials:
    enabled: true
    git:
      enabled: true
      hosts:
        - id: source-ssh
          host: github.com
          transport: ssh
          source:
            kind: ssh-agent
            socket: default
          hostKey:
            kind: known-hosts
            source:
              base: host-home
              path: .ssh/known_hosts
```

Private keys copied as files use restrictive permissions and remain in the
credentials state scope. Known-host verification is not silently disabled to
make a clone succeed. An unknown or changed host key stops the operation.

## Project secrets

Plaintext secret values are invalid in `spacesuit.yaml`. A secret declaration
names a host-side source handle and an environment-side delivery target:

```yaml
capabilities:
  credentials:
    enabled: true
    secrets:
      enabled: true
      items:
        - id: npm-token
          source:
            kind: host-environment
            name: NPM_TOKEN
          target:
            kind: file
            path: /run/secrets/npm-token
            mode: "0400"
          lifetime: session
```

Supported sources are typed host files, host environment names, stdin binding
IDs, configured credential-store or manager entry IDs, and typed generators.
Supported targets are explicit file, environment, stdin, forwarding, or
provider channels. The consumer and lifetime are part of the binding.

Secrets never enter generated Compose files, process arguments, image build
arguments, resolved-plan output, logs, diagnostics, or default exports.

## Kubernetes and cloud contexts

A selected Kubernetes context is reduced to the chosen cluster, user, context,
namespace, and referenced certificate or token material. File references are
relocated safely and loopback endpoints are rewritten only through a declared
target connection. The host's current context is not an implicit selector.

Cloud profiles follow the same principle: select one profile or identity and
its required files rather than mounting an entire configuration directory.
Target authorization remains governed by the provider itself; Spacesuit can
constrain which identity reaches the environment, but it cannot make an
overprivileged cloud identity least-privileged after delivery.

## Refresh and revocation

Refresh is an explicit environment-scoped operation. It revalidates the
accepted plan, captures each configured source, and atomically replaces only
successful projections. Refresh cannot add a source or widen a target.

```console
spacesuit auth status
spacesuit auth refresh
```

Status reports `source-unavailable`, `captured`, `published`, or
`target-rejected` for each safe credential identity without printing its value.

When a credential grant is removed, new work and attachment remain gated until
the old projection is withdrawn and the realized environment is inspected.
Revoking a host credential does not necessarily revoke tokens already issued
by an external service; use the service's own revocation controls as well.

## Diagnosing authentication failures

Use authentication status to distinguish four common cases without exposing a
secret: source unavailable, source captured, projection published, and target
rejected. Then check network reachability separately. A successful projection
with a network denial is not an authentication failure, and an allowed route
with a rejected credential is not a network failure.

Controller logs and diagnostic bundles contain source types, safe labels,
timestamps, and result codes—not credential bytes, hashes of low-entropy
secrets, prompts, or host-private paths.

See [host integration](host-integration.md), [network control](network-control.md),
and [state and files](../reference/state-and-files.md).
