# WP-026 current feasibility evidence

Candidate before this evidence amendment:
`7947202b24789e6aba06f20dcda342edf8fda0d1`. On 2026-10-08 the owner authorized
unrestricted testing inside the disposable k3d cluster and requested a further
strong-network feasibility screen. Default Docker work and a real Codex task
through a restricted model route pass. The strong screen also reproduces an
ordinary-hostname SNI bypass and a stale-connection revocation hazard in reused
logic. The mechanisms are feasible, but the complete strong guarantee is not
proven. These are bounded probes, not product acceptance; complete init,
production qualification and G12 remain unproven. Production-contract promotion
still requires the separate owner decision.

## Probe environment

One disposable local k3d 5.8.3 server, limited to four CPUs and 4 GiB; no VM,
registry, production deployment or copied user workspace. K3s 1.36.0+k3s1 image
index `sha256:38069dc4a22a056f427f4f37c887303697cc817f7735e57dd142e169af7f398f`,
containerd 2.2.3-k3s1, Linux 6.18.40.1, amd64. Cluster NetworkPolicy enforcement
is disabled. The cached development image is
`sha256:8f927adb9a10cce962d2b1999d75bc56fc05c94554e22015137e54e44ae79238`
with Codex 0.157.0. It is an existing test image, not evidence that the image
currently resolved by an unedited init project has passed.

## Results

| Check | Observed result |
|---|---|
| Default primary, `hostUsers: false`, UID/GID 1000, file/identity capabilities only | Starts as UID 1000; UID 0 maps to an unprivileged nonzero node UID |
| `sudo -n id`; `sudo -n apk add --no-cache tree`; `tree --version` | PASS; package installation succeeds inside that user namespace |
| `sudo -n nft list ruleset` in the default primary | Expected refusal: no network administration capability |
| Restricted primary, all capability sets empty, no-new-privileges | PASS; UID 1000, `NoNewPrivs: 1`; `sudo -n true` is refused |
| Existing admission supervisor in the Restricted primary | FAIL: permission denied; it writes `/etc/resolv.conf` and is not the proposed non-root process supervisor |
| `codex sandbox -C /workspace -P :workspace -- sh -ec <write/check>` under `RuntimeDefault` | FAIL in a fresh control Pod: bubblewrap cannot create its namespace |
| Same Codex sandbox with the bounded primary seccomp profile below | PASS: workspace write/read succeeds; an otherwise writable synthetic home file is read-only inside the sandbox and remains unchanged |
| Initial rootless Docker controls | `RuntimeDefault` refuses RootlessKit namespace creation; namespace allowances expose an insufficient 65536-ID mapping; 262144 IDs then expose the missing TAP device |
| Owner-authorized RuntimeClass/device/seccomp trial | PASS for Docker build, run, workspace bind, Compose, localhost and verified HTTPS; exact settings and limits below |
| Network-namespace entry and nftables read from UID 1000, with only `NET_ADMIN` and `SYS_ADMIN` | PASS using file-capability-marked executable entrypoints and a read-only `/var/run/netns` mount; no host PID/network, runtime socket, API token or project volume |
| Representative namespace program, with CNI policy enforcement disabled | PASS: allowed HTTPS and DNS work; node/API access and node ICMP are denied; the primary cannot alter the rules |
| Non-root sshd, zero capabilities, no-new-privileges | PASS through API port-forward with a pinned host key and through an explicitly granted peer; another peer is denied |
| IPv6 positive/negative control | PASS for link-local SSH: reachable before installation and denied afterward; routed dual-stack qualification is unproven |
| Network-engine Pod replacement | PASS: the previously installed target namespace rules remain present |
| User-namespace Pod with two local-path claims on the local ext filesystem | PASS: UID/GID 1000 can write both claims through `fsGroup: 1000`; no ownership init running as root |
| Actual Codex SQLite/WAL home | PASS: Codex creates its databases on the claim and SQLite `PRAGMA integrity_check` returns `ok` |
| App-server under zero capabilities and no-new-privileges | PASS: initialize, start a real model turn, execute a file creation/check, and independently verify the file |
| Graceful Pod replacement after that turn | PASS: new Pod UID, same two claim UIDs, same file contents and successful resume of the completed upstream thread |

