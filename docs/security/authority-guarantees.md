# Authority guarantees

This page states what an accepted Spacesuit plan means. The guarantees apply
only to supported host, runtime, image, Codex, and target combinations whose
required verification is current.

## The only grant source

One strictly validated `spacesuit.yaml` tree is the sole source of outer
authority. A CLI option, environment variable, repository file, instruction,
hook, image default, Dev Container or Compose field, discovered context, Slack
message, model response, or provider event cannot create or broaden a grant.

Disabled ancestors make all descendants ineffective. Unknown fields,
duplicate keys, ambiguous identities, conflicting targets, unsupported
requests, and unverifiable denials fail before sensitive work is admitted.

## Requested is not enforced

Spacesuit distinguishes configured, requested, effective, realized, verified,
and residual authority. A request is never called enforced merely because it
appears in configuration or because a provider accepted a create call.

For a denial claim, trusted outer controls must:

1. represent the exact request without silent substitution;
2. expose enough state to inspect the realized result;
3. cover every applicable workload origin;
4. pass required allow and negative probes; and
5. remain healthy while protected work and credentials are active.

Loss of enforcement health closes new admission and sensitive delivery and
quiesces affected work until the unchanged plan is proven again.

## Workspace and host separation

`/workspace` is Spacesuit-owned managed state. It is never the host checkout,
a host bind, a copied checkout, or a live writable projection. V1 host inputs
are copied, generated, context-derived, environment-derived, or verified live
read-only. Results leave through explicit owned export or result-delivery
operations.

## Credentials and network

Every credential has an exact source, consumer, delivery channel, and lifetime.
Every route has an exact destination and applicable origins. A credential does
not create a route, and a route does not select a credential. Secret values are
excluded from configuration, plans, arguments, logs, diagnostics, evidence,
images, layers, build caches, and default exports.

## Engines, devices, and privilege

Host-engine access is an explicit broad grant to one exact endpoint and is
reported with its real residual authority. Private engines, registries,
devices, GPUs, root behavior, Linux capabilities, seccomp, user namespaces,
host namespaces, and `SYS_PTRACE` are separate choices. One does not imply
another, and a backend cannot replace an unsupported mechanism silently.

## Ownership and destructive operations

Every mutable resource has a stable owner identity and provider receipt.
Reset, recreate, export, garbage collection, removal, and uninstall preview
their exact state scopes. Spacesuit mutates only resources whose ownership it
can prove; ambiguous or changed candidates remain untouched.

## Codex boundary

The official native Codex client owns the terminal experience, and its exact
matching official harness executes inside the selected environment. Spacesuit
does not implement, decode, proxy, or rewrite the Codex application protocol
and never falls back to a host-side harness. Model-launched tools inherit only
the admitted environment authority.

## Radio boundary

Radio binds one exact Slack owner and private thread to one selected environment
and plan fingerprint. The host controller keeps Slack tokens and provider
connectivity outside the environment; the official SDK driver remains inside.

Remote actions are closed to ordinary turns, bounded attachments, status,
steer, interrupt, and named-job cancellation. Radio cannot change
configuration, grant capabilities, approve escalation, manage secrets, select
or mutate environments, or run arbitrary host commands. Slack sees plaintext
Radio content and metadata; no E2EE guarantee is claimed.

## Explicit non-guarantees

Spacesuit does not claim VM-grade isolation, protection from compromise of the
trusted host/runtime stack, hostile multi-tenant security, semantic DLP,
deterministic model obedience, safe use of deliberately broad grants, or
automatic idempotence of external side effects.

Read the [security model](model.md), [limitations](limitations.md), and
[capabilities and authority](../concepts/capabilities-and-authority.md).
