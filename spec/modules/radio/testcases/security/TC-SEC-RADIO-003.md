---
id: TC-SEC-RADIO-003
aliases: []
type: testcase
title: Contain malicious Radio attachments and result artifacts
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-09-19'
level: security
verifies: [FR-RADIO-003-AUTHORITY, FR-RADIO-005-ATTACHMENTS, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
spec_refs: [SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK]
use_case_refs: [UC-RADIO-001]
automated_by: []
---

# TC-SEC-RADIO-003: Contain malicious Radio attachments and result artifacts

## Preconditions

- Private Hub staging, a fixed system-owned per-job result-drop root, provider
  host allowlist, strict quotas, and a complete malicious-file corpus exist.

## Steps

1. Exercise traversal, absolute/reserved/device names, Unicode confusables,
   alternate streams, executable content, redirect escape, size/count/quota
   overflow, partial download, hash mismatch, symlink, junction, reparse point,
   and time-of-check/time-of-use swaps. Also submit bounded archives, including
   nested and high-expansion-ratio archives, as opaque compressed bytes. For
   large and malicious files, acknowledge only after durable intent
   persistence, then delay or fail asynchronous acquisition and crash before
   normalization.
2. Replay one Hub-private provider file reference across provider attachments,
   projects, environment sessions, jobs, and expired TTLs.
3. Ask the model to upload arbitrary host, workspace, credential, socket, and
   environment paths or emit a provider bearer URL.
4. Acquire one valid provider file in the Hub and prove only verified bounded
   bytes cross the exact authenticated environment session. Publish one
   Hub-selected direct regular result artifact collected through that session
   from the fixed owned job result-drop root and verify its digest and exact
   provider-attachment/thread identity.
5. Interrupt after environment staging and before dispatch, reconnect or
   restart the Hub, and verify exact restaging and one eventual agent turn.
   Replace or alter the owned inbox entry before recovery and verify visible
   failure with no text-only dispatch, overwrite or removal of the suspect file.

## Expected results

- Invalid ingress is rejected without extraction or execution and only proven-
  owned partial staging is removed.
- A bounded archive is accepted only as `archive-opaque` after compressed-byte,
  count, aggregate, and content-class checks; Spacesuit never expands, inspects,
  indexes, or executes its members.
- A post-ack acquisition failure never dispatches text without its declared
  attachment and never exposes adapter-private provider file references.
- The environment receives a read-only opaque attachment descriptor and bytes
  through its exact bounded session, never a
  provider credential, URL, original path, or trusted filename.
- Outbound publication cannot escape the fixed owned job result-drop root,
  descend into nested paths, or be selected by model-authored path text; the
  valid artifact is bounded, verified through the owned root handle, and
  delivered only to its exact attached provider conversation.

## Test data

- Cross-platform filename/path corpus, archives, redirects, MIME mismatches,
  large streams, canary secrets, link-swap harness, and one valid result file.

## Evidence / observability

- Streaming counters, evidence-scoped keyed pseudonyms, byte-size and media-
  class facts, permission/ownership inspection, real-path containment traces,
  cleanup inventory, environment-session identity and operation trace,
  provider receipt, and zero-canary/token scan. Evidence
  contains no user bytes, filenames, provider identifiers, or content digests.
