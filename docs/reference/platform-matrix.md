# Platform matrix

This matrix defines the combinations that require testing. Check the
qualification results for the release you plan to use. A passing result
covers the recorded host, runtime, image, Codex pair and external target.
Each required row needs independent testing on real hardware.

## Native hosts and local runtimes

| Native host | Architecture | Local runtime | Environment artifact |
| --- | --- | --- | --- |
| macOS | arm64 | OrbStack | Linux arm64 |
| macOS | arm64 | Docker Desktop Linux | Linux arm64 |
| macOS | amd64 | OrbStack | Linux amd64 |
| macOS | amd64 | Docker Desktop Linux | Linux amd64 |
| Windows 10 | amd64 | Docker Desktop Linux | Linux amd64 |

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

- clean install, `init`, policy compilation, non-attaching launch,
  launch-with-connect, detach, reconnect, resume, and stop behavior;
- image-owned official Linux runtimes with behavior-compatible installed
  native clients whose release strings may differ;
- official interactive and headless Codex, arbitrary typed `exec`,
  foreground supervision, timeouts, JSON/JSONL, and backpressure;
- remote and local-only managed workspaces, HTTPS/SSH Git, submodules, LFS,
  export, recovery, and independent concurrent environments;
- default and explicit Compose image paths, complete in-container tool use, and
  typed projections;
- default-deny network controls, ingress publications, bypass probes, and
  fail-closed enforcement-loss recovery;
- one persistent primary environment container, no persistent policy-control
  sidecar container, a departed pinned setup instance, and native host policy DNS
  and pass-through gateway components;
- explicit host-engine raw/deny, independent private-engine allow/deny,
  supported runtime security, and devices;
- diagnostics, package update/rollback, recovery, export, reset, removal,
  ownership-proven garbage collection, and independent concurrency; and
- opt-in Slack Radio through the official Codex app-server inside the
  environment, with official Codex Remote independently optional.

macOS coverage includes native owner/group permissions, Unix sockets,
runtime file sharing, privacy grants, executable bits, case-sensitive and
case-insensitive filesystems, Finder-selected files, and both architectures.

Windows coverage includes native PowerShell, `cmd.exe`, and Windows Terminal;
drive letters and multiple drives; spaces, Unicode, long paths, ACLs, NTFS case
behavior, line endings, junctions and supported symlinks; named-pipe discovery;
Docker Desktop file sharing; drag-and-drop paths; and exact UNC support or
rejection for each mechanism.

## Radio and Slack clients

Radio qualification runs on every local-runtime row. The Radio Hub uses
ordinary DNS plus outbound Socket Mode WSS and Slack Web API HTTPS on TCP 443.
There is no public inbound Spacesuit listener, callback, VPN, port forward,
Spacesuit relay, or Spacesuit-hosted cloud endpoint. The exact accepted
official Codex app-server runs inside the selected environment; private Codex
protocol clients and TUI/PTY driving are forbidden. Radio-only cells use the
app-server standard-input/output transport over backend exec/attach and prove
that no app-server network listener exists. Remote-enabled cells use an
authenticated controller-owned backend raw tunnel to expose the high-entropy
app-server WebSocket only on host loopback, with no container port publication
or general forwarding path.

Client journeys are verified with the official Slack clients for:

- iPhone;
- iPad;
- macOS; and
- Windows.

Each journey covers prompt, progress, final answer containing a question,
reply-as-resume, native steer, interrupt, exact-job cancel, attachment,
notification presentation, and thread continuity. Every production tuple also
covers native inner approval through signed controller-authored Block Kit
actions or modals, frozen-plan binding, stale-action rejection, and proof that
ordinary text cannot approve. Experimental `requestUserInput` is either
accepted by exact pinned G1R fixtures or fails visibly as unsupported. The
release records exact client and provider/API versions. Slack owns service
internals and final notification delivery; Spacesuit reports only the
integration behavior it can observe.

Ordinary messages read as a direct agent conversation and hide successful
internal acceptance, acquisition, queue-stage, and opaque-job-ID diagnostics.
Steer and Interrupt are available as fixed controller-authored active-turn
controls as well as through the exact text grammar.

