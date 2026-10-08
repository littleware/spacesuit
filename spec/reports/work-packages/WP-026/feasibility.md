# WP-026 current feasibility evidence

Candidate specification: `e62719aa4b1bd8af9a3663a39edfb71b021b98ea` plus the
review amendment in this checkout. These are mechanism probes, not product
acceptance. Kubernetes hosting, a complete init journey and G12 remain unproven.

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
| `codex sandbox linux -- sh -c 'printf sandbox-probe-ok'` under `RuntimeDefault` | FAIL: nested namespace creation is refused; default seccomp is not enough for the existing Codex workspace sandbox |
| Rootless Docker 29.0.1 under `RuntimeDefault` | FAIL: RootlessKit namespace creation is refused |
| Rootless Docker with the diagnostic nested-namespace seccomp allowance | Advances, then fails because the default 65536-ID Pod mapping cannot contain the image's subordinate range |
| Same diagnostic with kubelet `userNamespaces.idsPerPod: 262144` | Advances, then fails creating the TAP interface: `/dev/net/tun` is absent |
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
node-loss durability or the required complete init journey. The real task used
the process security floor and a baseline namespace program; it does not prove
the complete hostname-restricted network path. No build/run/Compose/published-
port success, revised supervisor success, workspace-write sandbox success or
G12 acceptance is claimed.

The task-owned API port-forward and exact k3d node are stopped. The private
synthetic fixture is retained for a possible next trial, pending owner direction; no running probe
compute remains.

## Default-mode device proposal awaiting owner direction

The private rootless engine requires a TAP device in its nested network
namespace. The Pod currently has no `/dev/net/tun` and its device policy denies
ungranted devices. Do not solve this by granting Pod `NET_ADMIN`, privileged
execution, the node runtime socket, or an absent-engine fallback.

The bounded proposal is an administrator-installed `spacesuit-default`
RuntimeClass using the existing runc handler with exactly this added device:

```json
{
  "device": {"path": "/dev/net/tun", "type": "c", "major": 10, "minor": 200,
             "fileMode": 438, "uid": 0, "gid": 0},
  "devicePermission": {"allow": true, "type": "c", "major": 10, "minor": 200,
                       "access": "rw"}
}
```

This is a proposed delta to an administrator-owned OCI base specification, not
a complete runtime configuration or a tested installation recipe. It adds no
device plugin, runtime binary, resident service or workload hostPath. Only
default Pods with `hostUsers: false` select it; strong Pods never do. Pod-level
`NET_ADMIN` and `NET_RAW` remain absent. The Controller cannot edit the
RuntimeClass or runtime configuration. Qualification must prove the device is
usable only for the nested network and cannot mutate the governed Pod network.

The same trial needs the observed 262144-ID allocation and a bounded seccomp
profile permitting the nested namespace/mount syscalls. The engine may also
need `procMount: Unmasked`, which must be tested specifically inside the Pod
user namespace. No unconfined or privileged production fallback is proposed.
The runtime settings and device path are a security/interface expansion and
remain outside the production contract until the owner directs this trial.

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