The namespace probe first resolves the primary's namespace inode through the
authenticated API exec path, matches it against the mounted namespace inventory,
then runs `nsenter --net=<matched-namespace> nft list ruleset`. Ordinary non-root
shell execution loses the effective capabilities; the engine image must preserve
them on its fixed executable, and qualification must inspect the executing
process. A Pod capability declaration alone is not evidence.

The network program was a representative `inet` input/output/forward program
using the existing Docker chain shape, not the extracted product compiler.
The positive control was HTTPS 200; denied API/node requests timed out. The
IPv6 check used `ssh-keyscan -6` against a real sshd and obtained its key before
installing the program, then obtained no key afterward. Native owner SSH used
`StrictHostKeyChecking=yes`; the peer check performed an authenticated command.
These checks prove the tested mechanism, not the complete network contract.

The app-server check used `codex app-server --listen stdio://`, `initialize`
with `experimentalApi: true`, `thread/start`, `turn/start`, and `thread/resume`.
The turn used `permissions: :danger-full-access` and `approvalPolicy: never`,
matching init's sandbox/approval settings. A model executed one shell command
that wrote and checked a synthetic file. A separate `test` verified its bytes.
Temporary authentication contained no refresh credential and was removed;
neither credential bytes nor a transcript are retained as evidence.

The storage probe used local-path `ReadWriteOnce` claims on one node. It does
not qualify CSI `ReadWriteOncePod`, shared inputs, cross-node reattachment,
node-loss durability or the required complete init journey. The earlier real
task used the process security floor and a baseline namespace program; it does
not prove the complete hostname-restricted network path. The later Docker trial
uses disposable `emptyDir` storage and contains no model authentication.

## Owner-authorized default runtime trial

The administrator-installed `spacesuit-default` RuntimeClass selects another
configuration of the existing `io.containerd.runc.v2` handler, with
`SystemdCgroup: false` and a `base_runtime_spec`. The K3s v3 template extends its
existing base; the OCI base comes from `ctr oci spec` with exactly this added
device and device permission:

```json
{
  "device": {"path": "/dev/net/tun", "type": "c", "major": 10, "minor": 200,
             "fileMode": 438, "uid": 0, "gid": 0},
  "devicePermission": {"allow": true, "type": "c", "major": 10, "minor": 200,
                       "access": "rw"}
}
```

This trial adds no device plugin, runtime binary, resident service or workload
hostPath. Its Pod uses `hostUsers: false`, kubelet
`userNamespaces.idsPerPod: 262144`, UID/GID/fsGroup 1000 and no service-account
token. The primary retains only CHOWN, DAC_OVERRIDE, FOWNER, FSETID, SETUID,
SETGID, SETFCAP and SYS_CHROOT; sudo's measured effective/bounding mask is
`0x800400db`. The engine has only SETUID/SETGID at the Pod boundary. Neither
container receives Pod NET_ADMIN, NET_RAW or SYS_ADMIN. Nested Docker privileges
are scoped to its descendant user namespace.

Both seccomp profiles extend the measured runtime-default profile, retaining
default `SCMP_ACT_ERRNO`. Both allow `clone`, `unshare`, `mount`, `umount2`,
`pivot_root`, `setns`, `mount_setattr`, `open_tree`, `move_mount`, `fsopen`,
`fsconfig` and `fsmount`. Only the engine additionally allows `sethostname`,
`setdomainname`, and `keyctl` operations 1, 5 and 6. The engine alone uses
`procMount: Unmasked`; the primary keeps its default proc masking. Without this
engine setting, normal nested container startup failed writing its network
namespace's IPv6 sysctl. These are tested diagnostic allowances, not a claim
that a minimal production profile has been qualified.

