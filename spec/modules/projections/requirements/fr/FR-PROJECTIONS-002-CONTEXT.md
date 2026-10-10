---
id: FR-PROJECTIONS-002-CONTEXT
aliases: []
type: fr
title: Materialize explicit development context
status: draft
module: projections
owners: ['@emyhrer']
priority: must
risk: medium
created: '2026-07-20'
updated: '2026-10-09'
derived_from: [HLR-PLATFORM-001]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-002, NFR-PLATFORM-PRIV-001]
---

# FR-PROJECTIONS-002-CONTEXT: Materialize explicit development context

## Requirement statement

The system SHALL explicitly materialize selected Git, SSH, cloud,
instructions, skills, MCP, certificates, Codex configuration, files, and
environment context without copying a whole home or inheriting a whole host
environment. A selected Git-backed context source SHALL bind a credential-free
URL, exact requested ref, resolved commit, selected-content digest, optional
host-fetch-only authentication handle, includes, excludes, refresh policy,
immutable cache identity, and fail-closed drift policy. Local overlays SHALL
override only owner-declared paths under a deterministic total precedence.
When optional custom Codex commit attribution is configured, the system SHALL
materialize one root-owned managed requirements file that gives the exact
trailer instruction and synchronously denies only statically visible direct
Git commit messages containing an empty or different `Co-authored-by` trailer.
The selected defaults SHALL include only the user's local Codex `AGENTS.md`
and `AGENTS.override.md` when present, unless
`agents.codex.personal_instructions` is explicitly false. These copied personal
files SHALL use the environment's native global discovery location without
rewriting repository instructions or importing adjacent Codex-home content.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Selected context
```gherkin
Given configuration selects exact context sources includes exclusions and targets
When materialization completes
Then only selected content appears at native consumer-discovered paths with deterministic precedence
```

### AC-2: Ambient context
```gherkin
Given an undeclared host variable credential context or home file exists
When the environment starts
Then the undeclared item is absent and cannot affect configured precedence
```

### AC-3: Git identity and HTTPS hosts
```gherkin
Given explicit Git name email HTTPS host credentials remotes and managed workspace paths are configured
When Git context is materialized
Then name and email are deterministic each credential is scoped to its exact host and safe-directory contains only the managed workspace paths
And no wildcard safe-directory ambient credential helper or undeclared host credential is introduced
```

### AC-4: Opt-in SSH context
```gherkin
Given the user explicitly selects an SSH agent and or read-only keys SSH config and known_hosts sources
When SSH context is materialized
Then only those sources are exposed the key copies are read-only and host-key verification remains required
And no SSH agent key config or known_hosts file is projected when opt-in is absent
```

### AC-5: GitHub CLI authentication
```gherkin
Given GitHub CLI authentication is explicitly configured as an opaque projection or an independent environment-local persistent login
When gh runs in the environment
Then the official GitHub CLI consumes only the selected mode and Spacesuit neither implements GitHub authentication nor imports adjacent host state
```

### AC-6: Reproducible Git-backed context
```gherkin
Given the owner selects an additional Git-backed instruction skill MCP Codex-configuration or file context with an exact ref and optional host-fetch authentication handle
When the controller resolves and materializes the source
Then the resolved commit selected-content SHA-256 digest immutable cache key includes excludes and deterministic precedence are recorded before publication
And authentication remains host-fetch-only and no repository file can choose a host path credential or authentication handle
And host retrieval creates no environment network route or credential
```

### AC-7: Explicit local overlay
```gherkin
Given an owner-configured local overlay names exact relative override paths without patterns and a unique precedence
When it is merged over a verified Git-backed context
Then only those paths replace lower-precedence content and the effective manifest is deterministic
And an undeclared collision equal precedence or upstream ref or content drift fails closed without changing the prior complete target
```

