# Q2: primary startup, execution and seccomp

Date: 2026-10-07. Research baseline: `49973e00481731eed0edb571d9430a96e7c51bb6`
with the local Q1 and review corrections. **Concrete design proposal for Q2;
not production authorization or a Kubernetes qualification result.** This
replaces the recommendation to defer selecting a mechanism to a feasibility
package. It preserves the owner's accepted Q1 boundary and the existing Docker
strong-network realization. Q3–Q9 remain separate decisions.

## Decision

Share the primary's **behavior and setup implementation**, while retaining the
small differences imposed by the engines:

1. The shared Controller owns preparation, admission, setup order, process
   selection, health/recovery, updates and completion. There is one sequence.
2. Docker keeps engine-selected user execution, native detached exec and its
   current strong-mode `tini` / admission-supervisor arrangement, capability
   restrictions, disabled restart and three-second stdin lease.
3. Kubernetes uses one small, statically linked Rust execution helper, invoked
   by authenticated API exec. It performs identity/capability transitions,
   bounded file effects and detached process creation. It is not a daemon and
   exposes no TCP or Unix command listener. It contains no lifecycle decisions,
   retries, journal, project preparation or update policy.
4. Reuse the existing admission supervisor, with an explicit Kubernetes mode
   for fresh-boot binding and one-time or leased admission. Reuse `tini` for
   child reaping. Do not introduce another service manager or an app-server
   restart policy inside the primary.
5. Keep one authored development seccomp policy. Resolve its Docker extensions
   into standard OCI profiles for Kubernetes and install those exact profiles
   on qualified worker nodes.

The Kubernetes difference is a replacement for missing **engine operations**,
not a second Controller or another setup implementation. Using Kubernetes does
not justify changing Docker's established security mechanism.

## Why this mechanism

