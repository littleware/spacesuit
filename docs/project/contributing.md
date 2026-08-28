# Contributing

Spacesuit changes often cross configuration, runtime behavior, security claims,
state, machine output, tests, and documentation. Keep each contribution one
coherent product change with evidence that those surfaces still agree.

## Before changing implementation

Describe the user-visible behavior, supported platforms, affected capability
paths, state scopes, external interfaces, failure behavior, and acceptance
evidence. Resolve conflicts in the product documentation before implementing a
different behavior.

Do not work directly on `main`. Preserve unrelated user changes and use one
logical product change per branch and review.

## Configuration and interfaces

`.devcontainer/spacesuit.yaml`, resolved plans, component bindings, machine envelopes,
operation requests and results, journal records, receipts, and compatibility
manifests are strict versioned interfaces. New fields need validation,
semantics, redaction, compatibility, plan-diff, negative, and unknown-field
tests.

Do not add a provider-native escape fragment or free-form map where a typed
product decision belongs. Command-line options may select or render authority;
they cannot grant it.

## Security changes

State the trusted control, every workload origin it covers, admission order,
inspection method, negative probes, enforcement-health behavior, and residual
risk. No denied behavior is documented as enforced until the negative test
passes on every claimed real platform combination.

Do not fix an unsupported request by silently widening a route, changing a
mount mechanism, substituting an engine, importing ambient credentials, or
falling back to host execution.

## State and cleanup

Every created resource needs stable ownership, an immutable provider receipt,
a lifecycle scope, recovery behavior, and exact cleanup proof. Destructive
tests use isolated fixtures and verify the resolved absolute targets before
mutation. Ambiguous resources remain untouched.

Changes to hooks or external actions must declare idempotency, bounded retry,
or compensation. A timeout alone is not evidence that retry is safe.

## Pull request evidence

A contribution describes:

- user-visible behavior and interfaces changed;
- requirement and acceptance behavior covered;
- security, privacy, state, and cleanup effects;
- exact build, lint, unit, contract, integration, and security commands;
- platform-specific results on every affected real combination;
- failure-injection, negative, concurrency, and recovery results;
- migration, update, rollback, and compatibility effects;
- documentation and visual changes; and
- known limitations or rejected combinations.

Keep generated evidence bounded and free of secrets, prompts, model output,
private source, and host-private paths.

## Documentation

Treat the README and handbook as product interfaces. Update behavior, commands,
configuration, limitations, platform claims, links, examples, and evidence in
the same contribution. New visual assets must be independently created from the
Spacesuit brief, accessible, dependency-free, and recorded in provenance.

See [release evidence](release-evidence.md), [security model](../security/model.md),
and [configuration](../reference/configuration.md).