### AC-8: Project instructions and skills are active
```gherkin
Given the owner declares zero or more ordered trusted project context files and ordered local or Git-backed Codex skill sources
When the workspace is prepared or refreshed
Then Spacesuit publishes the effective instructions and skills at the pinned Codex release's native discovery locations using deterministic precedence
And each context file has its own cryptographically random atomically collision-verified workspace name
And the workspace AGENTS.md begins with one exact @ reference per generated name in configured order while preserving the project's authored content and normal Git status
```

### AC-9: Optional managed commit attribution

```gherkin
Given a project configures one custom Codex commit-attribution identity
When the environment is activated before Codex starts
Then /etc/codex/requirements.toml contains the escaped authoritative instruction and one synchronous managed PreToolUse Bash handler using the fixed image helper
And direct commits with a visible different or empty trailer are denied while matching or absent trailers and unrelated commands are allowed
And removing the setting removes only an unchanged Spacesuit-owned requirements file
```

### AC-10: Personal instructions follow the user

```gherkin
Given personal instruction propagation is enabled by default or explicitly true
And the requesting user's local Codex home contains personal instruction files
When native launch or managed reconnect prepares an environment
Then only AGENTS.md and AGENTS.override.md are captured at their native global filenames
And a fresh Codex session layers their effective guidance with repository and nested guidance
And an explicit false disables source access and removes only unchanged owned prior copies
And a missing source is a normal absence while unsafe source or destination conflicts fail visibly
```

The source home honors local `CODEX_HOME`; its absence uses the native home plus
`.codex`. Controller-side restart uses the registered snapshot and never reads
the Controller's home. Local edits and deletion apply at the next local
launch/reconnect. Personal files retain native override selection, remain private
runtime data, and confer no additional execution authority.

## Data requirements

- Inputs: Explicit selected Git identity and per-host HTTPS credential handles,
  managed safe-directory paths, opt-in SSH agent/key/config/known_hosts sources,
  GitHub CLI authentication mode, cloud, instruction, skill, MCP, certificate,
  Codex-configuration, file, and environment sources with includes, excludes,
  target claims, precedence, permissions, and lifetimes; Git-backed context
  URL, exact ref, resolved commit, selected-content digest, optional opaque
  host-fetch authentication handle, immutable cache policy, drift policy, and
  owner-declared local overlays.
- Outputs: Owned consumer-specific files or environment values, deterministic materialization manifest, source-version metadata, and secret-free receipt.
- Validation rules: Materialize only selected entries at native
  consumer-discovered targets; apply precedence as a unique deterministic
  total order; scope HTTPS credentials to their declared hosts; limit Git
  safe-directory to exact managed workspace paths; require explicit opt-in for
  every SSH source, read-only key delivery, and host-key verification; keep
  GitHub CLI authentication provider-owned and isolated to the selected
  projected or environment-local mode. For Git-backed context, reject embedded
  URL credentials, moving or unresolved refs at publication, resolved-commit
  or selected-content-digest drift, mutable cache entries, implicit overlay
  replacement, and repository attempts to select a host path or authentication
  handle. Reject wildcard safe-directory, whole-home copy, whole-host
  environment inheritance, undeclared credentials, and target escape.
  Require each `explicitOverrides` item to be one exact contained relative path
  without glob syntax that is selected by the overlay, not excluded, and
  actually collides with lower-precedence content. Non-colliding selected
  overlay paths may be added. Reject any colliding overlay path not present in
  that list and any unused override declaration.
  When the exact ref kind is `commit`, require it to equal `resolvedCommit`.
  Derive the cache key from the canonical credential-free URL identity,
  resolved commit, context kind, canonically sorted include/exclude selectors, and
  selected-content digest; never cache authentication material.
  Host retrieval is controller-side acquisition only: it creates no
  environment route, DNS authority, credential, or backend identity.
  Each `spacesuit_context.injection.files` source receives an independently
  generated cryptographically random suffix. Before publication, the complete
  candidate name is checked against every filesystem entry (including links
  and broken links) and every Git-index entry, then reserved atomically. The
  resulting exact `@<generated-name>` references are first in the effective
  root `AGENTS.md` in configured order, followed by one blank separator and the
  unchanged authored content. Names remain stable for the managed workspace
  lifetime. Injection is repeatable, repairs reset content without duplicate
  references, is excluded from ordinary Git operations, and preserves or
  restores the authored file and its prior index flags. A source-set change or
  cleanup removes only ownership-proven generated files, references, and exact
  exclude entries. Skill sources use a deterministic order of project repository,
  explicit owner overlay, configured Git-backed collections, and packaged
  built-ins, with an explicit per-skill override required before a lower
  source replaces a project skill. Only selected skills reach the native Codex
  skill directory.
  Managed commit-attribution requirements use exclusive path ownership:
  create or update only an absent or previously proven unchanged Spacesuit-
  owned `/etc/codex/requirements.toml`; reject unowned files, links,
  non-regular files, and digest drift; and remove only an unchanged owned file
  when configuration becomes absent. User/project/session/plugin hooks remain
  discoverable because managed-only hook mode is never enabled.

