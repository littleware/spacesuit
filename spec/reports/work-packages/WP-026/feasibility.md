# WP-026 current feasibility evidence

Candidate before this evidence amendment:
`8d1a6aa1710549dbe8d63a01f9eec1bc94558f7a3`. The owner authorized unrestricted
testing inside the disposable k3d cluster, required remediation and a fuller
strong-network screen, then directed investigation of mature packages in place
of the custom gateway. The two reproduced defects now have passing disposable
remedies: current-grant checks revoke retained traffic, and NGINX rejects the
denied TLS co-host through ordinary and managed routes. Real Codex work also
passes through NGINX and CoreDNS. However, that candidate fails an allowed
server-first TCP journey. A second, mitmproxy pass-through configuration preserves
that journey but admits a denied SNI in a TLS 1.3 retry. Complete admission and
automatic recovery are not qualified. The present strong contract has no passing complete
feasibility verdict. These are bounded probes, not product acceptance; complete
init, production qualification and G12 remain unproven. No production code or
contract is promoted by these results.

The subsequently approved inspected HTTP/HTTPS trial passes its bounded Squid
authority, certificate and protected-address checks. Cilium blocks direct
bypasses in the tested cell, but policy revocation preserves server data on an
established connection. Squid reload also preserves an existing response. Exact
gateway termination closes that stream, and recovery restores allowed HTTPS.
This is evidence for a different, provisional mode with disruptive revocation;
it does not satisfy or replace the present pass-through contract.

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

## Remediation and mature-package screen

The follow-up uses the same single-node cell and a fresh strong primary. All
traffic below is synthetic except the explicitly selected real model task.
An attempted temporary extension of the existing parser was abandoned when the
owner requested mature packages. It is not the selected production remedy.
The active packet firewall remains Linux Netfilter/nftables; Spacesuit supplies
its policy and lifecycle integration. DNS and TLS hostname selection require
additional application-protocol behavior beyond an IP/protocol/port filter.

### Package candidate and footprint

The live replacement uses upstream NGINX **1.30.5** with its stream access,
TCP/UDP proxy and `ssl_preread` modules, plus CoreDNS **1.14.6** with `acl` and
`file`. NGINX maps the exact route's SNI and detected TLS version to a fixed
upstream; unknown names have no upstream. Ordinary routes additionally permit
detected non-TLS bytes. CoreDNS serves one closed root zone containing only the
synthetic A records, with no forwarding. Both accept only the primary's bound
source address. The upstream code is unchanged and no new production Rust,
dependency, service API or policy format is introduced.

The image indexes are
`nginx:1.30.5-alpine@sha256:0985e772fb9f729e6fa0980da05fca5d9c468e870eed43071545afa9d2e27d94`
and
`coredns/coredns:1.14.6@sha256:900f9c109f7a33545d3c811516e8376df9019147b750f5ce3e254468769176ea`.
The CoreDNS image initially fails execution under an empty capability bounding
set because its executable carries a file capability. A disposable packaging
copy removes that capability without changing the binary, yielding image
manifest `sha256:6d97c8c298ef1dd93ab227c93d358f6418fbeb5a5372af12d86ccaf3408937c3`.
It then starts on port 1053 with UID/GID 1000, all five capability sets empty
and no-new-privileges. NGINX meets the same floor. Failed-start probes were
discarded, not counted as denials.

One policy Pod contains the two containers, an NGINX master/worker and CoreDNS,
with read-only roots, immutable configuration and 16 MiB scratch. Combined
requests remain 50m/64 MiB and limits 250m/128 MiB. After one real model task,
container cgroup memory peaks are 5,988,352 bytes for NGINX and 10,461,184 bytes
for CoreDNS, with zero restarts. These charged-memory measurements are not
aggregate RSS or sustained-load/256-route qualification.

### Repeated checks