Radio evidence also proves exact owner/workspace/app/private-channel/thread
binding, a Radio-local mutation fence, retry/deduplication, persistence before
Socket acknowledgement, asynchronous complete attachment staging, bounded
queues and retention, reconnect/history-gap behavior, credential revocation,
and zero Slack-token or user-content bytes in evidence.

Cross-surface evidence proves that Slack, CLI, Desktop, and Remote can attach to
and continue the same app-server thread without prompt replay, transcript
import, duplicate work, or a required prior-client disconnect. It covers
active-turn and pending app-server-request races, same-process resume, clean
upstream displacement and later exact-thread reconnection, stale Radio-control
rejection, one app-server-authoritative active turn, first-valid-response
resolution, and independent recovery of either transport. It does not
guarantee simultaneous client presence. Slack retention or deletion must not
damage canonical app-server or local Radio state.

## Kubernetes hosting

You can also run environments on an existing cluster with Linux ARM64 or
AMD64 nodes. Spacesuit selects images for the node architecture independently
of your computer. Kubernetes 1.36 on local k3d is the reference setup. The
two architectures have separate native checks. The cluster must stay online
for work to continue while your computer is off.

See [Kubernetes hosting](../concepts/kubernetes.md) for setup, storage and
network behavior. Docker inside a Kubernetes environment is unavailable.

## Agent-driven Kubernetes development

Release qualification requires one two-phase local-k3d journey from the native
Windows 10 Docker Desktop row. One environment creates and operates the cluster;
a fresh environment receives the exported kubeconfig through the production
seed/rewrite path, reconnects, performs CRUD, and deletes the cluster. Physical
macOS and live cloud-cluster qualification are deferred.

The result records the host runtime, k3d and API versions, selected context,
rewritten endpoint, successful fresh-environment authentication and CRUD, and
cluster cleanup. In this journey Spacesuit itself does not manage Kubernetes
resources.

## Capability outcomes

Qualification reports describe the requested, realized, and verified
behavior per capability, the runtime mechanism, and residual authority. A host
engine, privileged runtime, device, host namespace, public publication, or
external administrator identity may be available while still being reported
as broad authority.

If a denial cannot be enforced and negatively verified from every applicable
origin, that request is unsupported for the combination. Spacesuit does not
replace it with a warning or a broader mechanism.

A raw host-engine endpoint is expanded authority and cannot receive a verified
policy-containment verdict. Every required provider cell must prove the
short-lived setup transaction, departed-helper state, workload-inaccessible
kernel policy, native host policy DNS and gateway, restart closure, and bypass
matrix. An unprovable required cell fails the release.

## Version windows

Each release manifest binds:

- native controller artifact, digest, host OS, and architecture;
- local runtime product, engine API, context, and tested version window;
- independently observed official native-client and image-runtime releases,
  public app-server contract, and Radio/Remote capability compatibility;
- environment image digest and both Linux architectures;
- configuration, state, journal, machine-output, and component contract
  versions;
- Slack Socket Mode, Web API, app manifest, and native-client versions; and
- k3d, Kubernetes API, kubeconfig rewrite, and applicable network-enforcement
  versions.

Ordinary `spacesuit launch --connect` uses the already-verified image and
locally installed official client without a release-network lookup. Image update
discovery remains in the native Spacesuit package channel; native client
updates remain in the user's normal upstream platform channel. Compatibility
is established by initialization and required operations, not version
equality.

## Evidence rules

Required rows use real hosts, runtimes, architectures, clients, and targets.
A skipped row, emulator-only result, WSL-only Windows invocation, silently
broadened policy, missing required app-server operation, private-protocol
fallback, or unverifiable control cannot support the corresponding claim.

Every result records traced test IDs, source revision, artifact digests, exact
command, timestamps, host/runtime/environment versions, resolved-plan and
public-content fingerprints, and redaction result. Radio provider identities
appear only as evidence-scoped keyed pseudonyms; the key is destroyed after
bundle creation, and evidence contains no provider token or user bytes.

See [macOS](../getting-started/macos.md),
[Windows](../getting-started/windows.md), and
[release evidence](../project/release-evidence.md).
