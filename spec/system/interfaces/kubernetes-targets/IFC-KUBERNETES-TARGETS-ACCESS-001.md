---
id: IFC-KUBERNETES-TARGETS-ACCESS-001
aliases: []
type: interface
title: Kubeconfig projection intent
status: draft
module: kubernetes-targets
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-25'
version: 1.0.0
provided_by:
  module: kubernetes-targets
  spec: SPEC-KUBERNETES-TARGETS-001-ACCESS
breaking_change_from: null
deprecation_date: null
---

# IFC-KUBERNETES-TARGETS-ACCESS-001: Kubeconfig projection intent

## Associated contract files

- `schema.json` defines the JSON Schema for the optional top-level kubeconfig
  configuration value.

## Contract definition

`schema.json` defines the optional kubeconfig projection intent. It is a
configuration seam consumed by the projections module, not a runtime protocol,
provider, operation family, or cluster-management API.

```yaml
kubeconfig:
  context: <existing-context>       # optional
  seed:
    enabled: true
    mode: config | dir              # optional; default: config
    source: <typed-host-path>        # optional; default depends on mode
    target: <typed-environment-path> # optional; default depends on mode
  rewriteLoopback:                  # optional
    enabled: true
    host: host.docker.internal      # optional
    tlsServerName: 127.0.0.1        # optional
```

## Behavioral contract

### Invariants

- INV-1: One declaration selects file or directory mode and typed source and
  target paths.
- INV-2: Context selection names an existing context; it never discovers an ambient
  target.
- INV-3: Rewriting applies only to literal loopback API-server hosts.
- INV-4: Source bytes are materialized through the normal projection contract at mode
  `0600` and are never part of this interface's serialized output.
- INV-5: The interface cannot express clusters, resources, namespaces, RBAC, policies,
  credentials, tools, lifecycle operations, or cleanup authority.

### Error model

| Code | Meaning | Retryable |
|------|---------|-----------|
| `PRJ_KIND_UNSUPPORTED` | The declaration shape or mode is unsupported | No |
| `PRJ_SOURCE_UNAVAILABLE` | The selected file, directory, or config child is unavailable | Yes |
| `PRJ_TARGET_COLLISION` | The target conflicts with another accepted claim | No |
| `PRJ_CONTEXT_UNSAFE` | A path, YAML document, context, or rewrite operation is unsafe | No |

## Compatibility notes

New optional configuration fields are additive. Changes to default paths,
permissions, context semantics, loopback matching, or non-loopback preservation
are breaking.

## Known consumers

- `SPEC-KUBERNETES-TARGETS-001-ACCESS`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`

## Migration guidance

N/A for version `1.0.0`; this corrected interface replaces an unaccepted,
unreleased design before product release.

## Versioning policy

- Minor: additive optional configuration only.
- Major: any breaking semantic or shape change, with migration guidance and
  all known consumers updated.
