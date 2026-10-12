---
id: FR-BACKEND-KUBERNETES-005-ISOLATION
aliases: []
type: fr
title: Preserve authority boundaries on the hosting cluster
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-12'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Hosting authority and network protection

## Requirement statement

The system SHALL keep provider/session credentials in the Hub, hosting API
authority in the Controller and project credentials in their declared destinations.
The environment, source helper, policy Pod and network engine receive no hosting
API token. Untrusted project, workload, model and provider content cannot select
infrastructure effects.

Spacesuit's own network engine SHALL install the shared compiler's rules in both
modes. Admission consists of installing those rules, reading the actual kernel
state back and comparing its normalized digest with the compiled digest. No packet
probe runs at launch on Docker or Kubernetes. Packet verification belongs to shared
compiler/inspector tests, acceptance and the installation setup check.

Default mode permits sudo inside a Pod user namespace while denying NET_ADMIN and
NET_RAW over its network. Strong mode has zero capabilities, no root or sudo and
no privilege escalation. The filter installed automatically on each eligible node
is required container protection; missing or mismatched protection leaves the
environment closed. Codex runs inside that isolation with its own approvals and
sandbox bypassed. Nested Codex sandbox compatibility is qualified separately and
does not authorize or gate the container's admission.

In strong mode, an agent can open connections only to the servers behind the names
and addresses the project allows, on the allowed ports and protocols. Everything
else is dropped in the kernel, by rules the agent cannot change. What it does not
decide: which site the agent talks to on a server that hosts several.

Hostname routes use the policy resolver and gateway; an answer address never
becomes a direct workload grant. Encryption stays intact. For an ordinary hostname
route that opens with a TLS greeting, the stated name must match the route name;
otherwise the gateway closes it. Non-TLS, server-first and UDP traffic passes
without waiting for a greeting. This name check is a barrier, not part of the
guarantee. Managed Codex routes require TLS and the exact name. Grants do not
change during execution; a change requires stop and a fresh start.

The Controller creates the policy Pod together with the environment Pod and gives
it the environment's address when known, in parallel with container startup and
rule installation. It opens the supervisor
only when rule read-back matches and, in strong mode, the policy Pod is ready.

A new boot starts closed. Controller/API/engine observation loss preserves installed
rules, admitted execution and authenticated remote control of the same boot. New
boots, credential delivery and authority changes are blocked on both backends.
Observed drift installs drop-all, including cutting already-open connections, then
stops the environment. Policy loss closes hostname paths. Recovery requires current
identity and read-back; no old boot receipt authorizes a new boot.

## Acceptance criteria

```gherkin
Given default and strong environments with installed rules
When runtime-user or sudo code attempts an ungranted peer node API or metadata path
Then the kernel denies the path and the workload cannot change its rules
And allowed work and authenticated private transport succeed

Given a strong hostname route
When allowed TLS plain TCP server-first or UDP traffic uses it
Then the route preserves its permitted server protocol and port behavior
And a TLS greeting stating another name closes that connection

Given an admitted environment with an already-open connection
When actual rules drift
Then drop-all cuts that connection and blocks new ones before normal stop
```

## Data, errors and verification

K02, K06, K14-K17, K20-K22, K27-K30 and K33-K35 cover authority, current read-back,
all supported origins, protected destinations, IPv6 denial, control loss and exact
cleanup. Packet tests use healthy positive controls. Object acceptance and a timeout
alone do not prove denial. The network design defines trusted authority and its limits.