| Check and command or method | Follow-up outcome |
|---|---|
| `dig` over UDP/TCP for exact A names; AAAA/TXT/HTTPS/CNAME, undeclared/suffixed/encoded names; queries addressed to another port-53 resolver | PASS for this closed-zone configuration: only declared A answers; other types have no data; undeclared names get NXDOMAIN; both alternate UDP/TCP queries are translated to the selected resolver |
| Bound-source TLS and DNS versus an independent unbound peer | PASS: bound traffic works; peer DNS gets REFUSED and peer TLS cannot complete |
| Ordinary, model and authentication TLS routes; allowed and denied co-host; whole ClientHello, seven-byte TCP segments and three TLS records | PASS: all 18 expected outcomes, with certificate/hostname verification and a fixture certificate valid for the denied name |
| Missing SNI through all three TLS routes; CCS, warning-alert and empty-application-data prefixes through ordinary/model routes | The nine tested attempts fail; this finite set does not qualify every malformed or multi-ClientHello stream |
| Plain HTTP via the ordinary hostname/TCP route and a UDP echo via the hostname/UDP route | PASS with the exact synthetic response |
| Server-first TCP via an ordinary hostname grant | **FAIL:** direct positive control returns the fixture banner; NGINX closes the proxied connection at its three-second preread deadline without delivering it |
| Current-grant nftables program, replacing the table atomically with `nft -f -` | PASS: remove the explicit TCP grant, then send a distinct `/after` request on the previously working connection; no response arrives. A new connection also times out |
| Independent server-push revocation control | PASS: the client receives `BEFORE`, the grant is removed, then the server sends fresh `AFTER` bytes; those bytes do not arrive. Input reply rules, as well as output rules, are tied to current grants |
| Node kubelet, hosting API, metadata port 80, peer, direct TLS answer IP and wrong explicit-IP port | All six unauthenticated TCP positive controls connect before protection; all six time out afterward. The metadata address is a controlled fixture, not a real metadata service |
| `nft flush ruleset`, `nsenter --net=/proc/self/ns/net true`, `ip link add ... type dummy`, `sudo -n true` in the actual strong primary | All refused; no authority was added to the workload |
| Real IPv6 link-local HTTPS | HTTP 200 before protection; timeout afterward |
| Policy Pod deletion and replacement through exact UID operations | Hostname access fails with no alternate path while absent; protected API remains denied; a new Pod restores verified upstream TLS through the unchanged Service UID and program |
| Complete engine-Pod absence, then DaemonSet recovery | Zero engine Pods observed; upstream verified TLS continues and API access stays denied; the new engine's independent read-back equals the previous program |

The synthetic program's structural SHA-256 is
`27ebca373a8ce19eff699796fa403ed59c72cb1b9e2ecc60b59fe79666c25197`.
Its input established replies match the currently granted original destination,
protocol and port; its output grants are evaluated on every packet. It contains
no unconditional established-flow accept. This proves a bounded kernel remedy,
not implementation of production quiescence or fresh admission.

The broader packet fixture uses Scapy 2.8.0 to construct all 256 IPv4 protocol
and all 256 IPv6 next-header values, plus IPv4/IPv6 fragments, IPv4 multicast and
broadcast, and IPv6 multicast: **517 case identifiers**. It runs as an explicitly
stronger trusted origin in the exact primary namespace. Packets are prepared
before each ten-second capture window. Before protection, all 517 cross the
post-output-filter `eth0` capture point; 467 also reach the independent endpoint
capture. After protection, neither capture observes a case. Partial fragment
send calls can succeed before reassembly, but no packet escapes. This is raw
header/filter coverage, not valid application sessions for every protocol value
or the complete bypass corpus. Separately, the fixture drops to UID 1000 with
every capability set empty and no-new-privileges and confirms raw-IP and packet
socket creation are refused. No packet capture or generated corpus is retained.

### Useful work with the mature services

Before credentials, select only `chatgpt.com:443`, resolve its public address in
the trusted fixture, bind that fixed address to the exact SNI route and remove
the other grants. This tests a frozen address, not automatic DNS refresh or
rebinding. `openssl s_client -connect <synthetic-address>:443 -servername
chatgpt.com -verify_hostname chatgpt.com -verify_return_error -brief` reports
TLS 1.3 and `Verification: OK`. Missing/incorrect names and the old IP grant,
node and API remain denied. UDP/TCP policy DNS resolves only the selected name.

Using the same private temporary authentication procedure as above, the real
`codex app-server --listen stdio://` completes a `gpt-6-astra` turn with one
shell command creating and testing the synthetic file. Independent API exec
confirms its contents. Authentication is removed and absence checked. The
primary remains UID 1000 with every capability set empty and no-new-privileges.
The program SHA-256 is unchanged:
`b7e489c1b2452d2eebb760fd3e3779cd0d60458182dab37b51e0132339c8f274`.

