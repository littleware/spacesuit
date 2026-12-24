---
title: Security
description: How Spacesuit limits and reports what an environment can reach, and where its protection stops.
sidebar: false
aside: false
prev: false
next: false
pageClass: ss-page
---

# Security

<p class="ss-lede">Spacesuit gives Codex broad control inside one environment you chose, and limits and reports every connection outside it.</p>

## What Spacesuit enforces

- **Outside the agent's reach.** Network, DNS, credential, engine and port restrictions are enforced by your computer, the container runtime or the kernel, outside anything Codex controls. The agent cannot change the rules from inside the environment.
- **Proven before work starts.** With strong network control on, Spacesuit installs the network rules and checks them before Codex, project code or credentials enter the environment. If a rule cannot be proven, the launch fails instead of running with weaker protection.
- **Credentials only where you declare them.** Tokens and keys reach only the tools you name, and their values never appear in configuration, plans, logs or diagnostics.
- **What you see is what runs.** `spacesuit policy` reports, for every capability, what you requested, what is in effect, what the runtime actually set up and whether that was verified, without showing a secret.

## What it does not promise

- It limits the damage a misbehaving agent can do. It is not a promise of escape-proof isolation.
- It trusts your computer, the container runtime and the kernel underneath the environment. A compromise there is outside its protection.
- Access you grant is access the agent can use. Spacesuit does not judge intent or censor data sent to a destination you allowed.
- The starter configuration lets a project use your container engine for convenience. Spacesuit reports that as broad access; turn it off when you want the full boundary.
- Slack is not end-to-end encrypted. Slack receives the messages and files you send through it.

## Read more

- [Security model](/docs/security/model.md)
- [Authority guarantees](/docs/security/authority-guarantees.md)
- [Known limitations](/docs/security/limitations.md)
- [Report a vulnerability](/docs/security/reporting.md)
