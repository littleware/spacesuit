# Contributing

Keep each change coherent, reviewable, and backed by evidence. A pull request
describes the user-visible behavior, interfaces it changes, security and state
impact, exact build and test commands, supported-platform evidence, migration
or compatibility effects, documentation updates, and known limitations.

Do not work directly on `main`. Preserve unrelated user changes and keep one
logical product change per branch. Configuration and machine interfaces remain
strict, versioned, typed, and redacted.

No denial is documented as enforced without a negative test. Unsupported
runtime or target behavior fails rather than silently weakening the plan.
Cleanup requires exact ownership proof, and destructive tests use isolated
fixtures whose targets are verified before mutation.

See [release quality](release-quality.md), the
[security model](../security/model.md), and
[configuration reference](../reference/configuration.md).
