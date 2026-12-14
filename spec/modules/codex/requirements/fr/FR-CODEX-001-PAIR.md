---
id: FR-CODEX-001-PAIR
aliases: []
type: fr
title: Use one image-owned Codex runtime with compatible clients
status: active
module: codex
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-12-14'
derived_from: [HLR-PLATFORM-002]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-002, NFR-PLATFORM-SEC-002]
---

# FR-CODEX-001-PAIR: Use one image-owned Codex runtime with compatible clients

## Requirement statement

The selected immutable Spacesuit image SHALL contain one exact official Linux
Codex binary and immutable metadata naming its release, digest, architecture,
and protocol/config-schema identity. That metadata supplies the initial
environment app-server version. An authorized managed update SHALL be able
to install a verified official standalone package without rebuilding the
image; its active package metadata then supplies the runtime identity.

For `connect`, Spacesuit SHALL use the official native Windows or macOS Codex
CLI selected through the user's platform installation, record the observed
client and server identities, and accept or reject the connection from
initialization plus the required operation set. It SHALL NOT require equal
release strings, use version alone as an allowlist, or perform a release lookup
or client download on the normal connection path. Project configuration,
invocation flags, native clients, Desktop, Remote, and Radio SHALL NOT select or
change the environment version.

Image update discovery is cached and asynchronous to ordinary launch. A cached
current image starts without a network version lookup. Periodic preparation and
safe activation follow FR-HOST-CONTROL-011-CODEX-UPDATES. Runtime discovery SHALL
accept a valid updated package and SHALL NOT inspect unrelated container
filesystem changes or require equality with the initial image release.

Codex owns its package contents. Spacesuit SHALL support official Codex releases
without a release allowlist, exact file inventory, helper-name requirement, or
assumption about optional bundled resources. Image construction, managed updates,
and runtime inspection SHALL NOT reject a release merely because upstream adds,
removes, renames, or reorganizes internal files. Preserve the official package
and its executable semantics. Verify acquisition integrity, safe installation,
and the actual app-server operations Spacesuit requires. An actual integrity,
installation-safety, or required-operation failure remains a visible failure;
it never selects an older Codex release silently.

## Acceptance criteria

### AC-1: Image metadata owns the release

```gherkin
Given a verified Spacesuit image contains exact Codex metadata and binary digest
When launch starts its app-server
Then the binary digest and reported version match that metadata
And no project or invocation value participates in version selection
```

### AC-2: Behavior-compatible native client

```gherkin
Given launch --connect runs on supported native Windows or macOS with an installed official Codex CLI
When the native client initializes against the image app-server
Then Spacesuit records both observed identities and launches the unmodified client
And a release difference alone neither rejects the connection nor activates translation
And failure of initialization or a required operation fails visibly
```

### AC-3: Fast cached attach

```gherkin
Given the selected image and native client are already installed locally
When launch runs with or without --connect
Then no remote release lookup occurs on the critical startup path
```

### AC-4: Missing or corrupt identity fails closed

```gherkin
Given image metadata is absent contradictory or does not match the contained binary
Or the native client is missing cannot execute or fails required behavior
When launch --connect prepares the runtime and client
Then CDX_PAIR_MISMATCH CDX_INTEGRITY_FAILED or CDX_INCOMPATIBLE blocks attach
And no host app-server or replacement harness is substituted
```

### AC-5: One pair and one app-server

```gherkin
Given a project environment is launched or reconnected
When CLI Desktop Radio or Dev Containers use it
Then one canonical image runtime and one app-server generation own the durable thread
And every direct tool runs inside the primary environment
```

## Data requirements

- Inputs: verified image reference/digest and Codex metadata, host OS and
  architecture, installed native-client identity, initialization observations,
  required-operation results, and accepted compatibility evidence.
- Outputs: one image-owned runtime identity, observed native-client identity,
  compatibility verdict, app-server identity/generation, and attach target.
- Secret values and raw app-server frames are never retained as pair evidence.

## Error handling

- `CDX_RELEASE_NOT_FOUND`: the image-owned official runtime is unavailable.
- `CDX_INTEGRITY_FAILED`: image metadata or its contained runtime digest is invalid.
- `CDX_PAIR_MISMATCH`: image metadata, binary report, platform, architecture,
  or compatibility record contradicts its owning artifact.
- `CDX_INCOMPATIBLE`: initialization or a required operation is unsupported.
- None of these errors may fall back to another release or host harness.

## Observability evidence

- Logs: `native_version` and `managed_version` in the bounded pair-check evidence, with the observed compatibility result.
- Metrics: `app_server_count` is the observed process count for the selected environment; metadata/binary disagreements are test failures.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

Ordinary Rust tests and bounded platform journeys prove metadata/binary
agreement, installed-client discovery, no startup release lookup, compatible
same-version and cross-version attach, incompatible-operation rejection, one
app-server, and no fallback.