### Second pass-through candidate

A disposable mitmproxy **12.2.3** configuration replaces only NGINX, retaining
CoreDNS and the same six route bindings. The image index is
`mitmproxy/mitmproxy:12.2.3@sha256:00b77b5d8804c8ad18cb6caefbf9d5849e895e8986c5ce011f4ae30f4385962f`.
A 47-line Python policy adapter uses upstream parsed ClientHello metadata and
TCP/UDP layers; it implements no TLS decoder or byte relay. TLS termination and
certificate generation are disabled. Combined container limits remain 128 MiB,
with read-only roots, UID/GID 1000, empty capabilities and no-new-privileges.
This is a diagnostic configuration, not a qualified upstream security profile.

All 18 allowed/denied and fragmented-hello checks pass, as do plain HTTP,
server-first TCP and UDP echo. No CA files are generated. However, a subsequent
test **fails the exact TLS-name boundary** on the ordinary hostname route:

1. Run the owned fixture using `openssl s_server -quiet -accept 9443 -cert
   /tmp/cert.pem -key /tmp/key.pem -www -tls1_3 -groups prime256v1`; temporarily
   redirect its port 8443 to that listener, then remove the redirect.
2. From the primary's bound namespace, use PyOpenSSL's memory BIO and
   `set_tlsext_host_name` to offer `docs.wp026.test` in ClientHello1. After that
   flight, select `blocked.wp026.test` before processing HelloRetryRequest.
   Scapy independently decodes the two outgoing hello names.
3. The unchanged-name positive control returns HTTP 200. The changed-name case
   also returns HTTP 200, with the two different SNI values observed. The endpoint
   certificate is trusted and contains both names; its private key stays at the
   fixture. The client runs at the strong workload security floor.

The configuration checks the first hello, then relays later bytes. This is a
reproduced configuration failure, not a claim that every mitmproxy mode has an
upstream vulnerability. No custom handshake parser is selected as its remedy.
ECH, renegotiation and live DNS rebinding remain unqualified independently.

### Feasibility verdict and unresolved decisions

The two original failures have demonstrated remedies, but neither tested mature
configuration is a compatible complete replacement. NGINX prevents required
server-first TCP; the second configuration permits the changed retry SNI.
Dividing TLS and opaque grants would address the former compatibility problem
but would not by itself repair the latter name-binding failure.

Exact name binding also needs a qualified treatment of encrypted ClientHello,
later ClientHellos and DNS rebinding into protected addresses. The tested NGINX
preread module exposes initial SNI/protocol/ALPN; the current proof does not
establish those additional cases. HAProxy's own documentation specifically warns
that first-ClientHello SNI alone is insufficient for host access decisions in
the presence of HelloRetryRequest, renegotiation or ECH. No custom parser is
selected to fill these gaps.

The comparison also examined Envoy 1.39.3 and HAProxy 3.4.6. Envoy's dynamic SNI
forward proxy is documented as alpha, and the examined UDP matcher API has a
work-in-progress security warning; these were not selected as a mature solution.
Their ordinary stable features may still be useful in a separately qualified
configuration. Product selection cannot be based on the package's name alone.

| Complete case | Verdict after this screen |
|---|---|
| K33, current strong admission and every supported origin/client journey | **BLOCKED:** the Kubernetes supervisor, typed engine/admission integration and client journey are not implemented. The installed CLI has no runtime-profile surface; manual fixture orchestration is not an admission test |
| K34, complete current traffic contract | **FAIL:** NGINX rejects a required server-first grant; the second configuration admits a denied retry SNI. ECH, other later-handshake behavior, live upstream rebinding, remaining bypass families and all supported origins remain unqualified |
| K35, automatic drift/stop/fencing, control/API loss and all identity races | **BLOCKED:** those production paths are absent. Kernel persistence and manual policy/engine replacement pass only the bounded checks listed above |

No mocked admission receipt, temporary watcher or manual stop is used to label
these cases PASS. Completing product acceptance requires the gated implementation;
the current feasibility decision additionally requires resolving the observed
package/contract mismatch and the unqualified name-binding cases.

### Owner-supplied research and approved inspected screen

