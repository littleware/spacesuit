# Codex boundary

Spacesuit uses the official Codex client and environment harness as a matched
pair. It supplies the execution boundary around them without becoming a new
client, authentication service, or protocol implementation.

## Exact release pairs

`codex.version` accepts `latest` or one exact semantic version. A range,
partial version, channel alias, or `v`-prefixed value is rejected before
discovery.

For each start or open, Spacesuit resolves exactly once:

- the official native client for the host operating system and architecture;
- the official Linux harness for the environment architecture;
- verified artifact identities and digests; and
- compatibility evidence for that exact pair and scenario corpus.

The client and harness must report the same release and compatible
architecture. Evidence for another release, platform, architecture, or test
corpus cannot be attached to the session.

With an exact pin, a verified private cache can survive a metadata outage.
`latest` is an explicit rolling-version policy: Spacesuit resolves the current
official latest release on every new session and acquires the matching native
and Linux artifacts when needed. During a transient discovery outage it may
use only the most recent exact pair that previously passed integrity,
equality, compatibility, and the accepted scenario corpus, with a prominent
stale-discovery warning and the concrete version. If discovery succeeds and a
newer release is known but incompatible or unverifiable, `latest` fails rather
than silently choosing the older cache.

## Transport

The harness is published only through authenticated host-loopback transport.
The endpoint and authentication material are protected fields owned by
Spacesuit. Project configuration and pass-through Codex arguments cannot
replace them, bind them publicly, or redirect them to a host harness.

Official protocol bytes remain opaque. Spacesuit supervises transport state,
process state, attach/reconnect timing, and termination, but does not decode
frames or copy them into logs and diagnostics.

## Where tools run

The following execute inside the selected environment:

- direct shell commands and shell escapes;
- MCP servers started for the project;
- hooks, skills, and project instructions;
- Git, file search, builds, tests, browsers, and infrastructure clients;
- official Codex subagents and their direct tools; and
- other processes launched by those tools.

Host executables are not a fallback. Host resources are reachable only through
their configured projections or capabilities.

## Native interaction

Spacesuit preserves official interactive behavior: new and resumed sessions,
forks, reconnect, interruption, concurrent sessions, approvals, attachments,
slash commands, status lines, MCP, skills, hooks, Git, search, and subagents.

Clipboard images, dragged files, and path attachments use the official native
client behavior. When the client transfers attachment bytes through the
official connection, Spacesuit treats those bytes as opaque session data; it
does not create a general host mount or copy them into controller logs. The
complete attachment and terminal-resize corpus is qualified for every supported
native-client/Linux-harness pair. A release whose attachment behavior requires
an unconfigured host path or a host-side tool is incompatible rather than
quietly reduced.

Unknown Codex arguments pass through byte-for-byte unless they conflict with a
protected endpoint/version/cwd field or a documented compatibility rule.
Spacesuit does not grow a second parser for the Codex command surface.

## Headless interaction

Headless execution preserves prompt argument, prompt file, or stdin input;
upstream event order; final output; stdout/stderr meaning; cancellation;
timeout; signal handling; and the observed child exit status.

JSON and JSONL wrappers add stable operation metadata without interpreting
model content. Buffer size, retained bytes, retention time, and consumer-stall
limits are explicit. If backpressure cannot be handled without dropping or
reordering events, Spacesuit terminates the run with a distinct bounded
backpressure outcome.

## Radio interaction

Radio uses a verified official Codex SDK driver inside the selected
environment. It starts or resumes the opaque upstream session, streams bounded
progress and final output, and invokes only accepted steering and interruption
surfaces. Spacesuit does not rebuild session context from Slack history or
translate Slack messages into Codex application-protocol frames.

The trusted host Radio controller holds Slack credentials and outer authority;
the SDK driver holds neither. An unexpected in-band approval or interactive
question surface that the accepted SDK contract cannot represent fails visibly
instead of being answered, screen-scraped, or synthesized. A question in
ordinary final prose is answered by the next normal Radio turn.

## Failure behavior

- A corrupt or unverifiable artifact is discarded and never executed.
- A compatibility mismatch does not retry another version silently.
- Ordinary transport loss may reconnect the same exact pair and session.
- Enforcement loss disconnects immediately and blocks reconnect until the
  unchanged plan and denial evidence are verified again.
- Authentication rejection remains official Codex behavior; Spacesuit owns
  only safe one-way delivery of the host authentication snapshot.

Controller logs contain release keys, public error codes, digests, process
states, and timing metadata, not prompts, model payloads, auth values, or
protocol frames.

See [authentication and Git](../guides/auth-and-git.md),
[headless use and worker pools](../guides/headless-and-pools.md),
[machine output](../reference/machine-output.md), and [Radio](radio.md).