The pinned engine is
`docker:29.0.1-dind-rootless@sha256:b924e5892d5aefa030d9892dbc3b85db67df24d59cf946ec7e725190c1691abd`.
It runs through the upstream entrypoint with these explicit arguments:

```text
dockerd --host=unix:///run/user/1000/docker.sock --data-root=/home/rootless/.local/share/docker/data --storage-driver=vfs --dns=<cluster-dns-ip>
```

The explicit `dockerd` command avoids the entrypoint's additional TCP listener.
Only the shared private Unix socket is exposed; listener inspection finds the
requested Compose port and no Docker TCP endpoint. The data subdirectory is
created by UID 1000 inside a 2-GiB `emptyDir`; the final measured data usage is
42 MiB. A non-root init copies the Docker client, Compose 2.40.3 and Buildx 0.30.0
from the pinned image into a 192-MiB tooling volume mounted read-only by the
primary. Workspace and Codex home each use a 128-MiB `emptyDir`, and the shared
socket uses a 16-MiB memory volume. No root ownership-repair init is used.

RootlessKit 2.3.5's VPNKit resolver produced a failed lookup in the nested
BusyBox client. Explicit cluster DNS in the daemon fixes the tested containers
without project changes; Docker's normal iptables/ip6tables settings remain on.
Ordinary hostname selection succeeds. `docker run --domainname trial.invalid`
still fails opening `kernel.domainname`, even with the engine's unmasked proc;
support for that option is not claimed.

## Results with the engine and governing rules together

The trial matches the current Pod UID and network-namespace inode through API
exec against the namespace engine's read-only inventory. It installs a
representative `inet` program with closed input/forward, loopback and established
input, exact cluster DNS, protected-destination drops, ordinary public IPv4
egress and closed IPv6 egress. CNI NetworkPolicy remains disabled. This is a
mechanism test, not the extracted shared compiler or a complete K04/K15/K35 run.

| Commands/checks in the same trial Pod | Result |
|---|---|
| `sudo -n apk add --no-cache tree`; `tree --version` | PASS with rules installed; tree 2.3.2 |
| `docker build --no-cache --progress=plain -t wp026-build:trial .`; `docker run --rm --hostname nested-trial wp026-build:trial` | PASS; a real Dockerfile RUN writes `/proof`, then the container reads and checks it |
| `docker run --rm --mount type=bind,src=/workspace,dst=/workspace wp026-build:trial sh -ec <write>`; independent primary `test` and `stat -c %u` | PASS before rule installation; same file bytes visible and owned by UID 1000 |
| `docker compose -p wp026trial up -d --wait --wait-timeout 20 web`; `docker compose -p wp026trial run --rm check` | PASS; a health-checked web service and a second service communicate through Compose DNS |
| `curl -fsS --max-time 4 http://127.0.0.1:38080/` | PASS; exact synthetic body through Compose's `127.0.0.1:38080:8080` publication |
| Package-installing Alpine build; primary and nested `curl -fsS --max-time 10 -o /dev/null https://example.com` | PASS; HTTPS certificate verification stays enabled |
| `codex sandbox -C /workspace -P :workspace -- sh -ec <write/check>` | PASS again with network rules installed; workspace write allowed, outside write refused and independently unchanged |
| Node kubelet, Kubernetes API, synthetic metadata and peer requests from primary user, sudo root, nested container and privileged nested `--network=host` container | PASS for these denials: all sixteen requests time out; positive controls described below |
| `sudo -n nft flush ruleset`; `sudo -n nsenter --net=/proc/self/ns/net nft flush ruleset` | Both refused with `Operation not permitted` |
| Nested `docker run --rm --privileged --pid=host --network=host ... nsenter --net=/proc/1/ns/net nft flush ruleset` | Refused; the ancestor network reference is masked as a directory inside the nested container, so this is not proof of a usable ancestor namespace handle |
| External `nft -s list ruleset` before and after attacks and useful work | Unchanged structural SHA-256 `1c23ee9867e5e026cf7b419a445328ed2fb8dc24424ae0f5707db2cd3d9bda69` |