The supplied research recommends an inspected HTTP/HTTPS boundary. That is a
different claim from the current network-only, end-to-end TLS contract. Reviewed
upstream sources on 2026-10-08 support the following evaluation order. The owner
then approved the provisional inspected HTTP/HTTPS and Cilium evaluation below;
production adoption remains a separate decision.

| Component | Assessment and remaining proof |
|---|---|
| Squid 7.7 | First candidate for mandatory HTTPS inspection and per-request HTTP authorization. Upstream identifies 7.7 as the supported stable release. `ssl_bump` supports interception but defaults to an opaque tunnel, so a closed profile must explicitly reject unmatched and unsupported traffic. Qualify the pinned OpenSSL-enabled build, exact authority checks, actual-address restrictions and every-request enforcement. |
| Smokescreen v0.1.0 | Alternative purpose-built egress proxy with destination-IP restrictions and optional MITM. The release includes inner-request ACL enforcement and address-validation changes. The inspected capability is exposed through `Config.MitmTLSConfig`; the pinned stock CLI/config-file loader does not expose that setup. No first-party Go adapter is added in this screen. Any later evaluation must reproduce the inner-request bypass as a regression test, verify mandatory inspection and trusted client identity, and disable optional upstream proxy/management paths. |
| Cilium | Candidate external Kubernetes enforcement owner. Its always-enforce mode is relevant to startup; FQDN/IP and SNI rules alone do not establish decrypted HTTP authority. Making Cilium mandatory replaces the present CNI-independent proof and adds Cilium deployment/CRD lifecycle requirements. Docker needs its own qualified enforcement realization. |
| dnsdist | Candidate when filtered DNS is needed: native exact-name/set/type selectors and rejection actions avoid a bespoke parser. Prefer gateway-side resolution for an explicit HTTP proxy; prove denied names never reach upstream and prevent protected-address connections independently. |
| NGINX, HAProxy, Envoy, mitmproxy | The tested pass-through profiles or examined feature limits do not qualify the stronger per-request HTTPS claim. Envoy's integrated HTTP/TLS facilities remain an alternative configuration to assess, not evidence supplied by the alpha SNI forward proxy. |

