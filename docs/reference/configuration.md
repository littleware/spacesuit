# Configuration reference

## File and schema

`spacesuit.yaml` is UTF-8, versioned, duplicate-key rejecting, and closed at
every object. Unknown fields, provider-native fragments, free-form child maps,
and undeclared implementation fragments are invalid. Authored configuration
contains intent only; ownership IDs, resource names, and other generated
identities are derived later and never required in YAML.

Spacesuit discovers exactly one project file named `spacesuit.yaml`. It does
not merge ambient user configuration, image defaults, or command-line
capability overrides into authority. Operational selectors may choose an
environment already described by the file; they cannot add fields to it.

The core roots are `schemaVersion`, `project`, `backend`, `codex`, `workspace`,
`environment`, `capabilities`, `lifecycle`, and `concurrency`. The backend
selects one environment runtime and an exact context. External target access
is separate: a narrowed context, exact server identity, opaque credential,
route policy, and canonical identity capability grant cannot silently become
an environment backend. Least-privilege target-boundary resources are derived
from the resolved plan rather than authored provider-native fragments.

## Workspace and Codex

Workspace `mode: remote` requires a repository with a typed HTTPS or SSH Git
remote. Windows, Unix, relative, UNC, device, and `file://` local repository
locations are invalid before source I/O. Its optional ref is a typed `kind`
plus `value`; omission selects and records the remote's advertised default.
Omitted `submodules` and `lfs` resolve false. A remote workspace is not
silently made shallow. `mode: local-only`
forbids repository and ref. `codex.version` defaults to `latest`; otherwise it
is one exact SemVer release.

## Environment

Environment configuration names the standard Dev Container descriptor and
selects either a verified immutable image or a typed build for the declared
supported Linux platforms. The generated default is:

```yaml
environment:
  devContainer:
    path: .devcontainer/devcontainer.json
```

The path is project-relative and must remain inside the project-control root
after symlink and Windows reparse-point resolution. Spacesuit reads the
descriptor, every selected Compose file, service extension, and environment
substitution into a closed normalized model before runtime mutation.

The Dev Container model may supply the image/build selection, runtime user,
standard Features, editor customization, lifecycle commands, and Compose
service selection. When the same decision is represented in `spacesuit.yaml`,
the two values must agree. Contradictory image, platform, user, workspace,
service, or lifecycle requests are invalid rather than resolved by precedence.

Authority-bearing Dev Container and Compose fields never grant access by
themselves. Mounts, ports, routes, external networks, sockets, secrets,
privilege, security options, host namespaces, devices, and shared resources
must match active leaves in the capability tree. The workspace folder must be
`/workspace`, backed by Spacesuit-owned durable state. A host-checkout
`workspaceMount` is invalid.

A build's Dockerfile is a forward-slash, context-relative path; absolute,
drive, UNC, device, backslash, and traversal forms are invalid. The resolved
path must remain inside the context after symlink and Windows reparse-point
resolution before the builder starts. Builds declare cache behavior, resources,
and step-scoped opaque secret/SSH bindings.
Runtime user, nonempty init argv, resources, tools and checks, hook DAGs,
caches, and services are closed typed records. Hooks declare environment,
logging, cancellation, timeout, failure, and bounded idempotent retry.
Services declare environment, dependencies, required/optional state, health,
timeouts, resources, retry, network scope, secret/volume references, and a
named `service-state` retention scope.

A service may be defined as a closed typed environment record or selected from
the Dev Container's Compose model. The same service identity cannot be authored
twice with different image, command, dependency, health, state, or network
meaning. Compose supplies ordinary workload topology; `spacesuit.yaml`
supplies or confirms its lifecycle contract and every capability that crosses
the environment boundary.

Tools declare required identity and readiness checks; instruction files,
skills, and MCP server content arrive through the workspace, immutable image,
or an explicit projection. An installed client or server never creates its own
credential, route, engine, host input, or privilege.

## Capabilities

Capability grants form one hierarchy:

- `hostInputs`: copied, generated, live read-only, environment, and context
  projections;
- `credentials`: discriminated secret sources/targets, the official Codex auth
  projection, and narrowed Kubernetes contexts;
- `network`: DNS, default-deny egress routes, and ingress publications;
- `engines`: required host access plus optional private engine and registries;
- `privilege`, `devices`, and `kubernetesIdentity`;
- `sharing`, with named runtime-cache, build-cache-import, and service-network
  leaf grants.

Environment cache, build, and service records can reference a named sharing
leaf but cannot create one or carry a raw share ID. Shared build-cache exports
require their own explicit grant. A disabled `sharing` ancestor leaves valid
authored descendants inert and sends no sharing effect to a component or
provider.

