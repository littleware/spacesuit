# Codex boundary

Each session resolves `codex.version`, defaulting to `latest`, to one exact
official release. The native host client and Linux harness must match. A known
newer release that cannot form a verified compatible pair blocks launch. A
transient discovery outage may use only a previously verified pair and must
show a prominent stale diagnostic.

The harness is reachable only through authenticated host-loopback transport.
Tools, shell escapes, MCP, hooks, skills, instructions, Git, file search, and
official subagents execute inside the selected environment. Unknown compatible
Codex arguments pass through unless a documented safety or compatibility rule
requires rejection. There is no host harness fallback.

Compatibility qualification exercises interaction, attachment, tools, shell,
MCP, instructions, skills, subagents, approval, reconnect, cancellation, and
process location on every supported native-host and local-runtime combination.
External target access is a governed tool capability, not a substitute Codex
harness transport.