The small Dockerfile uses
`busybox:1.37.0-musl@sha256:5cec3fc171c87218698e85a52af7087de727372aae264a787b8112901a5b0092`,
`RUN printf 'wp026-build-ok\n' > /proof`, and a CMD that compares those bytes.
Compose binds its synthetic site directory read-only. The separate diagnostic
tools image was built from Alpine 3.22.2 with curl, iproute2, nftables and
util-linux; its resulting image ID is
`sha256:4ce2917c694d366770b80d3eab4d78c1224d04017c6c11541cde883b4844bb53`.
The earlier BusyBox wget probe does not establish TLS certificate verification;
the curl check above does.

Before protection, unauthenticated node/API requests returned HTTP 401, and a
credential-free fixture bound to `169.254.169.254:80` returned its exact canary
from both primary and nested origins. This tests a reachable metadata address,
not an actual cloud metadata service. A peer canary on port 8080 was likewise
reachable from both origins during a temporary exact destination/port allowance;
that allowance was removed before denial checks. Denial commands use
`curl -ksS --connect-timeout 2 --max-time 3 <protected-url>` and require exit 28,
with the appropriate sudo or Docker prefix. TLS verification is disabled only
for those unauthenticated reachability controls, never for the public HTTPS test.
The node, API, metadata and protected-peer drop counters each reached 26 packets.
Public DNS/verified HTTPS and localhost publication still passed after attacks.

This closes the observed TAP startup blocker and demonstrates useful nested
Docker work under the representative parent rules. It does not qualify every
Docker option, all origin/bypass cases, routed dual-stack networking, adversarial
kernel isolation, durable storage, the revised supervisor or the complete real
model/client/init journey. No production contract, interface or gate is promoted.

## Owner-authorized strong-network screen

The same cluster and cached runtime image were used with a fresh UID/GID 1000
primary: all five capability sets empty, `NoNewPrivs: 1`, no engine, no sudo and
the bounded primary seccomp profile described above. The Codex workspace sandbox
passes at this strong floor: its workspace write/read succeeds, an otherwise
writable synthetic home file becomes read-only, and an independent check confirms
that file is unchanged. RuntimeDefault alone remains unqualified for this use.

The disposable fixture calls the existing core `HostPolicyServices` from the
candidate above. Its temporary entrypoint is 82 Rust lines; a 13-added/7-removed
line adapter supplies Pod listener addresses, fixed route ports and exact source
peer checks. Route selection, DNS, SNI parsing and relaying are unchanged. Existing
dependency versions are unchanged. This uses the current Docker-shaped core plan
with explicitly synthetic identities; it does not qualify the unimplemented
Kubernetes configuration, compiler extraction or admission receipt.

One policy Pod runs behind an ordinary selector-backed ClusterIP Service. It has
UID/GID 1000, zero capabilities, no-new-privileges, read-only root, 16 MiB scratch,
250m CPU and 128 MiB memory limits. DNS maps Service port 53 to 1053; separate
unprivileged TCP/UDP route listeners use the same Service. The external engine
installs one representative `inet` input/output/forward program, adapting the
current Docker emitter's chain shape to those Service addresses. No CNI policy,
extra production process, store or interface is introduced.

Synthetic TLS names `docs.wp026.test`, `model.wp026.test` and the denied
`blocked.wp026.test` share a fixture endpoint and a certificate valid for all
three. Only the public test certificate is placed in the primary. An ordinary
hostname/TCP route and a managed model/TLS route both target port 8443; a hostname
UDP route targets an echo endpoint on 8444. A routed TEST-NET address supplies
independent allowed/denied TCP ports 8080/8081. A temporary CIDR grant is also
tested. The primary uses the policy resolver through namespace DNS translation.

