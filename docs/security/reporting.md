# Security reporting

When available, use **Security** and **Report a vulnerability** on GitHub.
If the option is missing, open an issue titled **Private contact requested**
with no other details. Wait for the maintainer to arrange a confidential
channel before sharing any information about the problem.

Keep vulnerability details out of public issues and pull requests. Never
send credentials, private source, prompts, model output, target identities
or a sensitive diagnostic archive.

## Before reporting

If it is safe to do so, stop affected work without deleting state. Preserve the
operation identity, redacted plan fingerprint, and relevant status result. Do
not broaden permissions, rotate a production credential through the failing
path, or run a destructive cleanup merely to make the problem reproducible.

Use synthetic repositories, credentials, and targets when testing a report.
Revoke any real credential that may have been exposed through the external
provider's own controls.

## What to include

A useful report contains:

- affected Spacesuit release and native artifact digest;
- native host, architecture, local runtime, and exact version facts;
- environment runtime identity, observed native-client identity, and the failed
  required compatibility behavior;
- external-target and network-enforcement versions where applicable;
- redacted resolved-plan fingerprint and relevant capability paths;
- minimal reproduction steps using synthetic data;
- observed authority, expected denial, and the origin from which it was tested;
- whether durable, unowned, host, or external state changed;
- whether credentials were delivered before the failure; and
- the smallest relevant machine records or redacted diagnostic components.

For a Radio issue, also include the Radio state/error code, stable job and
binding pseudonyms from the local diagnostic view, delivery state, and whether
the event was live or reconciled. Do not include Slack tokens, temporary WSS or
private-file URLs, raw workspace/user/channel/thread IDs, prompt or response
text, content digests, or attachment bytes.

Avoid attaching a complete home directory, runtime data directory, kubeconfig,
Docker configuration, repository, or raw log collection.

## Diagnostic bundles

Bundles are local-only and explicit. Spacesuit previews their component and file
manifest before creation and excludes secrets, prompts, model output, user file
contents, and unredacted host-private paths. Review the resulting archive again
before sharing it; redaction cannot know every project-specific sensitive
identifier.

Nothing uploads automatically. A maintainer request for additional data should
identify the exact component and why it is required.

## Disclosure

Allow time for triage, reproduction, remediation, and release coordination
before public disclosure. The repository's private channel is also the right
place to ask whether unusual behavior crosses the documented boundary.

See [security model](model.md), [limitations](limitations.md), and
[doctor and diagnostics](../operations/doctor-and-diagnostics.md).