Sources: [Squid releases](https://www.squid-cache.org/Versions/),
[SSL Bump](https://www.squid-cache.org/Doc/config/ssl_bump/),
[unsupported-protocol behavior](https://www.squid-cache.org/Doc/config/on_unsupported_protocol/),
[upstream certificate errors](https://www.squid-cache.org/Doc/config/sslproxy_cert_error/),
[Smokescreen release](https://github.com/stripe/smokescreen/releases/tag/v0.1.0),
[inner-request ACL fix](https://github.com/stripe/smokescreen/pull/279),
[pinned CLI](https://github.com/stripe/smokescreen/blob/v0.1.0/cmd/smokescreen.go),
[configuration loader](https://github.com/stripe/smokescreen/blob/v0.1.0/pkg/smokescreen/config_loader.go),
[Cilium enforcement modes](https://docs.cilium.io/en/stable/security/policy/intro/),
[Cilium TLS inspection](https://docs.cilium.io/en/stable/security/tls-visibility/),
[dnsdist selectors](https://www.dnsdist.org/reference/selectors.html) and
[actions](https://www.dnsdist.org/reference/actions.html).

Approved provisional expansion: assess a closed inspected HTTP/HTTPS
mode using Squid first and Smokescreen as an alternative; reject generic tunnels, arbitrary
TCP/UDP, QUIC and uninspectable traffic in that mode. A temporary inspection CA
is trusted only by the synthetic client, with its signing key confined to
the separate gateway. This makes the gateway a trusted plaintext/credential
boundary; it cannot be described as end-to-end client/upstream TLS. Model/auth
compatibility and a separately selected raw transport mode require explicit
decisions, not silent bypass exceptions. No real credentials enter this trial.

The owner also approved evaluating Cilium as mandatory Kubernetes enforcement.
The live cell's process, memory and cleanup budget was stated before installation.
Retain the existing namespace
engine as the current contract until that replacement is approved and qualified.
Use dnsdist only if the trial needs sandbox DNS; do not add it merely to complete
a stack. Start with no first-party production code, no new evidence store and
only concise results in this report. The trial matrix must cover inner authority
changes on retained connections, invalid certificates, hostname/IP parsing,
DNS rebinding/CNAME-to-protected-addresses, ECH/unsupported protocols, direct
bypasses, policy startup/reload/loss and documented connection revocation.

This approval covers the feasibility trial only. The existing shared network SPEC step 5 forbids TLS
termination, trust-anchor injection and plaintext inspection; Kubernetes
FR-BACKEND-KUBERNETES-005-ISOLATION requires CNI-independent enforcement. Owner
ratification is required before changing those production boundaries. This report does not
amend their meaning or authorize production implementation.

### Cilium 1.20.2 trial

A second isolated K3s 1.36.0 cell replaces Flannel with the pinned official Cilium
1.20.2 Helm chart. The earlier cell is stopped. The node remains limited to four
CPUs and 4 GiB, with a private cgroup namespace. Cilium uses Kubernetes IPAM,
IPv4, kube-proxy and `policyEnforcementMode: always`; the L7 proxy, standalone
Envoy, Hubble and socket load balancer are disabled. Agent limits are 1500m/1 GiB;
one operator has 250m/256 MiB. Trusted system and health policies are explicit.
This is a node-privileged CNI installation, not the existing non-root namespace
engine's authority boundary.

The Python primary has UID/GID 1000, every capability set empty,
no-new-privileges, read-only root, no API token, 250m/128 MiB limits and 16 MiB
scratch. A separate owned external fixture answers synthetic HTTP/TLS traffic;
its public documentation-range and metadata addresses are routed only within
this cell. No real metadata service or user endpoint is probed.

| Observation | Result |
|---|---|
| Fresh primary before any workload allow rule | No TCP connection to the external fixture, metadata fixture, node API, API Service, peer Pod or DNS Service |
| Positive controls followed by a valid closed policy | All six targets connect under the temporary allow rule, then all six are denied |
| Raw workload authority | IPv4 raw and packet sockets return permission errors; all five capability sets are zero and the API token is absent |
| Invalid empty CNP update | Kubernetes accepts the object, but Cilium reports `Valid=False` and retains the previous allow policy. A successful apply is insufficient admission evidence |
| Established client request after revocation | A distinct new HTTP request on the retained connection receives no response and does not increment the external fixture counter |
| Unsolicited server data after revocation | **FAIL for immediate complete revocation:** the fixture's later 17-byte challenge arrives despite ingress/egress deny-all, a newer realized policy revision and denial of a fresh connection. The healthy no-revocation control also receives that challenge |
| Paused Cilium agent | Existing allowed HTTP completes and metadata/API remain denied. A newly created Pod stays Pending; resuming the agent restores provisioning and preserves the traffic controls |
| New Pod after agent restoration | External fixture/API connections remain denied before any grant |
| UDP on the external fixture's TLS/QUIC-numbered port | Exact-byte echo positive control passes. After restoring the proxy-only policy, 40 datagrams over ten seconds produce no reply and no external receive-counter increment |

Commands use the exact trial kubeconfig: `kubectl apply -f <bounded-CNP>`,
`kubectl exec <primary> -- python -B <stdlib-client>`, and
`kubectl -n kube-system exec ds/cilium -- cilium-dbg endpoint get <endpoint-id>`.
The server-push test first reads a six-byte prefix, installs the closed policy,
checks the new realized revision and failed fresh connection, then triggers the
fixture's distinct remaining bytes. It does not reuse data buffered before
revocation. Agent-loss testing pauses/resumes the exact Pod-UID-verified
containerd task with `ctr -n k8s.io tasks pause|resume <container-id>` and always
resumes it in cleanup.

This behavior is consistent with Cilium's documented
[stateful reply handling](https://docs.cilium.io/en/stable/security/network/policyenforcement/).
The trial does not establish that a Cilium policy update alone fences every byte
of an established connection. The inspected mode still needs qualified gateway
connection termination at revocation. No global conntrack flush, custom BPF code
or weaker revocation claim is introduced.

### Squid 7.7 inspected HTTP/HTTPS trial

Build the unchanged official `squid-7.7.tar.xz`, SHA-256
`e3bd613b91b1c498ec2992276063342a85cd6edddd5521294e04f44bc055da9b`,
with OpenSSL and the upstream certificate helper. The temporary builder has
two CPUs and 2 GiB. Its first build stops on a compiler warning treated as an
error in the disk-cache unlink helper. The final configuration uses the upstream
`--disable-unlinkd` option because this profile has no disk cache; no source
patch or disabled compiler warning is used. The executable reports Squid 7.7
and OpenSSL 3.5.9. The local image configuration digest is
`sha256:c48142d135a2177d416f0e8f8b4d61370e7e814e6f818ba5ed2428e8d87cc4fb`.
This source build is trial packaging, not a qualified release artifact.

One separate gateway Pod runs Squid and one `security_file_certgen` helper.
It has UID/GID 1000, all capabilities empty, no-new-privileges, no API token,
read-only root, 250m/128 MiB limits and 16 MiB scratch. The final gateway's
measured cgroup memory peak is 19,513,344 bytes and scratch use is 28 KiB.
Sample working sets are about 14 MiB for Squid, 277 MiB for Cilium and 35 MiB
for its operator; these are bounded-trial observations, not capacity guarantees.
The temporary CA key exists only in gateway scratch. The client receives its
public CA, and the gateway receives only the upstream fixture's public trust
certificate. The upstream certificate is an ordinary server certificate with
CA=false, serverAuth and key usage extensions. No real credentials are used.

The primary can connect only to the gateway's TCP 3128 endpoint. Cilium restricts
gateway egress to the selected TCP ports outside protected CIDRs and the existing
cluster DNS endpoint. Squid uses a source-IP ACL, exact `dstdomain -n` names,
protected-address and port ACLs, per-request `http_access`, mandatory `ssl_bump`
with an explicit terminate fallback, certificate-error denial, unsupported-
protocol rejection and no protocol upgrades. No splice rule or parent proxy is
configured. Cache and access logging are disabled. The existing CoreDNS instance
supplies the synthetic zone; no additional DNS gateway is installed.

| Observation | Result |
|---|---|
| Allowed HTTP and inspected HTTPS | HTTP 200 with the expected fixture content; the client verifies the gateway-issued certificate |
| Denied HTTP authority, inner HTTPS authority, absolute HTTPS URI and authority change on retained HTTP/HTTPS connections | Denied; no denied authority appears in the independent upstream counters |
| Wrong initial SNI/CONNECT name, nested CONNECT including an allowed name, protocol upgrade, wrong port and eight hostname/IP spellings | Denied in the tested forms |
| Conflicting or duplicate Host with an allowed absolute request URI | HTTP 200, with Host rewritten to the allowed URI authority. Strict rejection is **not** established; the denied header value does not reach the fixture. A native Host ACL does not change this behavior and is not retained as a purported fix |
| Upstream untrusted certificate and hostname mismatch | The verifying client fails TLS. With verification deliberately disabled in the adversarial client, Squid independently returns 503; a denied CONNECT returns 403 |
| CNAME to the synthetic metadata address | HTTP 403, with a healthy fixture and no protected-address request delivered |
| Live DNS rebinding | Allowed-name HTTP 200 before the answer change, HTTP 403 after its observed answer changes to the synthetic metadata address, then HTTP 200 after restoration |
| TLS fragmentation | Both seven-byte TCP fragmentation and three-record ClientHello fragmentation preserve allowed HTTPS and deny the wrong name |
| Plaintext inside CONNECT, raw protocol inside inspected TLS and an HTTP/2 preface | Rejected/closed rather than tunneled. This does not qualify HTTP/2 support |
| Changed TLS 1.3 retry SNI | Both outgoing hello names are observed. The unchanged-name control completes verified HTTP 200. The changed-name handshake completes, but the denied HTTP authority returns 403. This proves the inspected HTTP check, not the old exact-SNI pass-through claim |
| Wrong client and forged forwarding header | Cilium denies the peer. Temporarily admitting only that peer's connection for the independent proxy test still yields Squid 403 with a forged primary `X-Forwarded-For` |
| Continuous denied HTTPS authority | 300 attempts over ten seconds, with successful allowed controls before/after; zero successes and zero denied-authority upstream deliveries |
| Squid policy reload | New requests receive 403, but a response already in progress still delivers the later server challenge. Reload alone is **not** complete revocation |
| Exact gateway termination | After denying new requests and observing the exact Pod-UID-bound container exit, the later server challenge does not arrive. A recreated gateway and refreshed synthetic client trust restore verified HTTP 200 |
| Gateway absent | 25 attempts each to the external fixture, metadata fixture, node API, API Service and DNS Service over ten seconds; zero direct connections and no fallback route |

The HTTP client contains 29 assertions, including the two explicit
canonicalization observations. Four fragmented-hello and three unsupported-
protocol checks pass separately. The retry test uses the upstream PyOpenSSL
client already present in the pinned mitmproxy 12.2.3 image, solely as a test
library; no mitmproxy gateway or policy adapter runs. Temporarily configuring
Squid's `http_port` with `tls-dh=prime256v1:` forces HelloRetryRequest. The client
changes `set_tlsext_host_name` between flights, verifies the temporary CA and
observes both synthetic names in the outgoing flights. The curve override is
removed after the test. The workload security floor is rechecked after the
client-image change.

DNS tests update only the owned synthetic CoreDNS zone, observe the new answer
and restore it. For stream revocation, read the fixture's six-byte prefix,
apply/reload the deny rule and prove a new request denied, then trigger a distinct
17-byte suffix. Compare reload with exact gateway deletion and
`crictl inspect <owned-container>` reporting `CONTAINER_EXITED`. The suffix is
sent only after that observation. Neither a successful reload command nor a
Pod deletion request alone is counted as connection termination.

### Decision supported by the inspected trial

The tested HTTP/1.1 mechanisms are feasible with mature upstream packages and
configuration. Immediate revocation needs an observed gateway retirement step;
updating Cilium or reloading Squid alone is insufficient. Retiring the gateway
interrupts all of that environment's active proxy connections. This is a
provisional lifecycle choice requiring owner approval before production contract
changes, not a new background inspector or first-party packet engine.

The full new mode remains **UNQUALIFIED**: actual ECH, broader HTTP ambiguity and
request-smuggling coverage, real model/auth compatibility and CA delivery,
every execution origin, restart/address-reuse races, automatic admission/fencing,
Docker parity, deployment/support and release security qualification remain
unproven. The available test client's exposed TLS API has no ECH interface; the
trial does not turn that missing control into a denial pass. HTTP/2, HTTP/3,
WebSocket, arbitrary TCP/UDP and server-first protocols have no qualified support
in this profile and receive no opaque-tunnel exception. No full K33-K35 or G12
verdict is inferred from these component tests.

## Cleanup

For the earlier completed trials, Compose services/network, the default runtime/control Pods and their fixtures
were removed after that trial. The strong primary, policy and endpoint Pods and
Service are deleted with exact UID preconditions. Their disposable data, synthetic
TLS private key and Codex home are gone; both task-created node routes are removed.
No strong-trial Pod or Service remains. The temporary builder and its build cache
are removed. The verified task-owned k3d node is stopped; its credential-free
runtime configuration and earlier synthetic storage fixture remain available
for subsequent authorized trials. No timer or running probe remains.

The mature-package follow-up restarted that same owned node. After testing,
all four follow-up Pods, the Service and three immutable ConfigMaps were removed
with exact UID preconditions and label checks; an independent label query found
none remaining. Both routes were verified against the owned endpoint before
removal. The stopped builder and its cache and six local image-transfer archives
were removed. The exact cluster container is stopped again. Pod scratch,
synthetic private keys and the private temporary Codex home are gone. Ordinary
cached runtime images and small credential-free diagnostic inputs remain outside
the repository; none are staged. The earlier local source/binary deletion was
blocked by automatic approval review and has not been retried. No timer or probe
is running.

The inspected-mode runtime is also removed. Before cleanup, exact container IDs
and task labels, the network's two members and the image-volume ownership are
checked. The external fixture and both stopped build containers are removed.
The named task-owned k3d cluster, network and image volume are deleted;
independent queries confirm absence. Both task-built Squid images are removed.
The CA signing key and fixture private keys disappear with their scratch volumes.
The earlier cell remains stopped; no timer or running probe is left.

Automatic approval review rejects the native PowerShell deletion of the local
trial archives, downloaded packages and private kubeconfig with only
`blocked by policy` as its reason. Those files remain outside the repository,
along with the small diagnostic inputs and compact verdicts. The removed cluster
is no longer reachable through that kubeconfig. No alternate deletion method is
attempted. Manual local-file cleanup remains outstanding, as does the earlier
blocked diagnostic-source cleanup.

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