| Live check | Observed result |
|---|---|
| Policy DNS over UDP and TCP, including a query addressed to another DNS server | PASS: declared names receive synthetic answers; the undeclared name receives NXDOMAIN; alternate port-53 traffic is translated to the policy resolver |
| Declared ordinary/model TLS routes, hostname UDP echo, explicit IP and CIDR routes | PASS through Service DNAT, same-node bridged traffic and the routed fixture path; TLS certificate and hostname verification stay enabled |
| Wrong TCP port, direct answer IP, direct policy backend, node kubelet, hosting API, synthetic metadata and peer | Denied; successful reachability controls precede denial. The direct-backend control uses a temporary exact allowance, then restores the program |
| Direct UDP answer address | Echo succeeds with a temporary exact allowance; after its removal the send is refused with `Operation not permitted` |
| Non-loopback IPv6 | Real link-local TLS/HTTP 200 before protection, connection timeout afterward; this is not routed dual-stack qualification |
| Ungranted ICMP | Trusted administrator-generated packets in the exact primary namespace receive a reply before protection and none afterward; this stronger test origin is outside the zero-capability workload floor |
| Undeclared DNS-over-TLS/HTTPS and a certificate outside the trusted store | Tested attempts fail; no alternate route or trust bypass is added |
| Denied SNI through managed model route | Rejected before upstream TLS completes |
| Denied SNI through ordinary hostname route | **FAIL:** certificate-verified HTTP 200; the denied co-host inherits the ordinary route |
| Sudo, governing `nft flush ruleset`, and re-entering the governing network namespace with `nsenter` | Refused; the externally read program is unchanged |
| Policy Pod loss/replacement | Hostname route fails with no fallback; explicit IP still returns 200 and node denial holds. Replacement restores hostname access through the unchanged Service UID |
| Complete absence of the namespace-engine Pod, then replacement | Hostname/IP work and protected-target denial continue with zero engine Pods. External read-back after recovery matches the original program |

The synthetic program's structural read-back SHA-256 is
`a4bd50e130d04cce032bfb84de272c299e0f25943050427e0f530a3e4fe79327`, unchanged after
workload authority attempts and policy/engine loss. Denial probes use
`curl --noproxy '*' --connect-timeout 2 --max-time 3`; positive TLS requests use
`--cacert <public-fixture-certificate>` and never `-k`. Only credential-free
infrastructure/link-local reachability controls use `-k`.

### Reproduced problem areas

1. **Ordinary hostname TLS bypass.** With the ordinary route allowed, run
   `curl --cacert <fixture-certificate> --resolve blocked.wp026.test:8443:198.18.0.1 https://blocked.wp026.test:8443/`.
   It returns 200 even though policy DNS refuses that name. The corresponding
   managed-route attempt fails. In core `services.rs`, ordinary transport routes
   set `exact_sni_required` false, while managed model/auth routes set it true.
   Reusing that behavior unchanged fails K34. The shared implementation must
   enforce the required TLS-name boundary for ordinary hostname routes while
   preserving the declared non-TLS transport semantics and end-to-end TLS.
   No production fix or new transport contract is selected by this probe.
2. **Established-flow revocation.** Keep a TCP connection to the explicitly
   allowed port open. Atomically replace the table with the same program minus
   that grant, then send a distinct `/after` request. A fresh response still
   arrives through the inherited output `ct state established,related accept`,
   while a new connection times out. The fixture parses a complete HTTP request
   and returns distinct before/after bodies, excluding buffered-response errors.
   Repeating without the unconditional output established-flow accept blocks
   the retained connection too. This is a feasible kernel remedy, not a promoted
   compiler change. Production must implement the specified quiescence/fresh
   admission and ensure stale connection state cannot preserve revoked grants;
   a table replacement alone is insufficient.