## Network and engines

Omitted non-engine families resolve disabled. `capabilities.engines.host.access`
is always explicit `allow` or `deny`; an allowed explicit socket or named pipe
must be host-absolute. An omitted private engine resolves denied with
`not-applicable` durability. An allowed resolved host-engine decision preserves
the requested/effective endpoint kind and exact target digest; deny carries no
endpoint, and a dropped or mismatched identity is invalid. TCP/UDP egress
routes require ports; ICMP routes
have no ports and cannot mix with transport. Undeclared egress remains denied.
Network IP values are closed `{family, address}` objects, and CIDRs are closed
`{family, address, prefixLength}` objects. IPv4 and IPv6 variants are mutually
exclusive. A mandatory semantic parser rejects malformed addresses, family
mismatches, invalid prefixes, and CIDRs with host bits before network or
provider I/O. Ingress binds a valid IP; non-loopback scope requires explicit
public acknowledgement. Omitted `hostPort` requests controlled automatic
allocation.

## Paths and projections

File-projection paths use explicit project, host-home, workspace,
environment-home, or absolute bases. Relative bases reject absolute syntax;
absolute bases reject relative syntax. Portable traversal and control
characters are rejected by schema, followed by platform-specific drive, UNC,
case, symlink, socket, and device validation before I/O. Devices accept only a
host-absolute path or provider device ID and target an absolute environment
device path.

Secret sources are discriminated: host file, host environment name, stdin
binding ID, credential-store/configured-manager entry ID, or a typed generator
declaration. No form accepts inline secret bytes. An explicit Codex auth path
is host-home-relative or host-absolute, never project-relative. Runtime secret
files permit only `0400` or `0600`; non-file secret channels do not accept file
permissions. The `required` field on copied, live-read-only, and environment
host inputs is optional and resolves true when omitted.

## Lifecycle and concurrency

Lifecycle classifies compute, credentials, caches, copied inputs, runtime
overlay, service state, and registry state. Workspace, Codex session, and controller journal resolve durable when
omitted. Reusable pools declare capacity, leases, heartbeats, idle timeout,
queue behavior, resources, and reset scopes. `service-state` is resettable;
`controller-journal` is not.

## Complete minimal environment

```yaml
schemaVersion: "1"
project:
  id: example
backend:
  kind: docker
  docker:
    product: docker-desktop
    context: desktop-linux
codex: {}
workspace:
  mode: local-only
environment:
  devContainer:
    path: .devcontainer/devcontainer.json
  platform: linux/amd64
  image:
    kind: oci
    reference: registry.example.test/tools:latest
    resolveToDigest: true
  user: developer
  init: [/sbin/tini, --]
  resources:
    cpu: "2"
    memory: 4GiB
    processes: 1024
    storage: 20GiB
  tools: []
  hooks:
    items: []
    dependsOn: []
  caches: []
  services: []
capabilities:
  enabled: true
  engines:
    enabled: true
    host:
      access: deny
    private:
      enabled: false
lifecycle:
  compute: replaceable
  workspace: durable
  codexSession: durable
  credentials: refreshable
  caches: replaceable
  copiedInputs: replaceable
  runtimeOverlay: replaceable
concurrency:
  enabled: false
  maximumEnvironments: 1
  maximumSessions: 1
  maximumRuns: 1
  pools: []
```

This is the complete minimum local-only environment. It deliberately denies
host-engine access and omits all other capability families, which therefore
resolve disabled. A remote project adds a typed repository and optional ref;
tooling, services, and external connections are then added under their owning
subtrees rather than through command-line flags.

## Resolved plan

Compilation keeps the raw requested plan internal. A persisted resolved plan
contains a configuration digest, redacted selector scope, ordered hierarchical
capability records, redaction classes, digest-only provenance and target
claims, and exact typed component plan digests—not generated content, raw
secrets, raw claim references, or host-private targets. Component bindings are
version `1.0.0`. Resolution cannot turn disabled or denied authority into an
effective grant or broaden/change allowed private-engine durability. Every
capability-bearing emitted record uses the closed canonical capability-path
vocabulary with exact immediate-parent linkage. Plan diffs and policy reports
are explicitly redacted at every nested level: identifiers/provenance are
digests, reasons are closed codes, residual sources are public codes or
digests, and change paths are canonical structural/capability paths or digests.

Use `spacesuit plan` to render the plan and authority diff without mutation.
See [the capability model](../concepts/capability-model.md),
[command-line reference](cli.md), and
[tools, instructions, skills, and MCP](../guides/tools-instructions-and-skills.md).
