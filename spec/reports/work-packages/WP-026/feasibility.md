# WP-026 feasibility record

Results the current contract relies on, and the results of the trials run for the
entry decisions. These are bounded mechanism checks on disposable cells, never
product acceptance; no K case or G12 verdict is claimed. Checks of
alternatives that were not adopted stay in the branch history.

## Cell

One disposable local k3d 5.8.3 server with 4 CPUs and 4 GiB, K3s 1.36.0+k3s1,
containerd 2.2.3-k3s1, Linux 6.18.40.1, amd64, cluster NetworkPolicy enforcement
disabled, and an existing development image with Codex 0.157.0. Only synthetic
names, certificates and files were used.

## Recorded results

| Check | Result | Bears on |
|---|---|---|
| Default Pod with `hostUsers: false`, UID/GID 1000 and CHOWN, DAC_OVERRIDE, FOWNER, FSETID, SETUID, SETGID, SETFCAP, SYS_CHROOT | Starts as UID 1000; UID 0 maps to an unprivileged node UID | Default sudo |
| `sudo` package install (`apk add`) in that Pod, then run the tool | PASS. The seccomp profile in force was not recorded | Default sudo; trial 5 |
| `sudo nft list ruleset`, `sudo nft flush ruleset` and re-entering the governing namespace | Refused; the externally read program is unchanged | No network administration |
| Strong Pod with every capability set empty and no-new-privileges | PASS; `sudo` is refused | Strong authority |
| Codex sandbox under `RuntimeDefault` seccomp | FAIL: its namespace cannot be created | A node filter is required |
| Codex sandbox under the bounded profile, including at the strong floor | PASS | Node filter |
| App-server with zero capabilities and no-new-privileges | PASS: a real model turn creates and checks a file | Strong mode |
| Existing admission supervisor as non-root | FAIL: it writes `/etc/resolv.conf` | A non-root closed supervisor must be built |
| Engine as UID 1000 with only NET_ADMIN and SYS_ADMIN | PASS only with those capabilities marked on its fixed executable and a read-only namespace-directory mount; an ordinary non-root exec loses them | Engine identity |
| Representative program in the Pod namespace | PASS: allowed HTTPS and DNS work; node, hosting API, metadata and peer are denied after reachable controls | Own engine |
| 517 raw protocol, fragment, multicast and broadcast cases | All cross the namespace edge before the program and none after | Kernel program |
| Existing shared resolver and gateway in one policy Pod behind a Service | PASS for policy DNS, declared TLS, UDP, IP and CIDR routes with certificate verification on | Shared resolver/gateway |
| Policy Pod loss and replacement | Hostname routes fail with no fallback; explicit IP grants and denials hold; replacement restores access | Loss policy |
| Engine Pod absent, then replaced | Allowed traffic and denials continue with no engine; read-back afterwards matches | Loss policy |
| Shared gateway, ordinary hostname route, another TLS name on the same server | Relayed, because the name check runs only on managed routes | T002 greeting barrier |
| Non-root sshd with zero capabilities | PASS through API port-forward with a pinned host key and from a granted peer; another peer is denied | Transport |
| Non-loopback IPv6 | Reachable before installation and denied after; routed dual-stack is unproven | IPv6 denial |
| User-namespace Pod with claims on a local ext filesystem | UID/GID 1000 writes through `fsGroup`; no root ownership step | Storage |
| Codex home on a claim | SQLite/WAL integrity check returns `ok` | Storage |
| Graceful Pod replacement | New Pod, same claims, same files, same upstream thread resumed | Recovery |

## Trial results

Second disposable cell: local k3d 5.8.3 with one server and two workers, K3s
1.36.0+k3s1, containerd 2.2.3-k3s1, Linux 6.18.40.1, amd64, the bundled local-path
provisioner 0.0.35 in shared-filesystem mode over one volume mounted into every
node, and the same development image. Stand-ins: a static start program for the
closed supervisor and an older local Codex package (0.153.2) as "the update". No
network rules were installed and no model credentials were used, so no real task
or thread ran. Scripts and raw output are not retained.

