---
id: FR-ENVIRONMENT-005-RADIO-SESSION
aliases: []
type: fr
title: Expose one bounded authenticated Radio session per environment
status: draft
module: environment
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-29'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-007, HLR-PLATFORM-008]
depends_on: [FR-ENVIRONMENT-001-IMAGES, FR-ENVIRONMENT-003-RUNTIME]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# FR-ENVIRONMENT-005-RADIO-SESSION: Expose one bounded authenticated Radio session per environment

## Requirement statement

Each Radio-enabled environment SHALL expose one private authenticated session.
The authenticated transport and forced command select the connected environment;
the client's cached project, environment, app-server or generation observations
SHALL NOT be an additional permission check. Every connected authorized client
SHALL be able to command that environment, irrespective of client or environment
age. It SHALL relay only bounded official app-server
frames and the exact attachment/result operations required by Radio. It SHALL
hold no provider credential, runtime credential, lifecycle API, arbitrary
shell API, or route to another environment.

The endpoint SHALL be a prebuilt Rust binary in the project image and SHALL be
invoked through a per-environment restricted credential. It SHALL not be built
or downloaded during project launch.

## Scenarios / acceptance criteria

For an explicitly enabled collaboration caller, the Hub MAY stage bounded
challenge/result bytes, scoped opaque provider references and requested provider
content through the existing attachment operation. These SHALL remain inert
tool data, carry no provider credential or URL capability, and grant no runtime
authority. IFC-ENVIRONMENT-RADIO-SESSION-001 revision 4 retains wire version
3.0.0 and all file/route checks; no coordinated endpoint upgrade is required.

### AC-1: Exact authenticated session

```gherkin
Given the Hub has an authorized private credential for one running environment
When it opens the restricted session and presents the expected contract version
Then the endpoint returns the exact project environment app-server and generation identity
And app-server frames and bounded file operations become available
```

### AC-2: Authentication and connected-client authority

```gherkin
Given a credential target path or contract version is invalid
When a session is attempted
Then it fails before app-server traffic or file mutation
And it cannot fall back to another environment shell or path

Given a client authenticates to an environment using a supported session protocol
And its saved environment or process observations differ from that endpoint
When it sends a supported command on that connection
Then the endpoint executes it against its configured app-server
And cached identity or generation differences do not refuse that command
And message content cannot change the transport-selected destination
```

### AC-3: Bounded files

```gherkin
Given an authenticated session stages an attachment or collects a result
When the request names only its derived owned path and exact digest and length
Then direct regular bytes within the frozen limits are transferred atomically
And links escapes conflicting destinations changed bytes and excess counts or sizes fail closed
```

### AC-4: Verified attachment restaging

```gherkin
Given an attachment already exists at its exact derived owned inbox path
When a fresh stage request supplies the same length digest and bytes including after reconnect
Then the endpoint verifies the existing direct regular file and returns the same read-only path
And an altered unsafe or unstable entry fails without replacement or removal
And no app-server command is replayed by staging recovery
```

### AC-5: Safe attachment-removal recovery

```gherkin
Given the authenticated session and owned inbox are valid
When a fresh removal names an exact derived owned attachment that is already absent
Then removal succeeds including after reconnect or loss of the original removal response
And invalid roots unsafe entries and other storage failures still fail closed
And no other file operation or app-server command is replayed
```

## Data requirements

- Inputs: contract version, stable project/environment/app-server identities,
  environment generation, operation correlation, bounded JSON frame or file
  metadata, and optional exact body bytes.
- Outputs: exact handshake, app-server frame/poll result, file receipt or
  bounded result descriptors and bytes, and typed error.
- The session retains no provider event history, transcript, credential, or
  independent lifecycle state.

## Error handling

Authentication, framing, size, digest, path, app-server,
and storage failures are typed and reveal no content. Retryability distinguishes
transport loss from invalid authority or input.

## Edge cases to test

1. Reconnect with older and newer cached observations and simultaneous authorized clients.
2. Truncated, oversized, invalid-JSON, and unexpected binary frames.
3. Symlink, traversal, case collision, byte-change, and storage exhaustion.
4. Endpoint or app-server restart between an acknowledged request and result.
5. Removal response loss followed by a fresh request for the same absent
   attachment, with missing/replaced roots and unsafe entries as negative controls.

## Observability evidence

Redacted stable IDs, generations, operation kinds, byte counts, and typed
outcomes only. Frames, filenames, paths, and file bytes do not enter logs.

## Open questions

- None.