The [Kubernetes exec API](https://kubernetes.io/docs/reference/kubernetes-api/core/pod-v1/#get-get-connect-exec)
has argv/stdio/container selection, but no process UID or detached-exec option.
In [containerd 2.1.5](https://github.com/containerd/containerd/blob/v2.1.5/internal/cri/server/container_execsync.go),
exec starts from the stored OCI process specification, changes argv/terminal
settings, and waits for that exec process. It does not inherit the current
PID 1's reduced credentials. These facts make a transient privilege-dropping
helper workable and make a plain translation of `docker exec` insufficient.

A root UID with no capabilities cannot select an unrelated UID. Conversely,
Linux can select the required UID/GIDs and permanently remove the child's
permitted, effective, inheritable, ambient and bounding capabilities. This is
the standard [capability](https://man7.org/linux/man-pages/man7/capabilities.7.html)
and [no-new-privileges](https://www.kernel.org/doc/html/latest/userspace-api/no_new_privs.html)
mechanism, not a new privilege model invented by Spacesuit.

An init container alone cannot handle ongoing immutable attachment delivery,
result-drop freezing, runtime package updates or the primary's private root
filesystem. A permanent root sidecar would add a process/container and require
sharing or rearranging those filesystems. Neither is needed for execution.
[`postStart`](https://kubernetes.io/docs/concepts/containers/container-lifecycle-hooks/)
is also unsuitable as the setup barrier: Kubernetes can run it concurrently
with the container entrypoint.

## Trusted execution versus workload authority

The Kubernetes primary is configured for UID/GID 0 so API exec can enter the
trusted helper. Its OCI capability set is the fixed administrative set below,
plus only additional capabilities explicitly present in a supported workload
plan. Start from `drop: [ALL]`; never inherit the runtime's default capability
set. In particular, no implicit `NET_RAW` is permitted.

| Administrative capability | Sole required use |
|---|---|
| `SETUID`, `SETGID` | Select the exact numeric process identity and supplementary groups |
| `SETPCAP` | Remove capabilities from the child's bounding set |
| `CHOWN` | Establish the specified ownership of copied inputs and prepared paths |
| `DAC_OVERRIDE` | Perform authorized file transfer/inspection across workload-owned private directories |
| `FOWNER` | Set the specified permissions on an existing file owned by the workload |

These six capabilities are **trusted execution authority, not an agent grant**.
They are observed and reported separately from workload authority; a Pod-level
capability inspection alone is insufficient. This distinction must be explicit
in the Kubernetes provider observations and the plan-to-provider mapping before
implementation. It does not reinterpret Docker's existing inspection predicate.

The helper has four bounded roles:

- **Bootstrap:** create only the fixed non-secret bootstrap paths, then select
  an internal bootstrap UID/GID distinct from UID 0 and the runtime identity,
  clear supplementary groups and all capability sets, set `no_new_privs`, and
  exec `tini` plus the admission supervisor. Freeze this numeric bootstrap
  identity in the prepared realization; it is not a project-configured account
  or a new authorization principal. Bootstrap reads no shell startup files.
- **Workload execution:** set the resolved numeric UID/GIDs, working directory,
  environment and exact workload security plan; remove every administrative
  capability not explicitly granted to that workload, including from the
  bounding/inheritable/ambient sets, before any project executable runs.
- **Administrative files:** keep only the file capabilities required for the
  specific typed operation, set `no_new_privs`, and perform the bounded file
  effect in the static helper. Never run a shell, project hook, loader from a
  writable location or arbitrary argv while holding administrative authority.
- **Inspection and signals:** validate the compute/process identity; reduce to
  the target process identity before signalling. An identity mismatch is a
  conflict, not permission to signal a recycled PID. If safe targeted shutdown
  is impossible, use the existing whole-compute quiescence path.

All privilege-changing calls are checked; any failure ends that operation
before launching its target. The helper is neither setuid nor file-capability
marked. A workload calling the same binary inherits only its own credentials
and cannot acquire the administrative capability set. Clear ambient state and
unapproved descriptors/environment; do not consult project-controlled NSS,
shell or dynamic-loader configuration while privileged. Resolve named image
users to numeric identities during preparation, not through an elevated shell.

The helper and bootstrap binaries are placed in one read-only mount at a
reserved root-level path, `/.spacesuit-runtime`, which project projections
cannot replace. A single credential-free init container copies the pinned,
verified release binaries into an `emptyDir`; the primary mounts it read-only.
The init container runs no project code, has no API token and mounts neither
workspace nor Codex home. It uses the existing release base image, not another
product service/image line. The privileged helper must be static; its execution
must not load libraries or configuration from the writable project filesystem.
This protects future API exec after an explicitly authorized root workload has
modified its own root filesystem. An ordinary writable image path is inadequate.

The bootstrap identity also protects the supervisor's stdin descriptors from a
capability-free root workload: root without the relevant capabilities cannot
impersonate that UID or bypass [proc/ptrace access checks](https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html).
The supervisor additionally disables dumpability. The verified strong workload
floor remains zero capabilities and `no_new_privs`; broader plans retain their
existing containment eligibility result. Kubernetes baseline rejects
`debugging.sysPtrace`, privileged containers, host namespaces, enforcement
administration and grants outside the closed set below. Do not silently strip
a requested grant or label a conflicting plan supported.

No Kubernetes credential, hosting kubeconfig, engine socket or administrative
listener enters the primary. API exec/attach belongs only to the existing
trusted Controller and owner administration; workload accounts receive neither.

## Privilege-mode mapping

| Existing request | Realization |
|---|---|
| `none`, restrictive runtime baseline | Declared non-root workload identity, `no_new_privs=1`, all five capability sets empty; no working sudo elevation |
| `direct-root`, restrictive runtime baseline | Workload UID 0, still `no_new_privs=1` and all five capability sets empty; root does not imply network administration or bootstrap authority |
| `passwordless` | Declared workload user plus the image's existing sudo policy; requires explicitly permitted privilege escalation and the needed requested capability bounding set. Do not inherit the helper's six capabilities as that grant |
| `passwordless` with `noNewPrivileges: true` | Reject as an unrealizable elevation request before effects; do not claim sudo works or silently clear the flag |
| Explicit runtime capability grants | Support qualified subsets of `AUDIT_WRITE`, `CHOWN`, `DAC_OVERRIDE`, `FOWNER`, `FSETID`, `KILL`, `NET_BIND_SERVICE`, `SETFCAP`, `SETGID`, `SETPCAP`, `SETUID`, `SYS_CHROOT`; preserve the exact requested set. All other additions fail preflight |
| Privileged, host namespaces, raw node/runtime access, unconfined seccomp | Remain outside this Kubernetes baseline; no implicit substitute |

Set container `allowPrivilegeEscalation` to the inverse of the approved workload
`noNewPrivileges` value; a child cannot clear an inherited no-new-privileges bit.
The bootstrap and administrative-file roles independently set it even when an
explicitly broader workload plan permits elevation. In a qualified image,
passwordless UID transition can use the expressly requested `SETUID`/`SETGID`
bounding set; requested root filesystem operations may need additional explicit
file capabilities. Prove the requested operation, not just `id -u`.

The supported additions are within [Kubernetes Pod Security Baseline](https://kubernetes.io/docs/concepts/security/pod-security-standards/); `MKNOD`
is excluded because this package does not support device authority. A requested
set still needs the matching resolved seccomp profile and qualification; no
broader runtime profile is substituted. The initial verified-strong execution
cell is the zero-capability workload, as in the existing Docker strong path.
An otherwise eligible but unqualified combination is unsupported, not silently
reclassified as verified or stripped of its requested authority.

Disabling no-new-privileges already produces
`UnconfinedOrUnverifiableRuntimeControl` in the shared containment compiler.
Q2 preserves that rule. Passwordless operation in an expanded-authority plan
must not be advertised as verified strong containment. Direct root with the
restrictive floor is a distinct case and must retain its negative tests.

## Startup, admission and restart

1. The shared Controller validates the complete plan and records its intent.
   The Kubernetes adapter creates the owned network isolation and storage
   before starting the primary. API acceptance alone is not admission evidence.
2. The trusted bootstrap runs with project entrypoints, hooks, credentials in
   transit, SSH, tools and app-server execution withheld. Previously retained
   credential files may already exist on the Codex-home claim; no workload code
   can consume them during bootstrap. The init container never mounts them.
3. The supervisor creates a fresh random boot nonce in memory on every container
   start. Its API-attach hello binds that nonce, the prepared plan and the
   kernel-observed PID-namespace/init-process identity. The Controller binds
   these to the exact namespace/Pod UID, container ID, image ID and environment
   generation. A retained status file is never admission authority.
   The boot nonce is a provider observation of this physical incarnation, not a
   second logical environment ID, admission epoch or journal. Pod status may lag
   a restart: compare live bootstrap/helper observations, and do not treat an
   unchanged Pod name, Pod UID or stale `containerID` as continuity. Keep an
   unconfirmed container-ID observation explicitly unverified until it converges;
   never use it in place of the live boot binding to authorize an effect.
4. The shared admission path verifies the target's actual isolation, identity,
   mounts, seccomp prerequisite and trusted probe results. Only then does it
   send `open` for this boot nonce and the existing fresh admission epoch.
   A different nonce/plan/epoch, duplicate open or malformed frame is rejected.
5. The shared setup sequence performs the current workspace/projection/hook/
   SSH/app-server work through backend effects. Before executing a mutating
   helper request, the adapter binds its exec stream and helper hello to the
   admitted boot, checks the current Pod/container observations, and sends the
   operation only over that same stream. The helper verifies the expected
   init-process/PID-namespace binding before acting, using its own namespace
   descriptor and the init process's public start-time field; this does not
   require granting SYS_PTRACE. Never reconnect and replay
   a command against whichever container now occupies the Pod name.
6. Application Ready follows actual app-server/session checks. An open bootstrap
   gate or successful exec acknowledgement is not application readiness.

Use Kubernetes `stdin: true`, `tty: false` and the API `pods/attach` stream for
admission. Add only the required `get/create` attach subresource access to the
Controller's workload-namespace role; it conveys no workload API authority.
The [documented stdinOnce behavior](https://kubernetes.io/docs/reference/kubernetes-api/core/pod-v1/#Container)
does support a lease channel. The previous assertion that stdin leasing cannot
fit Kubernetes was too broad.

- **Default allow:** one-time admission, `stdinOnce: false`. Already-admitted
  healthy work survives Controller/stream disconnection. A later Controller
  connection queries the same in-memory boot identity before further effects.
  No perpetual heartbeat dependency is added to ordinary work.
- **Strong mode (Q10):** the same boot handshake plus the current short lease,
  `stdinOnce: true`; close, EOF, stale/invalid input or three-second expiry exits
  the supervisor and primary. The kernel guard must deny independently when
  health fails. This is the execution mechanism, not a claim that Kubernetes
  strong networking is implemented or qualified.

Kubelet's automatic restart is allowed to restart **only this closed
bootstrap**. Every new container instance gets a new nonce and repeats
admission. It must not replay a prior open, launch hook, app-server turn or task.
Stop still expresses replicas zero through the shared lifecycle path. An
unexpected death or Pod replacement reports interrupted work; normal stop and
update first use the existing app-server quiescence sequence. Unknown old
execution/storage ownership remains subject to the separate fencing contract.

The Kubernetes supervisor mode consumes DNS from the approved Pod/network plan;
it must not overwrite it with Docker's native resolver address. The existing
Docker supervisor mode, its default argv, resolver behavior and lease remain
unchanged. Any refactoring of common parsing must preserve those semantics and
pass the existing native contract and live network tests.

## Long-lived processes, files and updates

The Kubernetes helper implements detached spawn with fork/setsid, explicit
stdio handling and a close-on-exec startup acknowledgement. It clears the
parent-death linkage for a detached child, closes API-stream and unrelated
descriptors, and returns only after exec success or a concrete error. SSH and
the app-server become children reaped by `tini`. They do not depend on an open
Kubernetes exec connection. Do not use a background shell with inherited
stream descriptors: containerd's documented implementation waits for exec I/O
to drain and can otherwise keep that request alive indefinitely.

Return the current boot binding and process identity, including PID/start time,
runtime artifact identity and the existing app-server/socket selection. Use
pidfds where available for identity-safe signalling. The shared Controller
handles lost acknowledgements by observation before retry, detects a conflicting
or duplicate process, and owns repair/update decisions. The helper never
auto-restarts Codex or repeats a turn. Its receipt is followed by the existing
real SSH/app-server readiness checks.

The fixed protected `/.spacesuit-runtime/exec-helper inspect-primary` role
returns `PrimaryProcessObservation` from the provider schema over that same
boot-bound stream. It performs bounded read-only process/executable inspection
under the authority already defined here; it adds no capability. Inaccessible
or unstable identity is incomplete, never an inferred count. Tests require one
complete matching PID/start-time/artifact tuple and a real session handshake;
Pod readiness, generation fields and process-name matches cannot establish it.

Share file staging, allowed destination/type/mode/ownership rules, byte/digest
limits, atomic publication, cleanup and result-collection logic. Docker may use
its engine copy operation; Kubernetes streams bytes to/from the fixed helper.
The helper must reject traversal, symlink substitution, device paths and
replacement of its own protected mount, and use descriptor-relative file
operations for paths that a workload can change. No file-transfer sidecar,
general root shell service or retained transfer store is introduced. Existing
native admin framing, including its 384-MiB bound, travels over streaming exec;
it is not one ConfigMap, Secret, URL, argv value or WebSocket frame. Keep current
total limits and add bounded transport chunks/backpressure.

## One development seccomp policy

The current source is
`crates/spacesuit-provider-docker/policies/development-seccomp.json`. Its
`archMap`, `includes` and `excludes` are Docker/Moby extensions. The pinned
[Moby loader](https://github.com/moby/profiles/blob/245180c51918481c0525424b3ee025d2b435d46c/seccomp/seccomp_linux.go)
resolves architecture, capability and minimum-kernel conditions. The
[containerd localhost loader](https://github.com/containerd/containerd/blob/v2.1.5/contrib/seccomp/seccomp.go)
instead decodes an OCI `LinuxSeccomp` document. Copying the source unchanged can
lose conditional meaning; it is not a valid portability strategy.

Move the authored policy into the shared runtime-security code without changing
its content or Docker's resulting behavior. A small deterministic shared
renderer resolves its conditions for the frozen architecture/capability/kernel
cell and emits strict OCI JSON. Keep names, arguments, actions, errno values,
architecture handling and conditional inclusion; reject unknown constructs.
There are no separately hand-maintained Docker and Kubernetes syscall lists.
The six administrative capabilities activate none of the existing source's
capability-conditional rules; that fact must remain a checked property.

Publish the amd64/arm64 resolved profiles with source and output digests. The
administrator installs them under the kubelet seccomp directory; Pods select
`seccompProfile.type: Localhost` and the exact digest-named relative path.
Schedule only onto the administrator-qualified node pool. Node admission to
that pool requires the matching profile bytes, runtime, architecture, user
namespace support and applicable LSM configuration. A filename or label alone
is not proof of its contents. No project-controlled label can confer trust.
Do not claim the Controller can read node files through a namespace-only role.

Missing or changed qualification prevents admission. Missing profile files
fail container creation, as documented by [Kubernetes seccomp](https://kubernetes.io/docs/reference/node/seccomp/).
Do not fall back to RuntimeDefault or Unconfined. Test real Codex
`workspace-write`, including successful in-workspace changes and denied writes
outside its granted roots, on every advertised cell. Allowing namespace/mount
syscalls does not grant administration of the original Pod or host namespaces.

This primary requires Kubernetes Pod Security **Baseline with these explicit
restrictions**, not a claim of Restricted compliance: its trusted API-exec
configuration is UID 0 with the listed administrative capabilities. Hub and
Controller keep their separate non-root/dropped-capability configuration.

## Strong networking and required evidence

No helper or supervisor replaces the external network guard. All primary
processes, including trusted bootstrap and transient administration, remain in
the same inventoried Pod origin. None receives network-enforcement authority,
a host namespace, a second network attachment or a hosting credential.
Kubernetes strong mode consumes the existing network-control plan, admission,
gateway/resolver and the two guards that [Q10](q10-strong-network-mode.md)
proposes. The Pod guard is installed by a separate trusted init container, the
only container in the Pod that ever holds `NET_ADMIN`; the node guard runs on
the node, outside the Pod. Qualified all-protocol IPv4/IPv6
default drop, anti-spoofing, DNS/SNI routing and health failure behavior remain
mandatory. Ordinary NetworkPolicy creation cannot establish those guarantees.

This Q2 choice needs no replacement of the startup/exec contract for strong
mode. Q10 owns the concrete enforcement mapping and its full evidence; a cell
that is not qualified for it rejects default-deny explicitly.
Docker's existing strong mode is retained now and remains a regression gate.

K05/K13/K17/K31 and the direct contract/security testcases must cover: exact
process identities and all capability sets; direct-root and supported sudo
cases; failure to regain ungranted authority; attempts to replace the protected
helper or access bootstrap stdin; real SSH/app-server detachment after stream
closure; lost spawn replies; updates and result-file operations; container
restart with Controller unavailable; stale-nonce replay and restart during an
exec handshake; seccomp absence/drift; actual workspace-write behavior; and
the unchanged Docker strong-mode negative suite. Broader privilege requests
must be rejected or reported with their actual eligibility, never weakened.

## Footprint and research evidence

Expected implementation delta: one Rust helper binary in Q1's shared runtime,
an explicit mode in the existing admission supervisor, the existing `tini`,
one short-lived init container and one read-only binary `emptyDir` per Pod,
and a small shared seccomp renderer/release artifact. No resident service,
sidecar, node daemon, operator, authentication store or extra durable volume is
added. The binary `emptyDir` is bounded to 16 MiB; the release declares the
exact file sizes/digests and checks their sum before Pod creation. It retains
only those binaries and is deleted with the Pod.
Temporary helper processes remain inside the environment's existing resource
limits. If the implementation exceeds this footprint, revisit the design.

Research used the existing local Docker daemon 29.8.1 on amd64, Linux
`6.18.40.1-microsoft-standard-WSL2`, containerd 2.3.5 and runc 1.5.1, and
existing images only. These are Docker-mediated Linux checks, not a CRI/Kubernetes
acceptance cell; the separately cited containerd source is pinned to 2.1.5.
Each Linux check used at most one disposable container, no network, no host or
user-data mount, no published port, a read-only root filesystem, 64 MiB memory,
0.25 CPU and a 32-process limit. Sudo checks additionally used a 1-MiB `/run`
tmpfs. No image was built or pulled, no cluster was changed, and no probe source
or raw evidence corpus was retained. All task-labelled containers were removed.

| Check | Observed result |
|---|---|
| UID transition with all capabilities dropped | Rejected with EPERM |
| Transition to UID/GID 1000 using only SETUID/SETGID/SETPCAP, then drop all sets and enable no-new-privileges | PASS; all five capability sets zero |
| Direct-root child with the same final restrictions | PASS; UID 0 with no retained capabilities |
| Restricted non-root child tries to return to UID 0 | Rejected with EPERM |
| PID 1 drops to separate UID 65532 with no capabilities; a new engine exec uses the stored OCI credentials | PASS; PID 1 stayed restricted, transient exec received the configured set, workload child again had zero capabilities |
| Capability-free root tries to access that bootstrap PID's stdin through proc | Denied |
| Existing Spacesuit image: explicitly permitted passwordless sudo with SETUID/SETGID and no inherited no-new-privileges | PASS for UID transition to root |
| Same sudo command with no-new-privileges enabled | Rejected by sudo |
| Existing seccomp capability conditions versus the six administrative capabilities | Empty intersection; no extra conditional syscall rule selected |

The generic transition checks used existing Ubuntu image ID
`sha256:4fbb8e6a8395de5a7550b33509421a2bafbc0aab6c06ba2cef9ebffbc7092d90`.
The sudo checks used existing Spacesuit base image ID
`sha256:8f927adb9a10cce962d2b1999d75bc56fc05c94554e22015137e54e44ae79238`.
An initial attempt to use that image's `setpriv` was unsuitable: it is the
BusyBox variant and lacks the required UID/bounding-set options. The proposal
therefore does not depend on a nonexistent tool feature in the product image.

These observations establish the relevant Linux mechanisms and complement the
pinned Kubernetes/containerd source. They do **not** claim that the proposed
helper, Kubernetes startup, detached app-server, protected mount, full root
file workflow or strong CNI has passed implementation qualification. Those
specific assertions remain mandatory tests of this selected design, not an
unanswered choice of mechanism or permission to weaken a requirement.