## Error handling

- `PRJ_SOURCE_UNAVAILABLE` may retry only the exact declared source. `PRJ_TARGET_COLLISION` and invalid precedence are non-retryable until configuration changes.
- `PRJ_CONTEXT_UNSAFE` blocks wildcard safe-directory, cross-host HTTPS credential reuse, writable SSH keys, disabled host-key verification, or mixed GitHub CLI authentication modes before materialization.
- `PRJ_CONTEXT_DRIFT` blocks publication when an exact ref resolves
  differently than its accepted plan, selected content differs from its
  digest, or an immutable cache entry does not match both commit and content
  digest. A new resolution requires the configured refresh workflow and a new
  accepted plan; it never silently follows the ref.
- Failure discards owned staging and never searches ambient home files, environment variables, or credential stores for a substitute.

## Edge cases to test

1. include and exclude patterns select the same entry.
2. two selected sources target one native discovery path with equal precedence.
3. a selected configuration embeds an absolute or escaping host path.
4. undeclared host variables and adjacent home files contain unique sentinels.
5. two HTTPS hosts attempt to share a credential outside their declared scope.
6. SSH agent socket replacement, writable key mode, missing known host, hashed
   known_hosts entry, changed host key, wildcard SSH config, and opt-in absent.
7. projected and persistent GitHub CLI authentication are both selected.
8. a Git URL embeds user information or a token, a ref disappears or moves,
   selected content changes under an equal commit, or an immutable cache entry
   has the wrong digest.
9. duplicate precedence, equal-precedence collision, an overlay path not in
   `explicitOverrides`, and a repository file that names a host path or auth
   handle.
10. missing, untracked, and tracked `AGENTS.md`; zero, one, and multiple
    context sources; same-basename sources; existing files, directories,
    symlinks, broken symlinks, and Git-index-only entries at candidate names;
    repeated injection, reconnect, reset, authored edits, source removal,
    refresh, and cleanup. Generated context must remain invisible to normal Git
    operations, references must remain ordered and unique, and cleanup must not
    remove an unowned entry.

## Observability evidence

- Materialization manifest and precedence trace, per-host Git credential map,
  exact safe-directory list, SSH opt-in/permission/host-key-verification report,
  GitHub CLI authentication-mode receipt, target tree inspection, private
  resolved-commit/selected-content/cache receipts, overlay decision trace,
  selected/adjacent sentinel results, source access inventory, permissions,
  and proof that whole-home, ambient-environment, and repository-selected host
  authority remained absent. Exported evidence uses evidence-scoped keyed
  pseudonyms and result classes rather than raw URL, commit, content/cache
  digest, host path, authentication handle, or repository bytes.

## Open questions

- None.
