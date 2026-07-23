# Security reporting

Report a suspected vulnerability privately to the repository owner or through
the repository's private vulnerability-reporting channel. Do not open a public
issue containing credentials, private source, prompts, model output, or a
sensitive diagnostic archive.

A useful report includes:

- the affected release and native host;
- exact local-runtime and external-target facts;
- the redacted resolved-plan fingerprint;
- reproduction steps using synthetic data;
- observed authority and the expected denial; and
- whether durable, unowned, or external state changed.

Diagnostic bundles are local-only and preview their component/file manifest
before creation. Share only the minimum redacted material needed to reproduce
the issue.
