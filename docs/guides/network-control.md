# Network control

Network control is off by default. Bare `spacesuit launch` starts an ordinary
container with the selected runtime's normal networking. If the primary
container was removed, launch recreates it using the project's retained
workspace, Codex history, and owned network. Historical launch or container
template metadata on that network does not block startup. Spacesuit checks
workspace ownership and network usability before reuse, including any RadioHub
attachment.

The enforcement behavior below applies when strong network control is enabled.

Spacesuit compiles network authority as one closed program: selected DNS
servers, default-deny egress routes, and explicit ingress publications. A
configuration is not merely a list of intentions. Spacesuit reports a denial
only when the selected backend can install and inspect it, with automated qualification for
every governed workload origin.

Every claimed control is enforced outside the authority of the workload it
governs. An environment-local firewall rule, proxy setting, resolver file, or
process that Codex can replace is not sufficient evidence. Required local
Docker-compatible cells use the ordinary topology below. External targets and
provider-plane controls may realize their boundaries differently, but
Spacesuit admits work only after the exact outer mechanism is inspectable and
its installed rules match the compiled program. Packet checks run in setup and
automated qualification, never on every launch or recovery.

## Ordinary local topology

The ordinary restricted local realization has one persistent primary project
environment container.

The runtime creates the primary container behind closed admission. A
short-lived setup instance of the selected project image joins its network namespace with only the authority
needed to install the complete IPv4, IPv6, DNS, ingress, egress, and anti-spoof
kernel program. It verifies the realized policy, drops every handle, exits,
and is removed before Codex, project code, or credentials are admitted. The
environment receives no `NET_ADMIN`, `NET_RAW`, BPF, `SYS_ADMIN`,
namespace-entry authority, TUN/TAP device, raw host-engine endpoint, writable
enforcement state, or inherited setup handle.

Policy-aware DNS, any pass-through gateway, admission health, and the protected
Remote tunnel are owned by one bounded per-project native controller process.
They are not containers
in the project environment. A restart or recreated network namespace returns
to closed admission and repeats the setup and proof transaction. A required
provider cell that cannot realize and independently prove this design fails;
Spacesuit does not add a persistent policy sidecar or weaken the denial. Loss
of the controller, resolver, gateway, inspector, or health path leaves the
kernel or provider data plane default-deny or removes connectivity.

Spacesuit discovers the runtime's interfaces and IPv4/IPv6 routes. It identifies
loopback by its kernel type and the project interface by its owned Docker
endpoint, so interface names and counts may differ across machines. Extra
interfaces are allowed only while down, without addresses or routes. Admission
records the actual inventory and checks it again before work starts and during
monitoring; a meaningful change requires fresh admission.

## Declare the route, not just the hostname

An egress route names one destination, one or more protocols, and the exact
ports. TCP and UDP require ports. ICMP uses its own route with an empty port
list. IP addresses and CIDRs carry an explicit family; malformed addresses,
family mismatches, invalid prefixes, and CIDRs with host bits are rejected
before provider or credential I/O.

```yaml
network:
  mode: default-deny
  dns_servers: [1.1.1.1]
  egress:
    - destination: registry.npmjs.org
      protocols: [tcp]
      ports: [443]
    - destination: 203.0.113.0/24
      protocols: [tcp]
      ports: [443]
  ingress:
    - container_port: 3000
      host_address: 127.0.0.1
      protocol: tcp
      public: false

container:
  engine:
    host: deny
```

The egress routes allow TCP port 443 to the named DNS destination and explicit
CIDR; DNS is limited to the configured upstream. The container port is
published only on host loopback. Because `host_port` is omitted, Spacesuit
allocates a collision-safe port and reports it in status. A non-loopback
publication must set `public: true`; Dev Container or Compose port metadata
cannot substitute for that grant.

Every hostname grant traverses the native pass-through policy gateway so
shared addresses, rebinding, expiry, and controller loss cannot turn a stale
resolution into a broader grant. Only explicit IP-address and CIDR grants may
send direct upstream packets. A changed permitted address set uses another
short-lived atomic setup transaction while work is quiesced or connectivity
remains denied. Credentials for a destination are configured separately.

## Cover every origin

The governed-origin inventory includes the primary environment and Codex
app-server, hooks, services, permitted networked build steps, private-engine
workloads and registry clients, and bounded external-target probes. A backend
that can restrict only the primary container cannot support a denial whose
claim covers an ungoverned sidecar or engine workload.

Optional services, build workers, and engine-created workloads are governed
origins. Spacesuit applies and verifies their network controls before they can
start. It does not start a workload and then attempt to contain it from inside
that workload.

