# Product status

Spacesuit is currently a product contract under review. The repository does not
yet publish an installable CLI, runtime artifacts, or release evidence.

The README and handbook describe one finished product milestone. Status below
records evidence maturity, not a reduced or staged feature set, so
present-tense design language is never mistaken for an implementation or
support claim.

## Status vocabulary

| Status | Meaning |
| --- | --- |
| Draft contract | Public behavior is being reviewed and may still change |
| Ratified contract | Product behavior and acceptance criteria have been accepted |
| Implemented | The behavior exists in product code but has not necessarily passed its complete release matrix |
| Verified | Required positive, negative, fault, recovery, and platform evidence has passed |
| Released | A signed product artifact includes the verified behavior |

“Documented,” “implemented,” and “supported” are different claims. A successful
demo on one machine is not release evidence for another native host,
architecture, runtime, or enforcement mechanism.

## Current evidence

| Surface | Current status | Evidence available now |
| --- | --- | --- |
| Product and security contract | Draft contract | README and linked handbook |
| Native host CLI | Not implemented in this repository | None |
| Dev Container lifecycle | Not implemented in this repository | Normative design only |
| Native Codex client/harness pairing | Not implemented in this repository | Normative design only |
| Capability compilation and enforcement | Not implemented in this repository | Normative design only |
| Network, credential, engine, and target controls | Not implemented in this repository | Normative design only |
| Headless execution and worker pools | Not implemented in this repository | Normative design only |
| macOS and Windows qualification | Not verified | Planned acceptance matrix only |
| Installable or signed release artifacts | Not released | None |

Until a surface is implemented and verified, examples in this handbook define
the intended interface and acceptance behavior. They are not commands that can
be run from this documentation-only branch.

## How support becomes a claim

A capability becomes publicly supported only when its exact combination of
host, architecture, runtime, configuration version, environment artifact, and
enforcement mechanism has:

1. a ratified contract;
2. product implementation;
3. positive tests for the requested behavior;
4. negative tests proving claimed denials;
5. fault, recovery, and destructive-safety evidence;
6. native platform evidence from the applicable matrix; and
7. a signed release artifact containing the tested implementation.

The [release quality contract](release-quality.md) defines the complete gate.
The [platform capability matrix](../reference/platform-capability-matrix.md)
defines which combinations require independent evidence.
