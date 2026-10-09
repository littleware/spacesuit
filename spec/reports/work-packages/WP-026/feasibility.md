# WP-026 feasibility record

Results the current contract relies on, and the trials that must run before the
tasks that depend on them. These are bounded mechanism checks on a disposable
cell, never product acceptance; no K case or G12 verdict is claimed. Checks of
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

## Trials still to run

Record one result per line here. A failed or unverifiable trial is reported to
the owner; it never selects a fallback by itself.

| Trial | Closes | Status |
|---|---|---|
| 1. Whole-filesystem persistence: package and files under `/usr`, `/etc`, home and `/workspace` survive Pod deletion; Codex sandbox and a real task work; neither identity can change the rules; files replaced with sudo do not run before admission on the next boot; clean start for a new image; closed start on failure or full storage; added start time; what the step needs inside the Pod | Entry decision 1 | Not run |
| 2. In-place Codex update in default mode: installed tool present, same thread, same Pod | T004 | Not run |
| 3. Smallest way to apply a staged update before a strong boot opens | Entry decision 2 | Not run |
| 4. Bare Pod start time with the same image and storage and no product logic | Launch goal | Not run |
| 5. `sudo` and a package install under the node filter, with the image's own package manager | Default capability set | Not run under the node filter |
| 6. Policy Pod created at address assignment; time strong mode adds to launch | T006 | Not run |
| 7. Node filter rendered without conditions under containerd, compared with what Docker allows | T003 | Not run |
| 8. Ordinary hostname route with the greeting barrier: matching name works, another name closes, plain TCP, server-first and UDP still work, a protected answer is unreachable | T002 | Not run |