Setup and automated qualification exercise every active Codex route and the full
bypass matrix from every required origin: alternate resolvers, rebinding, tunnels,
proxies, redirects, IPv4/IPv6, undeclared protocols, multicast, host/provider gateways,
private/metadata ranges and publications. Launch installs, reads back and compares
rules before opening the current boot; it does not send packet probes.

The guarantee covers allowed servers, ports and protocols. It does not distinguish
sites sharing one server. For an ordinary hostname connection opening with a TLS
greeting, the shared gateway closes a mismatched name. It does not wait or delay
plain TCP, server-first or UDP traffic. This initial barrier does not inspect
encrypted later traffic. Managed Codex routes require TLS with exact SNI throughout
their initial handshake. The gateway never decrypts traffic or installs a traffic CA.

## Managed Codex egress and TLS

In an effective default-deny posture, Spacesuit derives required Codex model
and authentication routes from the resolved active provider configuration and
the opaque authentication-mode discriminator. Default API-key use selects
`api.openai.com:443`; ChatGPT-backed use selects `chatgpt.com:443`; managed
refreshable ChatGPT authentication also selects `auth.openai.com:443`; and a
custom provider must supply one exact HTTPS `base_url` host and port.

An endpoint that is dynamic, non-HTTPS, credential-bearing, IP-literal, or
otherwise inexact fails before environment mutation. A generic
`provider-endpoint`, wildcard, suffix, proxy, or general-egress route cannot
substitute. Spacesuit preserves end-to-end provider TLS: the selected outer
enforcement path never terminates or intercepts TLS, injects a trust anchor,
substitutes a certificate, or inspects plaintext.

## Protected product transports

The official Codex app-server runs inside the selected environment. Radio can
drive it through backend exec/attach using standard input and output. In that
mode there is no app-server network listener, and Radio does not depend on
official Codex Remote.

When the owner enables official Codex Remote, its matched native client reaches
the app-server WebSocket through a controller-owned authenticated backend raw
tunnel whose endpoint exists only on host loopback. This is not a runtime
container port publication or general forwarding path, does not carry arbitrary
project traffic, and does not create environment egress. It is absent when
Remote is disabled.

Radio is also separate from project egress. The trusted host Radio controller
opens outbound Slack Socket Mode and Web API connections over TLS. Enabling
Radio does not give project workloads a Slack route or provider credential.
The Slack WebSocket and the optional Codex Remote WebSocket are unrelated:
Slack is host-initiated provider connectivity, while Remote is a protected
host-loopback product transport. See [Radio and Slack](radio-and-slack.md).

## Engines and containment

An unrestricted raw host-engine endpoint is expanded authority and voids a
verified policy-containment verdict. A process that controls it may create
workloads with alternate networking, mounts, or privilege, so narrower network
controls cannot be claimed to contain that authority.

Containment is eligible only when host-engine access is denied or when a
closed typed native host engine interface constrains every relevant operation
outside workload authority. The selected mechanism must cover equivalent
sockets, named pipes, TCP or vsock endpoints, proxies, credentials,
environment indirection, and engine-created workloads. Every created workload
must be enrolled before start. Current negative tests from every applicable
origin must prove the result before Spacesuit calls it enforced.

## Enforcement loss and recovery

Docker and Kubernetes preserve installed rules, admitted work and authenticated
remote control of the same boot when the Controller, engine or inspection channel
cannot be observed. Chat, steer, interrupt and reconnect remain available through
reachable existing transports. Status is degraded; it does not claim fresh inspection.
New boots, new credentials and authority changes are blocked. A replacement or unknown
boot cannot inherit the prior admission.

If the gateway or resolver is down, its routes are unavailable without a direct
fallback. A transport cannot carry messages while it is down. Hub loss affects Radio;
other reachable clients can still operate. Services and authenticated routes recover
automatically without restarting the agent or replaying uncertain requests. Matching
live rule/identity inspection restores healthy status.

Observed protection drift cuts existing and new traffic and stops governed compute
while preserving durable data. Incomplete or unverifiable halt is a visible critical
condition. Recovery requires the unchanged plan, stabilized health and exact installed
state. Every fresh boot starts closed. Packet checks remain setup and qualification
work. See ADR-013 in the canonical specification for the exact state contract.

Use `spacesuit policy` to inspect exact requested, effective, realized, and
verified authority, and `spacesuit status --format json` for recorded
environment compatibility. A denied connection is not repaired by silently
adding general egress, disabling TLS verification, or turning off enforcement.

See [capabilities and authority](../concepts/capabilities-and-authority.md),
[host integration](host-integration.md), and
[doctor and diagnostics](../operations/doctor-and-diagnostics.md).