| Trial | Result |
|---|---|
| 1. Whole-filesystem persistence, copied once | PASS for this mechanism: one claim per environment, seeded once from the image by a step running as root inside the user namespace with CHOWN, DAC_OVERRIDE, FOWNER, FSETID and SETFCAP, then mounted over `/etc`, `/home`, `/opt`, `/root`, `/usr`, `/var` and `/workspace`; read-only root; memory-backed `/tmp` and `/run`. A package installed with sudo and files in `/usr`, `/etc`, home and `/workspace` survived Pod deletion, stop/start and a move to another node. Sudo and the Codex sandbox work; `nft` and `ip` changes are refused. Removing the StatefulSet removed the claim and its data; a new environment started from the image again; a seed that ran out of space left the main container unstarted. Seeding about 630 MB took 1.1 s. Limits: new top-level directories cannot be created, and `/tmp` and `/run` do not persist |
| 1. Whole-filesystem persistence, disk laid over the image | Works only with more authority. From a nested user and mount namespace the kernel refuses the image root as the lower layer, because it has mounts beneath it. With SYS_ADMIN and SETPCAP granted to the Pod inside its user namespace, the overlay and the switch of root succeed in 10 ms and both capabilities are given up before opening. Every change then persists, including new top-level directories, and the disk holds only the changes (0.5 MB after a package install). Package, files, sudo, the Codex sandbox and the refusal of network changes behave as in the copied variant, and files planted with sudo ran only after opening. An API exec lands in the image's filesystem, not the switched one; joining it needs `setns`, which the node filter refuses. A nested-namespace overlay does mount when its lower layer has no mounts beneath it, and the cluster can mount the image a second time read-only; that combination was not run end to end |
| 1. Files replaced with sudo, copied variant | With a static start program held outside the disk, a replaced `tini`, supervisor path, `/etc/profile` and a planted `/etc/ld.so.preload` did not run before opening and did run after it. Dynamically linked programs read the planted preload file, so the closed supervisor must be static and outside the disk |
| 2. In-place Codex update, default mode | PASS for the mechanics: in the same Pod, with no restart, the app-server stopped, the package switched and the app-server restarted from the new package; the installed tool and a Codex-home file were intact. Thread continuation was not exercised |
| 3. Staged update before a strong boot opens | PASS for the mechanics: Pod as UID 1000 with no capabilities, no-new-privileges and a read-only root. The package was written to the disk while running; at the next start, before opening, its SHA-256 was checked and it was switched in 1.8 s (335 MB). Home and workspace data were kept, the Codex sandbox worked, and a modified package was refused |
| 4. Bare Pod start | Median 1.02 s from start request to the first instruction (min 0.98, max 1.71, n=10). The whole-disk layout measured the same 1.02 s. A seed check run as an init container on every start measured 1.97 s, about 1.0 s more |
| 5. Sudo and package install under the node filter | PASS with the eight default-mode capabilities and the image's own package manager |
| 6. Policy Pod timing | Created when the environment address becomes visible in the API: the address appeared at 1.65 s, after the environment container (1.52 s), and the policy Pod ran at 2.95 s. Created together with the environment: environment 1.05 s, policy Pod 1.28 s |
| 7. Node filter without conditions | Rendered for the default capability set: 20 rules, 374 allowed calls. The Pod starts under containerd and nine probes gave identical outcomes to Docker with its conditional definition and the same capabilities. containerd also loads Docker's file unrendered and then ignores its conditions |
| 8. Greeting barrier on ordinary hostname routes | PASS as an experiment in the shared gateway, about 35 lines: a server-first banner is not delayed, plain client-first traffic passes at once, a TLS greeting naming the route is relayed unchanged, also when split across writes, and a greeting naming another host is closed before reaching the server. UDP uses its unchanged path; protected-answer refusal was not exercised |
| Storage fixture | The bundled provisioner in shared-filesystem mode needs a storage class with the hostPath volume type; its default local type is refused without node affinity. It gave cross-node reattachment, idmapped user-namespace access, ReadWriteMany and deletion with the claim. It enforces no exclusivity at the storage level |
| Shared live file | One ReadWriteMany claim. A non-root helper with no capabilities seeded one file through a sub-path. Three Pods on three nodes bound that file: an in-place write on one node was read on another, the read-only binding refused writes, replacement by rename was refused, and neighbouring sources were not visible |
| Node loss | A stopped worker was reported not ready after 42 s. Kubernetes then left its Pod in place. Once the node object was removed, a replacement Pod ran on another node 50 s later, closed, with the same disk content. The rejoining worker carried no stale container |
| Template change | With the rolling update strategy a template change replaces a running Pod; with the on-delete strategy it does not |

## Bounded full-storage mechanism, 2026-10-13

The owner approved a task-owned loop-filesystem probe capped at 4 GiB for K11.
At `f0cf1a9`, a disposable 157-line PowerShell helper used **64 MiB** on one
existing worker of the three-node implementation cell. It added no production
code, package, image build, service or retained evidence corpus. Invocation used
`pwsh -NoLogo -NoProfile -File` with the disposable probe path and the existing
model-fixture settings resolved from the repository root. An initial invocation
from another directory could not resolve the test kubeconfig and stopped before
creating any resource.

**PASS for the mechanism only.** BusyBox `mke2fs` created its ext2-format image;
the observed mount used the kernel's ext4 driver. Two sequential Pods, each with
`hostUsers: false`, UID/GID 1000, no capabilities and a read-only root, used one
static PVC pinned to that worker. Each verified a non-identity UID map and that
its mounted filesystem had the allocated loop device's exact major/minor number
and ext4 driver. The first Pod wrote, fsynced, renamed and reread a marker; the
second verified its bytes and ownership after the first Pod and container task
were gone.

Cleanup used recorded API UIDs, node/container identity, directory and image
inodes, loop backing-file identity and mount ID. Ordinary unmount and device
detach succeeded after the exact Pods and tasks disappeared. Independent checks
found the original three schedulable nodes, four baseline namespaces, no PVs,
profiles, API residue or native fixture processes, and no probe directory or
associated loop device. The image and mount were removed; the helper remains
disposable and outside version control while the actual fault test is prepared.

This does not qualify cross-node mount propagation, Spacesuit seed-write failure,
ENOSPC handling, acknowledged-state recovery, any K11 assertion or G12. The
installed full-storage test must still observe the selected environment on its
capped filesystem, fail a real durable write without starting project code,
sshd or Codex, and recover through the original operation after space is freed.