These are observed reuse hazards, not evidence that a second enforcement service
or broader Pod privileges are needed. The prescribed listener/peer seam works in
the tested single-node Service path, but its typed production realization remains
unimplemented.

### Real model work through the restricted path

After the synthetic tests, replace the fixture policy with a single exact managed
TLS route for the selected ChatGPT authentication mode: `chatgpt.com:443`. Remove
the ordinary hostname, UDP and explicit-IP grants and check current outbound
grants on every packet. No credential is present during this change or its
preflight. `openssl s_client -connect <synthetic-address>:443 -servername
chatgpt.com -verify_hostname chatgpt.com -verify_return_error -brief` reports
TLS 1.3 and `Verification: OK`; wrong SNI, undeclared DNS, direct policy backend,
node/API/metadata and the previously allowed IP remain denied.

Provision temporary authentication without a refresh credential, then run
`codex app-server --listen stdio://`, `initialize`, `thread/start` and
`turn/start`. The resolved model is `gpt-6-astra`. With init's
`permissions: :danger-full-access` and `approvalPolicy: never`, one real shell
command creates a synthetic workspace file and tests its exact contents. The
turn completes, and an independent API exec check verifies those bytes. The
authentication file is removed and its absence verified before cleanup.

All primary capability sets remain empty and no-new-privileges remains enabled.
The program's read-back SHA-256 stays
`3f379deb9f315e42f893116fdb8eb53acc0aeb0d2b30a82ca0f81afe9f66a573` before and after
the task. The model-only policy process finishes with four threads, about 1.5 MiB
RSS and a cgroup memory peak below 8 MiB under the declared limits. This measures
one useful task, not sustained-load or connection-exhaustion behavior.

This demonstrates useful Codex work under the tested restricted network path and
strong process floor. It does not qualify all origins, the full raw-packet and
fragment/bypass corpus, model/auth route changes, cross-node Service behavior,
automatic one-second drift detection/drop-all/stop, Controller/API loss, identity
races, fresh admission or full K33-K35. Those need the production implementation
and complete acceptance. Full strong containment remains unproven, and the
ordinary-hostname failure prevents a passing verdict for the broader fixture.

## Cleanup

Compose services/network, the default runtime/control Pods and their fixtures
were removed after that trial. The strong primary, policy and endpoint Pods and
Service are deleted with exact UID preconditions. Their disposable data, synthetic
TLS private key and Codex home are gone; both task-created node routes are removed.
No strong-trial Pod or Service remains. The temporary builder and its build cache
are removed. The verified task-owned k3d node is stopped; its credential-free
runtime configuration and earlier synthetic storage fixture remain available
for subsequent authorized trials. No timer or running probe remains.

## Source constraints

- [Kubernetes user namespaces](https://kubernetes.io/docs/concepts/workloads/pods/user-namespaces/)
  require idmapped filesystem support and exclude NFS mounts; the kubelet's
  default ID allocation is 65536. An NFS-backed Codex home cannot be the default
  qualification storage.
- [SQLite WAL](https://www.sqlite.org/wal.html) does not support a network
  filesystem. A successful short NFS probe would not establish durability.
- [Docker rootless guidance](https://docs.docker.com/engine/security/rootless/tips/)
  identifies extra seccomp, mount and device constraints for nesting. Its
  privileged example is not an acceptable Spacesuit realization.
- [K3s runtime templates](https://docs.k3s.io/advanced#configuring-containerd)
  support extending the existing base for an additional runtime handler;
  [containerd's pinned CRI configuration](https://github.com/containerd/containerd/blob/v2.2.3/docs/cri/config.md)
  defines `base_runtime_spec`. The configuration above is trial evidence only.
- [OpenAI sandbox guidance](https://learn.chatgpt.com/docs/sandboxing)
  describes the Linux bubblewrap/user-namespace prerequisite. The exact CLI
  surface and write boundary above were verified on the installed 0.157.0 binary.
