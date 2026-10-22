# Host integration

Spacesuit is local-first, not host-blind. A project can use selected host files,
credentials, services, ports, devices, and container engines when the owner
declares them. Each connection is typed, visible in the authority report, and
accepted only when the selected runtime can enforce and inspect it.

## Host-control safety

The native controller is daemonless for ordinary operations. It starts trusted
host tools with an executable and literal argument array, never a shell string,
and gives each child an explicit environment. Captured output is drained to a
fixed bound so a noisy child cannot grow controller memory without limit.

Every provider mutation is preceded by a durable, checksum-linked intent
record. Responses must repeat the exact operation and idempotency identities;
an uncertain, mismatched, or unjournaled response remains partial and requires
inspection. Conflicting mutations use an operating-system file lock plus a
monotonic fencing token.

Resource names, labels, prefixes, and mutable handles never authorize a
mutation. The recorded and freshly observed owner ID, resource ID, provider
ID, creation nonce, and receipt digest must all agree.

A restricted environment has one admission gate for project entrypoints,
hooks, attach or exec, credentials, Codex, and Radio. The gate opens only after
the current plan, primary container, namespace, one-use nonce, supervisor,
installer removal, kernel program, gateway, resolver, network receipt, and
external verification identities agree. Restart, restore, namespace change,
provider transition, or late attachment closes every gate and requires a new
admission epoch.

`spacesuit init` publishes exactly six files under `.devcontainer/`:
project settings, Compose service, customization Dockerfile, Docker ignore, Dev
Containers adapter, and local gitignore. It preserves unrelated files in an
existing real `.devcontainer` directory and never contacts Docker. The
Compose service contains the documented stable image default. The descriptor invokes
`spacesuit launch --project ${localWorkspaceFolder}` so VS Code realizes
the selected managed environment without launching an interactive client.

## Choose the narrowest connection

| Need | Mechanism | Host write-back |
| --- | --- | --- |
| Stable file or directory snapshot | Copied input | Never |
| Non-secret content built from settings | Generated input | Never |
| Current host content | Live read-only input | Denied and verified |
| Explicit host collaboration path | Live read-write input | Allowed only for that exact path |
| Selected Git/file/environment context | Context input | Never |
| Authentication or secret | Typed credential channel | Never through the input path |
| Host service | Exact network route and port | Protocol-defined only |
| Environment service on the host | Explicit ingress publication | Network only |
| Hardware | Exact device grant | Device-defined |
| Host container engine | Exact allowed endpoint | Broad engine authority |

A live read-write projection is optional expanded authority, not a containment
claim. Use it only when the environment must intentionally modify one selected
host path. Other results leave through explicit, controller-owned export or
result-delivery operations after path and ownership verification.

The current project directory is never mounted as `/workspace`. It is a host
control location only. Files enter the managed environment through an exact
remote commit, local-only repository creation, or a declared projection.

## Copied, generated, and live inputs

A copied input is captured into owned environment state with one source,
target, required flag, refresh trigger, and lifetime. Later host changes do not
appear until the declared refresh, and environment changes never flow back.

A generated input is assembled by the trusted controller from declared
non-secret settings. It exposes no host source. Secret or authentication values
use the credential contract instead.

A live read-only input reflects current host content. That continuing
visibility is itself authority: every governed workload origin that can reach
the target may read the current bytes. Admission therefore requires exact path
resolution and negative write probes from the main runtime, services, builds,
private-engine workloads, and any other applicable origin. If the backend
cannot prove read-only semantics for all of them, Spacesuit refuses the input.

Inputs cannot replace `/workspace`, `.git`, credentials, controller state,
ownership metadata, or another reserved scope. Source and target collision
checks cover case differences, ancestors, symlinks, junctions, reparse points,
UNC paths, devices, sockets, and link-swap races before access.

## Git and reusable context

Additional Git-backed context is fetched by the trusted host at an exact ref,
resolved commit, and selected-content digest, then cached immutably and
projected read-only. Repository content cannot choose its credential, source
URL, ref, host path, overlay, precedence, or refresh behavior.

Local overlays are separate explicit inputs. Their target and precedence are
owner-authored; a collision without an exact override rule is invalid.

## Host services and ingress

A host-service route declares destination identity, protocol, address family,
and ports. Friendly names and runtime gateway aliases are observations, not
authority, and are bound to the plan before use.

Publishing an environment service back to the host is a separate ingress
decision. Loopback is the normal target. LAN or public binding needs its own
explicit acknowledgement and appears as residual authority. Automatic ports
are allocated under a lock and reported in status.

## Devices and privilege

Devices name an exact host device or provider identity and environment target.
Privilege independently controls root behavior, `noNewPrivileges`, Linux
capability add/drop, seccomp, user namespace, host namespaces, and a dedicated
`SYS_PTRACE` choice.

One grant never implies another. A device does not imply privileged mode;
privileged mode does not select a host namespace. GPU assignment requires its
own explicit project grant. The Windows Docker Desktop provider currently
supports NVIDIA and passes only the selected devices and functions; other
vendors, runtimes, and platforms fail before project mutation. When runtime
realization is broader than requested, the authority report states that fact
and the request fails if it violates the contract.

## Container-engine access

On Docker runtimes, host-engine access is an explicit `deny` or `raw` decision. Raw is bound to one endpoint. It is
never inferred from a socket, named pipe, environment variable, Docker context,
or installed client. Engine access can provide host-level container control;
the plan reports that real residual authority.

The generated initialization file explicitly selects raw access to the selected backend
endpoint. For the strict boundary, author `container.engine.host: deny`, provide no host
endpoint, and require current negative probes from every applicable workload
origin before opening the environment.

An environment-private engine is a separate capability with its own resources,
durability, storage, snapshotter, rootless or privileged mechanism, and
ownership. See [Docker authority and private engines](docker-and-registry.md).

Kubernetes runtimes provide no container-engine access. Normal mode reports
configured engine requests as ineffective; it does not expose the cluster's
container engine to the environment.

## Review checklist

Before opening work, review:

- every host source and environment target;
- snapshot versus continuing read-only visibility;
- every credential consumer and matching route;
- routes, publications, devices, privilege, and engine endpoints;
- the backend mechanism and verification evidence; and
- residual authority from any broad grant.

CLI selectors and Slack messages can choose work inside an accepted plan; they
cannot add a host input, credential, route, engine, device, or privilege.

See [authentication and Git](auth-and-git.md), [network
control](network-control.md), and [capabilities and
authority](../concepts/capabilities-and-authority.md).
