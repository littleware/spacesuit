# Platform matrix

Each Spacesuit release publishes a signed compatibility manifest that binds
the native controller, official Codex pair or SDK, environment image, runtime,
schemas, and external targets to exact tested version windows. Shared code does
not make two host/runtime combinations equivalent; every required row is
qualified independently on real hardware.

## Native hosts and local runtimes

| Native host | Architecture | Local runtime | Environment artifact |
| --- | --- | --- | --- |
| macOS | arm64 | OrbStack | Linux arm64 |
| macOS | arm64 | Docker Desktop Linux | Linux arm64 |
| macOS | amd64 | OrbStack | Linux amd64 |
| macOS | amd64 | Docker Desktop Linux | Linux amd64 |
| Windows 11 | amd64 | Docker Desktop Linux | Linux amd64 |

Native means the Spacesuit controller and official Codex client run as native
processes of the listed host. Docker Desktop may use its Linux-container WSL2
backend on Windows, but WSL-only invocation is not evidence for the Windows
row. Emulated amd64 execution on Apple Silicon is not evidence for native
arm64 behavior.

Every environment definition names both `linux/amd64` and `linux/arm64` image
or build outputs. Each row selects its matching architecture; it never silently
emulates another required cell.

## Local-row contract

Every local row covers the same v1 behavior:

- clean install, `init`, policy compilation, start, open, detach, reconnect,
  resume, stop, and project-local Codex shim behavior;
- pinned and `latest` exact official native-client/Linux-harness pairs;
- official interactive and headless Codex, arbitrary typed `exec`,
  cancellation, timeouts, JSON/JSONL, follow, and backpressure;
- remote and local-only managed workspaces, HTTPS/SSH Git, submodules, LFS,
  export, recovery, and independent concurrent environments;
- image/build paths, tools, hooks, services, caches, and typed projections;
- default-deny network controls, ingress publications, bypass probes, and
  fail-closed enforcement-loss recovery;
- explicit host-engine allow/deny, independent private-engine allow/deny,
  private registries, runtime security, devices, GPUs, and named sharing;
- checkpoints, diagnostics, update, rollback, recovery, reset, removal,
  ownership-proven garbage collection, concurrency, and worker leases; and
- opt-in Slack Radio through the official Codex SDK inside the environment.

macOS coverage includes native owner/group permissions, Unix sockets,
runtime file sharing, privacy grants, executable bits, case-sensitive and
case-insensitive filesystems, Finder-selected files, and both architectures.

Windows coverage includes native PowerShell, `cmd.exe`, and Windows Terminal;
drive letters and multiple drives; spaces, Unicode, long paths, ACLs, NTFS case
behavior, line endings, junctions and supported symlinks; named-pipe discovery;
Docker Desktop file sharing; drag-and-drop paths; and exact UNC support or
rejection for each mechanism.

## Radio and Slack clients

Radio qualification runs on every local-runtime row. The host controller uses
ordinary DNS plus outbound Socket Mode WSS and Slack Web API HTTPS on TCP 443.
There is no inbound Spacesuit listener, public callback, VPN, port forward,
Spacesuit relay, or Spacesuit-hosted cloud endpoint. The exact accepted
official Codex SDK/runtime pair runs inside the selected environment; private
Codex protocol clients and TUI/PTY driving are forbidden.

Client journeys are verified with the official Slack clients for:

- iPhone;
- iPad;
- macOS; and
- Windows.

Each journey covers prompt, progress, final answer containing a question,
reply-as-resume, native steer, interrupt, exact-job cancel, attachment,
notification presentation, and thread continuity. The release records exact
client and provider/API versions. Slack owns service internals and final
notification delivery; Spacesuit reports only the integration behavior it can
observe.

Radio evidence also proves exact owner/workspace/app/private-channel/thread
binding, one fenced writer lease, retry/deduplication, persistence before Socket
acknowledgement, asynchronous complete attachment staging, bounded queues and
retention, reconnect/history-gap behavior, credential revocation, and zero
Slack-token or user-content bytes in evidence.

## External Kubernetes targets

External-target qualification is the cross-product of all five local rows with
both:

- external k3d; and
- Azure Kubernetes Service with Linux nodes.

Each target result records the exact target product/server version and
identity, configured context and namespace, API version, credential mechanism,
required RBAC, CNI/network enforcement, route behavior, ownership UIDs, and
cleanup verification. An ambient current context never establishes support.

Kubernetes remains an external development target. It is not the primary
Spacesuit environment backend, a Spacesuit-managed internal cluster, or a
substitute for laptop-host capabilities that cannot be represented and
verified at the target.

## Capability outcomes

The compatibility manifest records exact requested, realized, and verified
behavior per capability, the runtime mechanism, and residual authority. A host
engine, privileged runtime, device, host namespace, public publication, or
external administrator identity may be available while still being reported
as broad authority.

If a denial cannot be enforced and negatively verified from every applicable
origin, that request is unsupported for the combination. Spacesuit does not
replace it with a warning or a broader mechanism.

## Version windows

Each release manifest binds:

- native controller artifact, digest, host OS, and architecture;
- local runtime product, engine API, context, and tested version window;
- official Codex release pair and official Radio SDK/runtime compatibility;
- environment image digest and both Linux architectures;
- configuration, state, journal, machine-output, and component contract
  versions;
- Slack Socket Mode, Web API, app manifest, and native-client versions; and
- external target, k3d/AKS, identity, and network-enforcement versions.

`codex.version: latest` resolves once for a new session. During a transient
discovery outage, Spacesuit may use only the last previously verified exact
pair when no newer release is known, and it emits a prominent stale warning.
A known newer incompatible or unverified release blocks `latest` rather than
silently selecting an older pair.

## Evidence rules

Required rows use real hosts, runtimes, architectures, clients, and targets.
A skipped row, emulator-only result, WSL-only Windows invocation, silently
broadened policy, missing official SDK operation, private-protocol fallback, or
unverifiable control cannot support the corresponding claim.

Every result records traced test IDs, source revision, artifact digests, exact
command, timestamps, host/runtime/environment versions, resolved-plan and
public-content fingerprints, and redaction result. Radio provider identities
appear only as evidence-scoped keyed pseudonyms; the key is destroyed after
bundle creation, and evidence contains no provider token or user bytes.

See [macOS](../getting-started/macos.md),
[Windows](../getting-started/windows.md), and
[release evidence](../project/release-evidence.md).
