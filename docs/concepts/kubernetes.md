# Kubernetes hosting

Spacesuit's Kubernetes hosting contract lets work run in a cluster while your
computers are off. One setup command prepares the cluster automatically. The
Radio Hub is optional and can stop and start independently of your environments.

Your project file names a runtime. Registration resolves it through your machine's
connection settings and checks that the selected image is available. Launch, exec,
codex, status, stop and remove then use the registered runtime. You do not supply
namespace IDs, manifests, claim mappings or a runtime flag on each command.
`spacesuit init` is unchanged.

Docker is not supported in Kubernetes environments. In default mode, Docker grants
have no effect and status reports it unavailable. You have passwordless sudo inside
the environment's user namespace, so ordinary package installation works without
granting control of the node or its network rules. Installed tools and files survive
restarts and movement between nodes. Explicit environment removal deletes its disk;
separately selected volume scopes retain their configured lifetime.

Official images are public. Customized images are built on your computer through
the separate build workflow; nothing is built in the cluster. Default-mode Codex
updates activate inside the existing Pod at idle and preserve installed tools and
your thread. Live inputs can be shared explicitly between environments; a host
refresh is deliberate and does not run simply because you reconnect.

## Strong mode

An agent can open connections only to the servers behind the names and addresses
the project allows, on the allowed ports and protocols. Everything else is dropped
in the kernel, by rules the agent cannot change.

What it does not decide: which site the agent talks to on a server that hosts several.

Encryption stays intact. On a hostname route, an opening TLS greeting with another
name closes the connection. Plain TCP, server-first protocols and UDP pass through
their allowed routes without waiting for a greeting. This check is an additional
barrier; the guarantee is the permitted server, port and protocol. An allowed
service may receive uploads or relay data.

| In strong mode | Kubernetes | Docker |
|---|---|---|
| Connections go only to the servers behind allowed names and addresses, on allowed ports and protocols. Everything else is denied, including IPv6 | Yes | Yes |
| Hostnames resolve only through the policy resolver; the address behind an allowed name is not itself allowed | Yes | Yes |
| No root: no `sudo`, no capabilities. Operating-system packages cannot be installed. User-level installs work, from allowed destinations | Yes | Yes |
| No container engine | Yes (none in either mode) | Raw host engine is refused |
| No Codex update while the environment runs; it applies at the next start | Next-start activation is the aim; its simple realization remains an entry decision | Yes: the Controller defers it, and it applies at a launch from the user's machine |
| Grants cannot change while the environment runs | Yes | Yes |
| Observation loss preserves admitted work and authenticated remote control of the same boot; new boots, credentials and authority changes are blocked | Yes; observed protection drift cuts traffic and stops work | Yes; the same policy applies |
| Remote launch, for example from Slack | Works with no user machine switched on | Works today and stays supported. The user's machine must be on, because admission runs there |
| Remote restart of a stopped strong environment | Supported | Not supported yet |

Registration refuses a strong-mode request that conflicts with these restrictions
and explains the exact reason. Changing grants requires a stop and fresh start.
The policy gateway also denies protected cluster, node and metadata destinations.

## Availability and performance

The warm launch goal is 2–3 seconds for an existing environment with its image on
the node. First image pull, volume provisioning and storage attachment are reported
separately. Kubernetes handles node failure and the Controller continues work
automatically once the cluster safely releases the old Pod and storage. Interrupted
turns are visible and never replayed automatically.

This feature's implementation and release are governed by
[WP-026](../../spec/work-packages/026-kubernetes-hosting/spec.md). A hosting support
claim requires its complete acceptance suite; the storage realization and simple
strong-mode next-start update mechanism remain explicit entry decisions.
