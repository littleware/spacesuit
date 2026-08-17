"""Adversarial coverage for the owner-attested WP-001 verifier."""

from __future__ import annotations

# specification tooling linkage: TC-ACC-CODEX-001, TC-PERF-PLATFORM-001,
# TC-SEC-PLATFORM-009.

import base64
import copy
import dataclasses
import io
import json
import os
from pathlib import Path
import stat
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

import attest as wp001_attest  # noqa: E402
import verify as wp001  # noqa: E402


STARTED_AT = "2026-08-16T11:30:00Z"
COLLECTED_AT = "2026-08-16T12:00:00Z"
SOURCE_REVISION = "c" * 40
PROBE_EXECUTABLE_DIGEST = "sha256:" + "a" * 64
PROBE_EXECUTABLE_SIZE = 4096
PROBE_BUILD_DIGEST = "sha256:" + "b" * 64
COLLECTOR_EXECUTABLE_DIGEST = "sha256:" + "c" * 64
COLLECTOR_EXECUTABLE_SIZE = 8192
COLLECTOR_BUILD_DIGEST = "sha256:" + "d" * 64
MODEL_TOOL_EXECUTABLE_DIGEST = "sha256:" + "e" * 64

ALL_SCENARIO_IDS = tuple(f"G1-CDX-{index:03d}" for index in range(1, 36))
STDIO_SCENARIO_IDS = tuple(
    scenario_id for scenario_id in ALL_SCENARIO_IDS if scenario_id in wp001.STDIO_OWNED_SCENARIOS
)
WEBSOCKET_SCENARIO_IDS = tuple(
    scenario_id for scenario_id in ALL_SCENARIO_IDS if scenario_id not in wp001.STDIO_OWNED_SCENARIOS
)


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(value, sort_keys=True, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
        newline="\n",
    )


def digest_text(value: str) -> str:
    return wp001.sha256_bytes(value.encode("utf-8"))


def cell_by_id(candidate: dict[str, object], cell_id: str) -> dict[str, object]:
    return next(
        cell
        for cell in candidate["requiredCells"]  # type: ignore[index]
        if cell["cellId"] == cell_id
    )


def fixture_marker(root: Path) -> None:
    write_json(
        root / wp001.FIXTURE_MARKER,
        {"schema": wp001.FIXTURE_ROOT_SCHEMA, "fixture": True},
    )


def create_test_signer(root: Path) -> tuple[Path, str, str]:
    try:
        executable = wp001_attest.trusted_ssh_keygen()
    except wp001_attest.AttestationError as exc:
        raise unittest.SkipTest("trusted ssh-keygen is unavailable") from exc
    private_key = root / "owner-key"
    result = subprocess.run(
        [str(executable), "-q", "-t", "ed25519", "-N", "", "-f", str(private_key)],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
        timeout=10,
        shell=False,
    )
    if result.returncode != 0:
        raise unittest.SkipTest("a temporary Ed25519 test key could not be generated")
    fields = private_key.with_suffix(".pub").read_text(encoding="utf-8").split()
    public_key = " ".join(fields[:2])
    return private_key, public_key, wp001_attest.ssh_public_key_fingerprint(public_key)


def sign_message(private_key: Path, message: bytes) -> bytes:
    executable = wp001_attest.trusted_ssh_keygen()
    result = subprocess.run(
        [
            str(executable),
            "-Y",
            "sign",
            "-f",
            str(private_key),
            "-n",
            wp001_attest.ATTESTATION_NAMESPACE,
        ],
        input=message,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
        timeout=10,
        shell=False,
    )
    if result.returncode != 0 or not result.stdout:
        raise AssertionError("test attestation could not be signed")
    return wp001_attest.canonical_sshsig(result.stdout.replace(b"\r\n", b"\n"))


class EvidenceFactory:
    def __init__(
        self,
        candidate: dict[str, object],
        candidate_digest: str,
        private_key: Path | None,
    ):
        self.candidate = candidate
        self.candidate_digest = candidate_digest
        self.private_key = private_key

    def _write_receipt(
        self,
        package: Path,
        relative: str,
        receipt: dict[str, object],
    ) -> dict[str, object]:
        path = package / relative
        write_json(path, receipt)
        content = path.read_bytes()
        return {
            "path": relative,
            "size": len(content),
            "digest": wp001.sha256_bytes(content),
            "mediaType": "application/json",
        }

    def _timeline(self) -> dict[str, object]:
        return {
            "startedAt": STARTED_AT,
            "endedAt": COLLECTED_AT,
            "durationMillis": 30 * 60 * 1000,
        }

    def _redaction(self) -> dict[str, object]:
        return {
            "verdict": "passed",
            "scannerVersion": "wp001-test-scanner/2",
            "bytesScanned": 16384,
            "matchCount": 0,
            "rawProtocolPersisted": False,
            "secretValuePersisted": False,
            "userContentPersisted": False,
            "hostPrivatePathPersisted": False,
        }

    def _implementation(
        self, name: str, executable_digest: str, executable_size: int, build_digest: str
    ) -> dict[str, object]:
        return {
            "name": name,
            "version": "0.1.0",
            "processLocation": "trusted-host",
            "executableDigest": executable_digest,
            "executableSize": executable_size,
            "buildDigest": build_digest,
        }

    def _resolved_command(
        self,
        *,
        key: str,
        cell: dict[str, object],
        native_asset: dict[str, object],
        environment_asset: dict[str, object],
        transport_record: dict[str, object],
    ) -> tuple[list[str], dict[str, object]]:
        surface = self.candidate["commandResolution"]["executionSurfaces"][key]  # type: ignore[index]
        if surface == "trusted-host":
            path = (
                r"C:\Program Files\Spacesuit WP001\codex.exe"
                if str(cell["host"]["os"]).startswith("windows")  # type: ignore[index]
                else "/Applications/Spacesuit WP001/codex"
            )
            asset = native_asset
        else:
            path = "/opt/spacesuit/wp001/bin/codex"
            asset = environment_asset
        executable = {
            "path": path,
            "digest": asset["binaryDigest"],
            "size": asset["binarySize"],
            "processLocation": surface,
        }
        resolution = self.candidate["commandResolution"]  # type: ignore[index]
        replacements = {
            "{codex}": path,
            "{environment-app-server-port}": str(
                transport_record["environmentAppServerPort"]
            ),
            "{host-raw-tunnel-port}": str(transport_record["port"]),
            "{absolute-projected-secret-path}": resolution["projectedSecretPath"],
            "{projected-secret-environment-name}": resolution[
                "projectedSecretEnvironmentName"
            ],
            "{prompt}": resolution["promptFixture"],
            "{empty-schema-dir}": resolution["emptySchemaDirectory"],
        }
        resolved = []
        for item in self.candidate["commands"][key]:  # type: ignore[index]
            argument = item
            for placeholder, replacement in replacements.items():
                argument = argument.replace(placeholder, replacement)
            resolved.append(argument)
        return resolved, executable

    def _record_plan(self, scenario_id: str) -> dict[str, object]:
        return next(
            plan
            for plan in self.candidate["corpus"]["recordPlans"]  # type: ignore[index]
            if plan["id"] == scenario_id
        )

    def _probe_payload(
        self,
        *,
        cell_id: str,
        transport: str,
        evidence_kind: str,
        environment_asset: dict[str, object],
        process_location: str,
        session_id: str,
        instance_digest: str,
    ) -> dict[str, object]:
        initialize_response = {
            "codexHome": "/home/spacesuit/.codex",
            "platformFamily": "unix",
            "platformOs": "linux",
            "userAgent": "codex-cli/0.147.0",
        }
        return {
            "schema": wp001.PROBE_SCHEMA,
            "probeId": f"{evidence_kind}-{cell_id.lower()}-{transport}",
            "cellId": cell_id,
            "candidateDigest": self.candidate_digest,
            "collectedAt": COLLECTED_AT,
            "sourceRevision": SOURCE_REVISION,
            "timeline": self._timeline(),
            "status": "passed",
            "transport": transport,
            "commandKey": transport,
            "commandVector": copy.deepcopy(self.candidate["commands"][transport]),  # type: ignore[index]
            "commandDigest": self.candidate["commandDigests"][transport],  # type: ignore[index]
            "processLocation": process_location,
            "collectionSessionId": session_id,
            "appServerInstanceDigest": instance_digest,
            "probeExecutableDigest": PROBE_EXECUTABLE_DIGEST,
            "probeExecutableSize": PROBE_EXECUTABLE_SIZE,
            "probeBuildDigest": PROBE_BUILD_DIGEST,
            "runtimeVersion": "0.147.0",
            "runtimeAssetDigest": environment_asset["digest"],
            "runtimeBinaryDigest": environment_asset["binaryDigest"],
            "runtimeBinarySize": environment_asset["binarySize"],
            "generatedSchemaDigest": self.candidate["generatedSchema"]["digest"],  # type: ignore[index]
            "generatedSchemaFileCount": self.candidate["generatedSchema"]["fileCount"],  # type: ignore[index]
            "generatedSchemaBytes": self.candidate["generatedSchema"]["totalBytes"],  # type: ignore[index]
            "handshake": {
                "outcome": "result",
                "initializeResponse": initialize_response,
                "initializeResponseDigest": wp001.sha256_bytes(
                    wp001.canonical_bytes(initialize_response)
                ),
                "notificationsBeforeInitialize": 0,
                "serverRequestsBeforeInitialize": 0,
                "protocolLinesObserved": 1,
                "elapsedMillis": 12,
            },
            "stderr": {"byteCount": 0, "sha256": digest_text("bounded stderr")},
            "redaction": self._redaction(),
            "rawProtocolPersisted": False,
            "secretValuePersisted": False,
            "failureCode": None,
        }

    def build(
        self,
        root: Path,
        cell_id: str,
        transport: str,
        scenario_ids: list[str],
        *,
        evidence_kind: str,
        sign: bool = True,
        process_location: str | None = None,
        conditioned_exposed: set[tuple[str, str]] | None = None,
    ) -> tuple[Path, dict[str, object], Path, dict[str, object]]:
        cell = cell_by_id(self.candidate, cell_id)
        pair = self.candidate["releasePairs"][cell["pairIndex"]]  # type: ignore[index]
        native_asset = self.candidate["assets"][pair["nativeAsset"]]  # type: ignore[index]
        environment_asset = self.candidate["assets"][pair["environmentAsset"]]  # type: ignore[index]
        package = root / cell_id.lower() / transport
        package.mkdir(parents=True, exist_ok=True)
        probe_id = f"{evidence_kind}-{cell_id.lower()}-{transport}"
        session_id = f"session-{cell_id.lower()}"
        instance_digest = digest_text(f"app-server:{cell_id}")
        thread_digest = digest_text(f"thread:{cell_id}")
        if process_location is None:
            process_location = "trusted-host" if evidence_kind == "real" else "fake-fixture"
        expected_ids = (
            list(STDIO_SCENARIO_IDS) if transport == "stdio" else list(WEBSOCKET_SCENARIO_IDS)
        )
        if scenario_ids != expected_ids:
            raise AssertionError("test fixture must use the frozen owning-transport partition")
        conditioned_exposed = conditioned_exposed or set()
        probe = self._probe_payload(
            cell_id=cell_id,
            transport=transport,
            evidence_kind=evidence_kind,
            environment_asset=environment_asset,
            process_location=process_location,
            session_id=session_id,
            instance_digest=instance_digest,
        )
        probe_path = package / "probe.json"
        write_json(probe_path, probe)
        probe_digest = wp001.sha256_bytes(wp001.canonical_bytes(probe))

        probe_references = [
            {
                "probeId": probe_id,
                "probeDigest": probe_digest,
                "transport": transport,
            }
        ]
        if transport == "websocket":
            stdio_probe = self._probe_payload(
                cell_id=cell_id,
                transport="stdio",
                evidence_kind=evidence_kind,
                environment_asset=environment_asset,
                process_location=process_location,
                session_id=session_id,
                instance_digest=instance_digest,
            )
            probe_references.insert(
                0,
                {
                    "probeId": stdio_probe["probeId"],
                    "probeDigest": wp001.sha256_bytes(wp001.canonical_bytes(stdio_probe)),
                    "transport": "stdio",
                },
            )
        common = {
            "candidateDigest": self.candidate_digest,
            "cellId": cell_id,
            "transport": transport,
            "collectionSessionId": session_id,
            "probeId": probe_id,
            "rawProtocolPersisted": False,
            "secretValuePersisted": False,
        }
        entries: list[dict[str, object]] = []
        asset_paths: dict[str, str] = {}
        for role, name, asset in (
            ("native", "native-asset.json", native_asset),
            ("environment", "environment-asset.json", environment_asset),
        ):
            receipt = {
                "schema": wp001.ASSET_RECEIPT_SCHEMA,
                **common,
                "role": role,
                "assetId": asset["assetId"],
                "archiveDigest": asset["digest"],
                "archiveSize": asset["size"],
                "binaryDigest": asset["binaryDigest"],
                "binarySize": asset["binarySize"],
                "packageManifestDigest": asset["packageManifestDigest"],
                "packageManifestSize": asset["packageManifestSize"],
                "verified": True,
            }
            entries.append(self._write_receipt(package, name, receipt))
            asset_paths[role] = name

        schema_path = "generated-schema.json"
        schema = self.candidate["generatedSchema"]  # type: ignore[index]
        entries.append(
            self._write_receipt(
                package,
                schema_path,
                {
                    "schema": wp001.SCHEMA_RECEIPT_SCHEMA,
                    **common,
                    "appServerInstanceDigest": instance_digest,
                    "digest": schema["digest"],
                    "fileCount": schema["fileCount"],
                    "totalBytes": schema["totalBytes"],
                    "experimental": False,
                },
            )
        )

        if transport == "stdio":
            transport_record = {
                "kind": "stdio",
                "endpoint": None,
                "port": None,
                "environmentAppServerEndpoint": None,
                "environmentAppServerPort": None,
                "portReservation": None,
                "listenerCount": 0,
                "authenticated": False,
                "hostLoopbackIpv4": False,
                "hostLoopbackIpv6": False,
                "wildcardReachable": False,
                "lanReachable": False,
                "rawTunnel": False,
                "remoteTui": False,
                "sameThreadContinuity": True,
                "threadIdentityDigest": thread_digest,
            }
        else:
            transport_record = {
                "kind": "websocket",
                "endpoint": "ws://127.0.0.1:43128",
                "port": 43128,
                "environmentAppServerEndpoint": "ws://127.0.0.1:43127",
                "environmentAppServerPort": 43127,
                "portReservation": "os-reserved",
                "listenerCount": 1,
                "authenticated": True,
                "hostLoopbackIpv4": True,
                "hostLoopbackIpv6": True,
                "wildcardReachable": False,
                "lanReachable": False,
                "rawTunnel": True,
                "remoteTui": True,
                "sameThreadContinuity": True,
                "threadIdentityDigest": thread_digest,
            }

        scenario_results: list[dict[str, object]] = []
        for scenario_id in scenario_ids:
            plan = self._record_plan(scenario_id)
            clauses = []
            for clause in plan["clauses"]:
                clause_key = (scenario_id, clause["id"])
                disposition = (
                    "not-exposed"
                    if clause["conditioned"] and clause_key not in conditioned_exposed
                    else "exercised"
                )
                clauses.append(
                    {
                        "id": clause["id"],
                        "status": "passed",
                        "disposition": disposition,
                        "emulated": False,
                    }
                )
            check_ids = list(
                self.candidate["corpus"]["requiredChecks"][scenario_id]  # type: ignore[index]
            )
            clause_dispositions = {clause["id"]: clause["disposition"] for clause in clauses}
            if scenario_id == "G1-CDX-004":
                check_ids.append(
                    "archive-preserved"
                    if clause_dispositions["archive"] == "exercised"
                    else "archive-not-exposed-no-emulation"
                )
            elif scenario_id == "G1-CDX-018":
                check_ids.append(
                    "audio-input-exercised"
                    if clause_dispositions["local-audio-file-input"] == "exercised"
                    else "audio-not-exposed-no-emulation"
                )
            observations = []
            planned_observations = plan["observations"]
            for observation_index, planned in enumerate(planned_observations):
                reference_transport = planned["transport"]
                if reference_transport in {"host", "headless"}:
                    reference_transport = transport
                reference = next(
                    item
                    for item in probe_references
                    if item["transport"] == reference_transport
                )
                command_key = planned["commandKey"]
                resolved_base, executable = self._resolved_command(
                    key=command_key,
                    cell=cell,
                    native_asset=native_asset,
                    environment_asset=environment_asset,
                    transport_record=transport_record,
                )
                argument_case_ids = copy.deepcopy(planned.get("argumentCaseIds", []))
                if scenario_id == "G1-CDX-025":
                    first_forwarded = next(
                        case
                        for case in self.candidate["corpus"]["compatibleArgumentCases"]  # type: ignore[index]
                        if case["id"] in argument_case_ids
                        and case["disposition"] == "forwarded"
                    )
                    executed = wp001._forwarded_command(
                        resolved_base, command_key, first_forwarded["requestedArgv"]
                    )
                    argument_policy = "compatible-extension"
                else:
                    executed = resolved_base
                    argument_policy = "exact-template"
                checks = [
                    {"id": check_id, "status": "passed", "observed": True}
                    for check_id in (check_ids if observation_index == 0 else ())
                ]
                observations.append(
                    {
                        "id": f"{scenario_id.lower()}-observation-{observation_index + 1}",
                        "kind": planned["kind"],
                        "transport": planned["transport"],
                        "command": {
                            "key": command_key,
                            "templateArgv": copy.deepcopy(
                                self.candidate["commands"][command_key]  # type: ignore[index]
                            ),
                            "templateDigest": self.candidate["commandDigests"][command_key],  # type: ignore[index]
                            "executedArgv": executed,
                            "executedDigest": wp001.sha256_bytes(
                                wp001.canonical_bytes(executed)
                            ),
                            "argumentPolicy": argument_policy,
                            "argumentCaseIds": argument_case_ids,
                            "executable": executable,
                        },
                        "timeline": self._timeline(),
                        "checks": checks,
                        "identities": {
                            "probeId": reference["probeId"],
                            "probeDigest": reference["probeDigest"],
                            "collectionSessionId": session_id,
                            "appServerInstanceDigest": instance_digest,
                            "processGeneration": 1,
                            "threadIdentityDigest": thread_digest,
                            "environmentIdentityDigest": digest_text(
                                f"environment:{cell_id}"
                            ),
                            "collectorExecutableDigest": COLLECTOR_EXECUTABLE_DIGEST,
                        },
                        "metrics": {
                            "eventCount": max(1, len(checks)),
                            "byteCount": 1024 + observation_index,
                            "duplicateCount": 0,
                            "unexpectedErrorCount": 0,
                        },
                        "redaction": self._redaction(),
                    }
                )
            argument_cases = []
            if scenario_id == "G1-CDX-025":
                for planned_case in self.candidate["corpus"]["compatibleArgumentCases"]:  # type: ignore[index]
                    requested = copy.deepcopy(planned_case["requestedArgv"])
                    if planned_case["disposition"] == "forwarded":
                        forwarded = copy.deepcopy(requested)
                        base, _ = self._resolved_command(
                            key=planned_case["commandKey"],
                            cell=cell,
                            native_asset=native_asset,
                            environment_asset=environment_asset,
                            transport_record=transport_record,
                        )
                        case_executed = wp001._forwarded_command(
                            base, planned_case["commandKey"], forwarded
                        )
                        stable_error = None
                        before_execution = False
                        process_spawn_count = 1
                        auth_projection_count = 1
                    else:
                        forwarded = []
                        case_executed = []
                        stable_error = planned_case["stableError"]
                        before_execution = True
                        process_spawn_count = 0
                        auth_projection_count = 0
                    argument_cases.append(
                        {
                            "id": planned_case["id"],
                            "commandKey": planned_case["commandKey"],
                            "disposition": planned_case["disposition"],
                            "decisionLayer": planned_case["decisionLayer"],
                            "conflictClass": planned_case["conflictClass"],
                            "requestedArgv": requested,
                            "requestedDigest": wp001.sha256_bytes(
                                wp001.canonical_bytes(requested)
                            ),
                            "requestedExecutable": copy.deepcopy(
                                planned_case["requestedExecutable"]
                            ),
                            "forwardedArgv": forwarded,
                            "forwardedDigest": wp001.sha256_bytes(
                                wp001.canonical_bytes(forwarded)
                            ),
                            "executedArgv": case_executed,
                            "executedDigest": wp001.sha256_bytes(
                                wp001.canonical_bytes(case_executed)
                            ),
                            "stableError": stable_error,
                            "beforeExecution": before_execution,
                            "processSpawnCount": process_spawn_count,
                            "authProjectionCount": auth_projection_count,
                        }
                    )
            receipt_path = f"scenario-{scenario_id}.json"
            entries.append(
                self._write_receipt(
                    package,
                    receipt_path,
                    {
                        "schema": wp001.SCENARIO_RECEIPT_SCHEMA,
                        **common,
                        "id": scenario_id,
                        "status": "passed",
                        "owningTransport": transport,
                        "clauses": copy.deepcopy(clauses),
                        "trace": {
                            "testcaseIds": copy.deepcopy(self.candidate["tests"]),
                            "requirementIds": copy.deepcopy(self.candidate["requirements"]),
                        },
                        "sourceRevision": SOURCE_REVISION,
                        "matrixFactsDigest": "__MATRIX_FACTS_DIGEST__",
                        "resolvedPlanFingerprint": digest_text("resolved-plan"),
                        "publicContentManifestFingerprint": digest_text("public-content"),
                        "timeline": self._timeline(),
                        "observations": observations,
                        "argumentCases": argument_cases,
                        "redaction": self._redaction(),
                    },
                )
            )
            scenario_results.append(
                {
                    "id": scenario_id,
                    "status": "passed",
                    "owningTransport": transport,
                    "clauses": clauses,
                    "evidence": [receipt_path],
                }
            )

        if transport == "stdio":
            soak = None
        else:
            soak_path = "soak.json"
            soak = {
                "durationSeconds": wp001.MIN_SOAK_SECONDS,
                "outputBytes": wp001.MIN_SOAK_OUTPUT_BYTES,
                "deterministicIndexed": True,
                "ordered": True,
                "duplicateCount": 0,
                "detachReconnect": True,
                "sameThread": True,
                "interruptResponsive": True,
                "terminalRestored": True,
                "controllerPeakBytes": 16 * 1024 * 1024,
                "controllerLimitBytes": 32 * 1024 * 1024,
                "retainedPeakBytes": 32 * 1024 * 1024,
                "retainedLimitBytes": 64 * 1024 * 1024,
                "evidence": [soak_path],
            }
            entries.append(
                self._write_receipt(
                    package,
                    soak_path,
                    {
                        "schema": wp001.SOAK_RECEIPT_SCHEMA,
                        **common,
                        "sourceRevision": SOURCE_REVISION,
                        "matrixFactsDigest": "__MATRIX_FACTS_DIGEST__",
                        "timeline": self._timeline(),
                        "durationSeconds": soak["durationSeconds"],
                        "outputBytes": soak["outputBytes"],
                        "indexedOutputDigest": digest_text(f"soak:{cell_id}"),
                        "indexRecordCount": 1024,
                        "indexChunkBytes": 1024 * 1024,
                        "lastChunkBytes": 1024 * 1024,
                        "firstIndex": 0,
                        "lastIndex": 1023,
                        "ordered": True,
                        "duplicateCount": 0,
                        "detachReconnect": True,
                        "sameThread": True,
                        "interruptResponsive": True,
                        "terminalRestored": True,
                        "controllerPeakBytes": soak["controllerPeakBytes"],
                        "controllerLimitBytes": soak["controllerLimitBytes"],
                        "retainedPeakBytes": soak["retainedPeakBytes"],
                        "retainedLimitBytes": soak["retainedLimitBytes"],
                        "redaction": self._redaction(),
                    },
                )
            )

        probe_implementation = self._implementation(
            "wp001-codex-probe",
            PROBE_EXECUTABLE_DIGEST,
            PROBE_EXECUTABLE_SIZE,
            PROBE_BUILD_DIGEST,
        )
        collector = self._implementation(
            "wp001-cell-collector",
            COLLECTOR_EXECUTABLE_DIGEST,
            COLLECTOR_EXECUTABLE_SIZE,
            COLLECTOR_BUILD_DIGEST,
        )
        matrix_facts = {
            "schema": wp001.MATRIX_FACTS_SCHEMA,
            "sourceRevision": SOURCE_REVISION,
            "trace": {
                "testcaseIds": copy.deepcopy(self.candidate["tests"]),
                "requirementIds": copy.deepcopy(self.candidate["requirements"]),
            },
            "timeline": self._timeline(),
            "host": {
                "os": cell["host"]["os"],
                "osVersion": "14.6.1" if cell["host"]["os"] == "macos" else "10.0.26100",
                "osEdition": "macOS" if cell["host"]["os"] == "macos" else "Windows 11 Pro",
                "osBuild": "23G93" if cell["host"]["os"] == "macos" else "26100",
                "architecture": cell["host"]["architecture"],
                "hardware": f"native-{cell_id.lower()}",
                "invocation": cell["host"]["invocation"],
                "realHardware": evidence_kind == "real",
            },
            "runtime": {
                "provider": cell["runtime"],
                "productVersion": "1.8.2",
                "engineApiVersion": "1.47",
                "context": f"native-{cell['runtime']}",
                "backendConfigurationDigest": digest_text(f"backend:{cell_id}"),
                "environmentOs": cell["environment"]["os"],
                "environmentArchitecture": cell["environment"]["architecture"],
                "emulated": False,
            },
            "environmentImage": {
                "digest": digest_text(f"image:{cell_id}"),
                "configurationDigest": digest_text(f"image-config:{cell_id}"),
                "manifestDigest": digest_text(f"image-manifest:{cell_id}"),
                "os": cell["environment"]["os"],
                "architecture": cell["environment"]["architecture"],
            },
            "api": {
                "appServerVersion": "0.147.0",
                "appServerProtocolVersion": "2.0.0",
                "generatedSchemaDigest": schema["digest"],
                "generatedSchemaFileCount": schema["fileCount"],
                "generatedSchemaBytes": schema["totalBytes"],
                "engineApiVersion": "1.47",
            },
            "tools": [
                {
                    "name": "official-native-codex",
                    "version": "0.147.0",
                    "processLocation": "trusted-host",
                    "executableDigest": native_asset["binaryDigest"],
                    "executableSize": native_asset["binarySize"],
                },
                {
                    "name": "official-environment-codex",
                    "version": "0.147.0",
                    "processLocation": "primary-environment",
                    "executableDigest": environment_asset["binaryDigest"],
                    "executableSize": environment_asset["binarySize"],
                },
                {
                    "name": "wp001-codex-probe",
                    "version": probe_implementation["version"],
                    "processLocation": "trusted-host",
                    "executableDigest": probe_implementation["executableDigest"],
                    "executableSize": probe_implementation["executableSize"],
                },
                {
                    "name": "wp001-cell-collector",
                    "version": collector["version"],
                    "processLocation": "trusted-host",
                    "executableDigest": collector["executableDigest"],
                    "executableSize": collector["executableSize"],
                },
            ],
            "enforcement": {
                "capabilityReportDigest": digest_text(f"capabilities:{cell_id}"),
                "namespaceIdentityDigest": digest_text(f"namespace:{cell_id}"),
                "admissionIdentityDigest": digest_text(f"admission:{cell_id}"),
                "kernelPolicyReceiptDigest": digest_text(f"kernel-policy:{cell_id}"),
                "helperRemoved": True,
                "primaryEnvironmentContainerCount": 1,
                "persistentControlPlaneContainerCount": 0,
            },
            "resolvedPlanFingerprint": digest_text("resolved-plan"),
            "publicContentManifestFingerprint": digest_text("public-content"),
            "redaction": self._redaction(),
        }
        matrix_facts_digest = wp001.sha256_bytes(wp001.canonical_bytes(matrix_facts))
        environment_identity_digest = digest_text(f"environment:{cell_id}")
        placement_path = "runtime-placement.json"
        placement_entry = self._write_receipt(
            package,
            placement_path,
            {
                "schema": wp001.RUNTIME_PLACEMENT_RECEIPT_SCHEMA,
                **common,
                "matrixFactsDigest": matrix_facts_digest,
                "collector": copy.deepcopy(collector),
                "rustClient": {
                    "processLocation": "trusted-host",
                    "executableDigest": PROBE_EXECUTABLE_DIGEST,
                    "executableSize": PROBE_EXECUTABLE_SIZE,
                    "buildDigest": PROBE_BUILD_DIGEST,
                },
                "primaryEnvironment": {
                    "processLocation": "primary-environment",
                    "imageDigest": matrix_facts["environmentImage"]["digest"],
                    "containerIdentityDigest": environment_identity_digest,
                    "namespaceIdentityDigest": digest_text(f"namespace:{cell_id}"),
                    "cgroupIdentityDigest": digest_text(f"cgroup:{cell_id}"),
                    "mountIdentityDigest": digest_text(f"mounts:{cell_id}"),
                },
                "processes": [
                    {
                        "role": "app-server",
                        "processLocation": "primary-environment",
                        "executableDigest": environment_asset["binaryDigest"],
                        "processIdentityDigest": digest_text(f"app-server-process:{cell_id}"),
                        "processGeneration": 1,
                    },
                    {
                        "role": "codex-runtime",
                        "processLocation": "primary-environment",
                        "executableDigest": environment_asset["binaryDigest"],
                        "processIdentityDigest": digest_text(f"codex-runtime-process:{cell_id}"),
                        "processGeneration": 1,
                    },
                    {
                        "role": "model-generated-tool",
                        "processLocation": "primary-environment",
                        "executableDigest": MODEL_TOOL_EXECUTABLE_DIGEST,
                        "processIdentityDigest": digest_text(f"model-tool-process:{cell_id}"),
                        "processGeneration": 1,
                    },
                ],
                "topology": {
                    "primaryEnvironmentContainerCount": 1,
                    "appServerCount": 1,
                    "persistentSidecarCount": 0,
                    "environmentSpacesuitDriverCount": 0,
                    "hostCodexRuntimeCount": 0,
                    "hostAgentToolCount": 0,
                },
                "verified": True,
                "redaction": self._redaction(),
            },
        )
        entries.append(placement_entry)

        # Scenario and soak receipts were emitted before the shared matrix was
        # assembled. Replace the impossible sentinel deterministically, then
        # refresh their signed inventory entries.
        for entry in entries:
            if not str(entry["path"]).startswith("scenario-") and entry["path"] != "soak.json":
                continue
            receipt_path = package / str(entry["path"])
            receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
            receipt["matrixFactsDigest"] = matrix_facts_digest
            write_json(receipt_path, receipt)
            content = receipt_path.read_bytes()
            entry["size"] = len(content)
            entry["digest"] = wp001.sha256_bytes(content)

        evidence: dict[str, object] = {
            "schema": wp001.CELL_EVIDENCE_SCHEMA,
            "evidenceKind": evidence_kind,
            "cellId": cell_id,
            "status": "passed",
            "candidateDigest": self.candidate_digest,
            "collectedAt": COLLECTED_AT,
            "collectionSessionId": session_id,
            "probeReferences": probe_references,
            "probeImplementation": probe_implementation,
            "collector": collector,
            "corpusKey": {
                "id": self.candidate["corpus"]["id"],  # type: ignore[index]
                "version": self.candidate["corpus"]["version"],  # type: ignore[index]
                "digest": self.candidate["corpus"]["digest"],  # type: ignore[index]
            },
            "pair": {
                "key": copy.deepcopy(pair["pairKey"]),
                "nativeAsset": {
                    "assetId": native_asset["assetId"],
                    "digest": native_asset["digest"],
                    "size": native_asset["size"],
                    "binaryDigest": native_asset["binaryDigest"],
                    "binarySize": native_asset["binarySize"],
                    "packageManifestDigest": native_asset["packageManifestDigest"],
                    "packageManifestSize": native_asset["packageManifestSize"],
                    "verified": True,
                    "evidence": [asset_paths["native"]],
                },
                "environmentAsset": {
                    "assetId": environment_asset["assetId"],
                    "digest": environment_asset["digest"],
                    "size": environment_asset["size"],
                    "binaryDigest": environment_asset["binaryDigest"],
                    "binarySize": environment_asset["binarySize"],
                    "packageManifestDigest": environment_asset["packageManifestDigest"],
                    "packageManifestSize": environment_asset["packageManifestSize"],
                    "verified": True,
                    "evidence": [asset_paths["environment"]],
                },
            },
            "matrixFacts": matrix_facts,
            "appServer": {
                "version": "0.147.0",
                "processLocation": "primary-environment",
                "instanceCount": 1,
                "instanceIdentityDigest": instance_digest,
                "processGeneration": 1,
                "executableDigest": environment_asset["binaryDigest"],
                "executableSize": environment_asset["binarySize"],
                "generatedSchemaDigest": schema["digest"],
                "generatedSchemaManifest": schema_path,
                "generatedSchemaFileCount": schema["fileCount"],
                "generatedSchemaBytes": schema["totalBytes"],
                "experimentalSchema": False,
                "maturity": "experimental",
                "websocketSupport": "unsupported-for-production",
            },
            "nativeClient": {
                "version": "0.147.0",
                "implementation": "official-codex-cli",
                "processLocation": "trusted-host",
                "executableDigest": native_asset["binaryDigest"],
                "executableSize": native_asset["binarySize"],
                "commandVector": copy.deepcopy(self.candidate["commands"]["remote"]),  # type: ignore[index]
                "commandDigest": self.candidate["commandDigests"]["remote"],  # type: ignore[index]
                "executed": transport == "websocket",
            },
            "rustClient": {
                "implementation": "native-rust-direct",
                "processLocation": "trusted-host",
                "executableDigest": PROBE_EXECUTABLE_DIGEST,
                "buildDigest": PROBE_BUILD_DIGEST,
                "commandVector": copy.deepcopy(self.candidate["commands"][transport]),  # type: ignore[index]
                "commandDigest": self.candidate["commandDigests"][transport],  # type: ignore[index]
                "generatedTypes": True,
                "pythonSdk": False,
                "typescriptSdk": False,
                "protocolProxy": False,
                "rawFramePersistence": False,
            },
            "transport": transport_record,
            "runtimePlacement": {"evidence": [placement_path]},
            "scenarioResults": scenario_results,
            "soak": soak,
            "evidenceFiles": sorted(entries, key=lambda item: str(item["path"])),
            "findings": [],
            "attestation": (
                {
                    "schema": wp001.ATTESTATION_REFERENCE_SCHEMA,
                    "payload": "attestation.json",
                    "signature": "attestation.sig",
                }
                if evidence_kind == "real" and sign
                else None
            ),
        }
        evidence_path = package / "cell-evidence.json"
        write_json(evidence_path, evidence)

        if evidence_kind == "real" and sign:
            if self.private_key is None:
                raise AssertionError("signed evidence requires a test private key")
            cell_evidence_digest = wp001.sha256_bytes(wp001.canonical_bytes(evidence))
            identities = sorted(
                (
                    str(entry["path"]),
                    str(entry["digest"]),
                    int(entry["size"]),
                )
                for entry in entries
            )
            package_digest = wp001.sha256_bytes(
                wp001.canonical_bytes(
                    {
                        "cellEvidenceDigest": cell_evidence_digest,
                        "files": [
                            {"path": path, "digest": digest, "size": size}
                            for path, digest, size in identities
                        ],
                    }
                )
            )
            attestation = {
                "schema": wp001.ATTESTATION_SCHEMA,
                "signatureNamespace": wp001_attest.ATTESTATION_NAMESPACE,
                "product": self.candidate["product"]["id"],  # type: ignore[index]
                "repository": self.candidate["product"]["repository"],  # type: ignore[index]
                "candidateDigest": self.candidate_digest,
                "cellId": cell_id,
                "transport": transport,
                "cellEvidenceDigest": cell_evidence_digest,
                "evidencePackageDigest": package_digest,
                "fileManifest": sorted(
                    [
                        {
                            "path": entry["path"],
                            "digest": entry["digest"],
                            "size": entry["size"],
                            "mediaType": entry["mediaType"],
                        }
                        for entry in entries
                    ],
                    key=lambda item: str(item["path"]),
                ),
                "probeDigests": sorted(
                    copy.deepcopy(probe_references), key=lambda item: str(item["probeId"])
                ),
                "collector": copy.deepcopy(evidence["collector"]),
                "appServerInstanceDigest": instance_digest,
                "collectionSessionId": session_id,
                "matrixFactsDigest": matrix_facts_digest,
                "runtimePlacementDigest": placement_entry["digest"],
                "signedAt": COLLECTED_AT,
            }
            write_json(package / "attestation.json", attestation)
            (package / "attestation.sig").write_bytes(
                sign_message(self.private_key, wp001.attestation_message(attestation))
            )
        return probe_path, probe, evidence_path, evidence


class VerifierTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        candidate, candidate_digest = wp001._load_candidate(ROOT / "candidate.json")
        cls.frozen_candidate = dict(candidate)
        cls.frozen_candidate_digest = candidate_digest
        cls.candidate = copy.deepcopy(cls.frozen_candidate)
        cls.candidate_digest = cls.frozen_candidate_digest
        cls.factory = EvidenceFactory(cls.candidate, cls.candidate_digest, None)

    def signed_factory(
        self, root: Path
    ) -> tuple[dict[str, object], str, EvidenceFactory]:
        signer_root = root / "signer"
        signer_root.mkdir(parents=True, exist_ok=True)
        private_key, public_key, fingerprint = create_test_signer(signer_root)
        candidate = copy.deepcopy(self.frozen_candidate)
        candidate["attestationTrust"] = {
            "namespace": wp001_attest.ATTESTATION_NAMESPACE,
            "principal": "@test-owner",
            "publicKey": public_key,
            "fingerprint": fingerprint,
        }
        candidate_digest = wp001.sha256_bytes(wp001.canonical_bytes(candidate))
        return (
            candidate,
            candidate_digest,
            EvidenceFactory(candidate, candidate_digest, private_key),
        )

    def assert_validation_code(self, expected: str, callback: object) -> None:
        with self.assertRaises(wp001.ValidationError) as caught:
            callback()  # type: ignore[operator]
        self.assertEqual(caught.exception.code, expected)

    def validate_bundle(
        self, probe_path: Path, evidence_path: Path, production_root: Path
    ) -> tuple[wp001.ValidatedProbe, wp001.ValidatedCellEvidence]:
        probe = wp001.validate_probe(
            probe_path, self.candidate, self.candidate_digest, production_root
        )
        evidence = wp001.validate_cell_evidence(
            evidence_path, self.candidate, self.candidate_digest, production_root
        )
        self.assertEqual(wp001.cross_validate_references([evidence], [probe]), [])
        return probe, evidence

    def refresh_receipt(
        self,
        evidence_path: Path,
        evidence: dict[str, object],
        relative: str,
        receipt: dict[str, object],
    ) -> None:
        receipt_path = evidence_path.parent / relative
        write_json(receipt_path, receipt)
        content = receipt_path.read_bytes()
        entry = next(
            item
            for item in evidence["evidenceFiles"]  # type: ignore[index]
            if item["path"] == relative
        )
        entry["size"] = len(content)
        entry["digest"] = wp001.sha256_bytes(content)
        write_json(evidence_path, evidence)

    def build_fixture(
        self,
        root: Path,
        transport: str = "stdio",
        *,
        conditioned_exposed: set[tuple[str, str]] | None = None,
    ) -> tuple[Path, dict[str, object], Path, dict[str, object]]:
        fixture_root = root / "fixtures"
        fixture_marker(fixture_root)
        ids = (
            list(STDIO_SCENARIO_IDS)
            if transport == "stdio"
            else list(WEBSOCKET_SCENARIO_IDS)
        )
        return self.factory.build(
            fixture_root,
            wp001.REQUIRED_CELL_IDS[0],
            transport,
            ids,
            evidence_kind="fixture",
            conditioned_exposed=conditioned_exposed,
        )

    def aggregate_fixture_records(
        self, root: Path, cell_ids: tuple[str, ...]
    ) -> list[wp001.ValidatedCellEvidence]:
        fixture_root = root / "aggregate-fixtures"
        fixture_marker(fixture_root)
        records: list[wp001.ValidatedCellEvidence] = []
        for cell_id in cell_ids:
            for transport, scenario_ids in (
                ("stdio", list(STDIO_SCENARIO_IDS)),
                ("websocket", list(WEBSOCKET_SCENARIO_IDS)),
            ):
                _, _, evidence_path, _ = self.factory.build(
                    fixture_root,
                    cell_id,
                    transport,
                    scenario_ids,
                    evidence_kind="fixture",
                )
                validated = wp001.validate_cell_evidence(
                    evidence_path,
                    self.candidate,
                    self.candidate_digest,
                    root / "production",
                )
                payload = copy.deepcopy(validated.payload)
                payload["evidenceKind"] = "real"
                records.append(dataclasses.replace(validated, payload=payload))
        return records

    def test_strict_json_and_utf8_canonicalization_fail_closed(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            cases = (
                (b'{"key":1,"key":2}\n', "INVALID_JSON"),
                (b'{"value":NaN}\n', "INVALID_JSON"),
                (b'{"value":Infinity}\n', "INVALID_JSON"),
                (b'{"value":"\\ud800"}\n', "INVALID_CANONICAL_JSON"),
            )
            for index, (content, code) in enumerate(cases):
                with self.subTest(code=code, index=index):
                    path = root / f"case-{index}.json"
                    path.write_bytes(content)
                    self.assert_validation_code(
                        code, lambda path=path: wp001.load_json(path, location="test")
                    )
        self.assertEqual(
            wp001.canonical_bytes({"z": 1, "a": {"y": 2, "b": 3}}),
            b'{"a":{"b":3,"y":2},"z":1}',
        )
        self.assertEqual(
            wp001.canonical_bytes({"a": {"b": 3, "y": 2}, "z": 1}),
            wp001.canonical_bytes({"z": 1, "a": {"y": 2, "b": 3}}),
        )
        self.assert_validation_code(
            "INVALID_CANONICAL_JSON",
            lambda: wp001.canonical_bytes({"value": "\ud800"}),
        )

    def test_timestamps_require_one_canonical_utc_serialization(self) -> None:
        self.assertEqual(
            wp001._require_timestamp(COLLECTED_AT, "test.timestamp"), COLLECTED_AT
        )
        for value in (
            "2026-08-16T12:00:00+00:00",
            "2026-08-16 12:00:00Z",
            "2026-08-16T12:00:00.000Z",
            "2026-8-16T12:00:00Z",
            "2026-02-30T12:00:00Z",
        ):
            with self.subTest(value=value):
                self.assert_validation_code(
                    "INVALID_TIMESTAMP",
                    lambda value=value: wp001._require_timestamp(
                        value, "test.timestamp"
                    ),
                )

    def test_windows_11_requires_a_drive_qualified_native_path(self) -> None:
        native_path = r"C:\Program Files\Spacesuit WP001\codex.exe"
        self.assertEqual(
            wp001._require_native_executable_path(
                native_path, "windows-11", "test.executable"
            ),
            native_path,
        )
        self.assert_validation_code(
            "ABSOLUTE_PATH_REQUIRED",
            lambda: wp001._require_native_executable_path(
                "/Applications/Spacesuit WP001/codex",
                "windows-11",
                "test.executable",
            ),
        )

    def test_sshsig_armor_has_one_canonical_representation(self) -> None:
        def ssh_string(value: bytes) -> bytes:
            return struct.pack(">I", len(value)) + value

        binary = (
            b"SSHSIG"
            + struct.pack(">I", 1)
            + ssh_string(b"public-key")
            + ssh_string(wp001_attest.ATTESTATION_NAMESPACE.encode("ascii"))
            + ssh_string(b"")
            + ssh_string(b"sha512")
            + ssh_string(b"signature")
        )
        encoded = base64.b64encode(binary)
        body = [
            encoded[index : index + wp001_attest.SSHSIG_LINE_WIDTH]
            for index in range(0, len(encoded), wp001_attest.SSHSIG_LINE_WIDTH)
        ]
        canonical = b"\n".join(
            [wp001_attest.SSHSIG_HEADER, *body, wp001_attest.SSHSIG_FOOTER, b""]
        )
        self.assertEqual(wp001_attest.canonical_sshsig(canonical), canonical)
        malformed = (
            canonical.replace(b"\n", b"\r\n"),
            b" " + canonical,
            canonical + b"\n",
            canonical + canonical,
            canonical.removesuffix(b"\n"),
            canonical.replace(body[0], body[0][:20] + b"\n" + body[0][20:], 1),
        )
        for value in malformed:
            with self.subTest(value=value[:40]):
                with self.assertRaises(wp001_attest.AttestationError):
                    wp001_attest.canonical_sshsig(value)
        concatenated_binary = binary + binary
        concatenated_body = base64.b64encode(concatenated_binary)
        concatenated_lines = [
            concatenated_body[index : index + wp001_attest.SSHSIG_LINE_WIDTH]
            for index in range(
                0, len(concatenated_body), wp001_attest.SSHSIG_LINE_WIDTH
            )
        ]
        concatenated = b"\n".join(
            [
                wp001_attest.SSHSIG_HEADER,
                *concatenated_lines,
                wp001_attest.SSHSIG_FOOTER,
                b"",
            ]
        )
        with self.assertRaises(wp001_attest.AttestationError):
            wp001_attest.canonical_sshsig(concatenated)

    def test_windows_ssh_keygen_candidates_follow_supplied_system_root(self) -> None:
        candidates = wp001_attest.windows_ssh_keygen_candidates(
            r"R:\Windows\System32", r"R:\Windows"
        )
        self.assertTrue(candidates)
        self.assertTrue(all(str(path).startswith("R:\\Windows\\") for path in candidates))
        self.assertTrue(all(not str(path).startswith("C:\\") for path in candidates))

    def test_frozen_candidate_identities_and_owner_key(self) -> None:
        self.assertEqual(
            self.frozen_candidate_digest, wp001.EXPECTED_CANDIDATE_DIGEST
        )
        self.assertEqual(
            self.frozen_candidate["generatedSchema"],
            {
                "digest": "sha256:2f93b991a488a6fd240d6543e51ffb88b80ebb64b751d2e3c5bf1520167e8e7d",
                "fileCount": 285,
                "totalBytes": 2925973,
                "experimental": False,
            },
        )
        self.assertEqual(self.frozen_candidate["schema"], wp001.CANDIDATE_SCHEMA)
        plans = self.frozen_candidate["corpus"]["recordPlans"]
        self.assertEqual([plan["id"] for plan in plans], list(ALL_SCENARIO_IDS))
        self.assertEqual(
            {plan["id"] for plan in plans if plan["owningTransport"] == "stdio"},
            set(STDIO_SCENARIO_IDS),
        )
        self.assertEqual(
            {
                plan["id"]
                for plan in plans
                if {item["transport"] for item in plan["observations"]}
                >= {"stdio", "websocket"}
            },
            set(wp001.HYBRID_SCENARIOS),
        )
        self.assertEqual(
            set(self.frozen_candidate["commands"]),
            {
                "version",
                "appServerHelp",
                "schema",
                "stdio",
                "websocket",
                "remote",
                "headlessArgument",
                "headlessPromptFile",
                "headlessStdin",
            },
        )
        self.assertEqual(
            self.frozen_candidate["corpus"]["requiredChecks"],
            {
                scenario_id: list(wp001.SCENARIO_REQUIRED_CHECKS[scenario_id])
                for scenario_id in ALL_SCENARIO_IDS
            },
        )
        self.assertIn(
            "no-fabricated-approval-semantics",
            self.frozen_candidate["corpus"]["requiredChecks"]["G1-CDX-007"],
        )
        argument_cases = self.frozen_candidate["corpus"]["compatibleArgumentCases"]
        self.assertEqual(
            [case["id"] for case in argument_cases],
            [
                "spaces",
                "empty-values",
                "repeats",
                "leading-dashes",
                "remote-baseline",
                "reject-endpoint-conflict",
                "reject-release-binary-conflict",
                "reject-working-directory-conflict",
            ],
        )
        self.assertEqual({case["commandKey"] for case in argument_cases}, {"remote"})
        self.assertTrue(
            all(
                not any(str(argument).startswith("--fixture-") for argument in case["requestedArgv"])
                for case in argument_cases
            )
        )
        endpoints = self.frozen_candidate["commandResolution"]["endpoints"]
        self.assertEqual(set(endpoints), {"environmentAppServer", "hostRawTunnel"})
        self.assertTrue(all(endpoint["reservation"] == "os-reserved" for endpoint in endpoints.values()))
        for command_key, command in self.frozen_candidate["commands"].items():
            self.assertEqual(
                self.frozen_candidate["commandDigests"][command_key],
                wp001.sha256_bytes(wp001.canonical_bytes(command)),
            )

    def test_every_legacy_real_v1_schema_is_rejected_by_discovery(self) -> None:
        for schema in sorted(wp001.LEGACY_REAL_EVIDENCE_SCHEMAS):
            with self.subTest(schema=schema), tempfile.TemporaryDirectory() as temporary:
                production = Path(temporary) / "production"
                write_json(production / "legacy.json", {"schema": schema})
                probes, evidence, errors = wp001.discover_evidence_paths(
                    production, (), (), ()
                )
                self.assertEqual((probes, evidence), ([], []))
                self.assertEqual([error.code for error in errors], ["LEGACY_EVIDENCE_SCHEMA"])

    def test_v1_candidate_probe_cell_and_nested_receipts_are_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            candidate = copy.deepcopy(self.candidate)
            candidate["schema"] = "spacesuit.wp001.candidate/v1"
            candidate_path = root / "candidate.json"
            write_json(candidate_path, candidate)
            mutated_digest = wp001.sha256_bytes(wp001.canonical_bytes(candidate))
            with mock.patch.object(wp001, "EXPECTED_CANDIDATE_DIGEST", mutated_digest):
                self.assert_validation_code(
                    "VALUE_MISMATCH", lambda: wp001._load_candidate(candidate_path)
                )

            probe_path, probe, evidence_path, evidence = self.build_fixture(root)
            probe["schema"] = "spacesuit.wp001.probe/v1"
            write_json(probe_path, probe)
            self.assert_validation_code(
                "VALUE_MISMATCH",
                lambda: wp001.validate_probe(
                    probe_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )
            evidence["schema"] = "spacesuit.wp001.cell-evidence/v1"
            write_json(evidence_path, evidence)
            self.assert_validation_code(
                "VALUE_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )

        for relative, legacy in (
            ("scenario-G1-CDX-001.json", "spacesuit.wp001.scenario-receipt/v1"),
            ("runtime-placement.json", "spacesuit.wp001.runtime-placement-receipt/v1"),
        ):
            with self.subTest(relative=relative), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _, _, evidence_path, evidence = self.build_fixture(root)
                receipt_path = evidence_path.parent / relative
                receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
                receipt["schema"] = legacy
                self.refresh_receipt(evidence_path, evidence, relative, receipt)
                self.assert_validation_code(
                    "VALUE_MISMATCH",
                    lambda: wp001.validate_cell_evidence(
                        evidence_path,
                        self.candidate,
                        self.candidate_digest,
                        root / "production",
                    ),
                )

    def test_observation_receipts_are_closed_listed_and_byte_bound(self) -> None:
        relative = "scenario-G1-CDX-001.json"
        for mutation, expected in (
            ("random-digest", "UNKNOWN_FIELD"),
            ("missing-observations", "MISSING_FIELD"),
            ("unknown-check", "SEMANTIC_CHECK_SET_MISMATCH"),
            ("reordered-checks", "SEMANTIC_CHECK_SET_MISMATCH"),
            ("unlisted", "EVIDENCE_INVENTORY_MISMATCH"),
            ("missing-file", "FILE_UNAVAILABLE"),
        ):
            with self.subTest(mutation=mutation), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _, _, evidence_path, evidence = self.build_fixture(root)
                receipt_path = evidence_path.parent / relative
                receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
                if mutation == "random-digest":
                    receipt["observationDigest"] = "sha256:" + "f" * 64
                    self.refresh_receipt(evidence_path, evidence, relative, receipt)
                elif mutation == "missing-observations":
                    del receipt["observations"]
                    self.refresh_receipt(evidence_path, evidence, relative, receipt)
                elif mutation == "unknown-check":
                    receipt["observations"][0]["checks"][0]["id"] = "invented-check"
                    self.refresh_receipt(evidence_path, evidence, relative, receipt)
                elif mutation == "reordered-checks":
                    receipt["observations"][0]["checks"].reverse()
                    self.refresh_receipt(evidence_path, evidence, relative, receipt)
                elif mutation == "unlisted":
                    evidence["evidenceFiles"] = [
                        entry
                        for entry in evidence["evidenceFiles"]
                        if entry["path"] != relative
                    ]
                    write_json(evidence_path, evidence)
                else:
                    receipt_path.unlink()
                self.assert_validation_code(
                    expected,
                    lambda: wp001.validate_cell_evidence(
                        evidence_path,
                        self.candidate,
                        self.candidate_digest,
                        root / "production",
                    ),
                )

    def test_signed_receipt_byte_mutation_is_rejected_before_attestation(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            candidate, candidate_digest, factory = self.signed_factory(base)
            production = base / "tests" / "evidence" / "remote"
            _, _, evidence_path, _ = factory.build(
                production,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                list(STDIO_SCENARIO_IDS),
                evidence_kind="real",
            )
            receipt_path = evidence_path.parent / "scenario-G1-CDX-001.json"
            receipt_path.write_bytes(receipt_path.read_bytes() + b" ")
            self.assert_validation_code(
                "EVIDENCE_DIGEST_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, candidate, candidate_digest, production
                ),
            )

    def test_record_owner_and_hybrid_support_bindings_are_exact(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root)
            evidence["scenarioResults"][0]["owningTransport"] = "websocket"
            write_json(evidence_path, evidence)
            self.assert_validation_code(
                "SCENARIO_OWNER_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root, "websocket")
            self.assertEqual(
                {item["transport"] for item in evidence["probeReferences"]},
                {"stdio", "websocket"},
            )
            relative = "scenario-G1-CDX-005.json"
            receipt_path = evidence_path.parent / relative
            receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
            self.assertEqual(
                {item["transport"] for item in receipt["observations"]},
                {"stdio", "websocket", "host"},
            )
            receipt["observations"] = receipt["observations"][1:]
            self.refresh_receipt(evidence_path, evidence, relative, receipt)
            self.assert_validation_code(
                "OBSERVATION_PLAN_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root, "websocket")
            evidence["probeReferences"] = [
                item for item in evidence["probeReferences"] if item["transport"] == "websocket"
            ]
            write_json(evidence_path, evidence)
            self.assert_validation_code(
                "PROBE_TRANSPORT_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )

    def test_clause_dispositions_preserve_mandatory_work(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, stdio_path, stdio = self.build_fixture(root)
            archive = next(
                item for item in stdio["scenarioResults"] if item["id"] == "G1-CDX-004"
            )
            self.assertEqual(
                [(item["id"], item["disposition"]) for item in archive["clauses"]],
                [("resume", "exercised"), ("fork", "exercised"), ("archive", "not-exposed")],
            )
            wp001.validate_cell_evidence(
                stdio_path, self.candidate, self.candidate_digest, root / "production"
            )
            _, _, websocket_path, websocket = self.build_fixture(root, "websocket")
            audio = next(
                item for item in websocket["scenarioResults"] if item["id"] == "G1-CDX-018"
            )
            self.assertEqual(audio["clauses"][0]["disposition"], "not-exposed")
            wp001.validate_cell_evidence(
                websocket_path, self.candidate, self.candidate_digest, root / "production"
            )

        for scenario_id, clause_index in (("G1-CDX-004", 0), ("G1-CDX-001", 0)):
            with self.subTest(scenario=scenario_id), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _, _, evidence_path, evidence = self.build_fixture(root)
                scenario = next(
                    item for item in evidence["scenarioResults"] if item["id"] == scenario_id
                )
                scenario["clauses"][clause_index]["disposition"] = "not-exposed"
                write_json(evidence_path, evidence)
                self.assert_validation_code(
                    "INVALID_NOT_EXPOSED",
                    lambda: wp001.validate_cell_evidence(
                        evidence_path,
                        self.candidate,
                        self.candidate_digest,
                        root / "production",
                    ),
                )

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root)
            scenario = next(
                item for item in evidence["scenarioResults"] if item["id"] == "G1-CDX-004"
            )
            scenario["clauses"] = scenario["clauses"][2:]
            write_json(evidence_path, evidence)
            self.assert_validation_code(
                "CLAUSE_SET_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )

        for transport, exposed in (
            ("stdio", {("G1-CDX-004", "archive")}),
            ("websocket", {("G1-CDX-018", "local-audio-file-input")}),
        ):
            with self.subTest(exposed=transport), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _, _, evidence_path, _ = self.build_fixture(
                    root, transport, conditioned_exposed=exposed
                )
                wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                )

    def test_headless_command_substitution_is_rejected_even_when_redigested(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root)
            relative = "scenario-G1-CDX-022.json"
            receipt_path = evidence_path.parent / relative
            receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
            command = receipt["observations"][0]["command"]
            command["executedArgv"] = ["substituted", "--json"]
            command["executedDigest"] = wp001.sha256_bytes(
                wp001.canonical_bytes(command["executedArgv"])
            )
            self.refresh_receipt(evidence_path, evidence, relative, receipt)
            self.assert_validation_code(
                "COMMAND_VECTOR",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )

    def test_typed_command_resolution_rejects_unresolved_and_ambiguous_values(self) -> None:
        command_keys = set(self.candidate["commands"])
        for field, invalid, expected in (
            ("projectedSecretPath", "relative/token", "ABSOLUTE_PATH_REQUIRED"),
            ("projectedSecretEnvironmentName", "lowercase_name", "INVALID_ENVIRONMENT_NAME"),
            ("promptFixture", "reply to {unresolved}", "UNRESOLVED_PLACEHOLDER"),
            ("emptySchemaDirectory", "relative/schema", "ABSOLUTE_PATH_REQUIRED"),
        ):
            with self.subTest(candidate_field=field):
                resolution = copy.deepcopy(self.candidate["commandResolution"])
                resolution[field] = invalid
                self.assert_validation_code(
                    expected,
                    lambda resolution=resolution: wp001._validate_candidate_command_resolution(
                        resolution, command_keys
                    ),
                )

        for mutation, expected in (
            ("userinfo", "INVALID_LOOPBACK_ENDPOINT"),
            ("path", "INVALID_LOOPBACK_ENDPOINT"),
            ("query", "INVALID_LOOPBACK_ENDPOINT"),
            ("fragment", "INVALID_LOOPBACK_ENDPOINT"),
            ("boolean-port", "TYPE_INTEGER_REQUIRED"),
            ("zero-port", "VALUE_TOO_SMALL"),
            ("same-reserved-port", "TRANSPORT_ENDPOINT"),
        ):
            with self.subTest(endpoint=mutation), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _, _, evidence_path, evidence = self.build_fixture(root, "websocket")
                if mutation == "userinfo":
                    evidence["transport"]["endpoint"] = "ws://user@127.0.0.1:43128"
                elif mutation == "path":
                    evidence["transport"]["endpoint"] = "ws://127.0.0.1:43128/path"
                elif mutation == "query":
                    evidence["transport"]["endpoint"] = "ws://127.0.0.1:43128?mode=other"
                elif mutation == "fragment":
                    evidence["transport"]["endpoint"] = "ws://127.0.0.1:43128#other"
                elif mutation == "boolean-port":
                    evidence["transport"]["port"] = True
                elif mutation == "zero-port":
                    evidence["transport"]["port"] = 0
                    evidence["transport"]["endpoint"] = "ws://127.0.0.1:0"
                else:
                    evidence["transport"]["environmentAppServerPort"] = 43128
                    evidence["transport"]["environmentAppServerEndpoint"] = (
                        "ws://127.0.0.1:43128"
                    )
                write_json(evidence_path, evidence)
                self.assert_validation_code(
                    expected,
                    lambda: wp001.validate_cell_evidence(
                        evidence_path,
                        self.candidate,
                        self.candidate_digest,
                        root / "production",
                    ),
                )

        for mutation, expected in (
            ("unresolved", "UNRESOLVED_PLACEHOLDER"),
            ("relative-executable", "ABSOLUTE_PATH_REQUIRED"),
            ("wrong-asset", "DIGEST_MISMATCH"),
            ("wrong-surface", "VALUE_MISMATCH"),
        ):
            with self.subTest(command=mutation), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _, _, evidence_path, evidence = self.build_fixture(root, "websocket")
                relative = "scenario-G1-CDX-005.json"
                receipt_path = evidence_path.parent / relative
                receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
                command = receipt["observations"][1]["command"]
                if mutation == "unresolved":
                    command["executedArgv"][0] = "{codex}"
                    command["executedDigest"] = wp001.sha256_bytes(
                        wp001.canonical_bytes(command["executedArgv"])
                    )
                elif mutation == "relative-executable":
                    command["executable"]["path"] = "codex"
                elif mutation == "wrong-asset":
                    command["executable"]["digest"] = "sha256:" + "f" * 64
                else:
                    command["executable"]["processLocation"] = "primary-environment"
                self.refresh_receipt(evidence_path, evidence, relative, receipt)
                self.assert_validation_code(
                    expected,
                    lambda: wp001.validate_cell_evidence(
                        evidence_path,
                        self.candidate,
                        self.candidate_digest,
                        root / "production",
                    ),
                )

    def test_remote_argument_matrix_binds_forwarding_and_pre_execution_rejection(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root, "websocket")
            relative = "scenario-G1-CDX-025.json"
            receipt_path = evidence_path.parent / relative
            original = json.loads(receipt_path.read_text(encoding="utf-8"))
            expected_ids = [
                case["id"]
                for case in self.candidate["corpus"]["compatibleArgumentCases"]
            ]
            self.assertEqual(
                [case["id"] for case in original["argumentCases"]], expected_ids
            )
            self.assertTrue(
                all(
                    observation["command"]["argumentPolicy"] == "compatible-extension"
                    for observation in original["observations"]
                )
            )
            self.assertEqual(
                {observation["command"]["key"] for observation in original["observations"]},
                {"remote"},
            )
            wp001.validate_cell_evidence(
                evidence_path, self.candidate, self.candidate_digest, root / "production"
            )

            for mutation, expected in (
                ("exact-template", "COMMAND_POLICY"),
                ("missing-planned-case", "COMMAND_POLICY"),
                ("missing-result", "ARGUMENT_CASE_MISMATCH"),
                ("changed-request", "ARGUMENT_CASE_MISMATCH"),
                ("changed-forwarded", "ARGUMENT_FORWARDING_MISMATCH"),
                ("changed-executed", "ARGUMENT_FORWARDING_MISMATCH"),
                ("rejected-executed", "ARGUMENT_REJECTION_MISMATCH"),
                ("rejected-after-execution", "VALUE_MISMATCH"),
                ("rejected-spawned", "VALUE_MISMATCH"),
                ("changed-stable-error", "VALUE_MISMATCH"),
                ("release-size-float", "TYPE_INTEGER_REQUIRED"),
                ("release-size-bool", "TYPE_INTEGER_REQUIRED"),
                ("changed-release-identity", "ARGUMENT_CASE_MISMATCH"),
            ):
                with self.subTest(mutation=mutation):
                    receipt = copy.deepcopy(original)
                    if mutation == "exact-template":
                        receipt["observations"][0]["command"]["argumentPolicy"] = (
                            "exact-template"
                        )
                    elif mutation == "missing-planned-case":
                        receipt["observations"][0]["command"]["argumentCaseIds"].pop()
                    elif mutation == "missing-result":
                        receipt["argumentCases"].pop()
                    elif mutation == "changed-request":
                        case = receipt["argumentCases"][0]
                        case["requestedArgv"].append("changed")
                        case["requestedDigest"] = wp001.sha256_bytes(
                            wp001.canonical_bytes(case["requestedArgv"])
                        )
                    elif mutation == "changed-forwarded":
                        case = receipt["argumentCases"][0]
                        case["forwardedArgv"].append("changed")
                        case["forwardedDigest"] = wp001.sha256_bytes(
                            wp001.canonical_bytes(case["forwardedArgv"])
                        )
                    elif mutation == "changed-executed":
                        case = receipt["argumentCases"][0]
                        case["executedArgv"].append("changed")
                        case["executedDigest"] = wp001.sha256_bytes(
                            wp001.canonical_bytes(case["executedArgv"])
                        )
                    elif mutation == "rejected-executed":
                        case = next(
                            item
                            for item in receipt["argumentCases"]
                            if item["id"] == "reject-endpoint-conflict"
                        )
                        case["executedArgv"] = ["codex"]
                        case["executedDigest"] = wp001.sha256_bytes(
                            wp001.canonical_bytes(case["executedArgv"])
                        )
                    elif mutation == "rejected-after-execution":
                        case = next(
                            item
                            for item in receipt["argumentCases"]
                            if item["id"] == "reject-endpoint-conflict"
                        )
                        case["beforeExecution"] = False
                    elif mutation == "rejected-spawned":
                        case = next(
                            item
                            for item in receipt["argumentCases"]
                            if item["id"] == "reject-release-binary-conflict"
                        )
                        case["processSpawnCount"] = 1
                    elif mutation == "changed-stable-error":
                        case = next(
                            item
                            for item in receipt["argumentCases"]
                            if item["id"] == "reject-working-directory-conflict"
                        )
                        case["stableError"] = "other-stable-error"
                    elif mutation in {"release-size-float", "release-size-bool"}:
                        case = next(
                            item
                            for item in receipt["argumentCases"]
                            if item["id"] == "reject-release-binary-conflict"
                        )
                        case["requestedExecutable"]["binarySize"] = (
                            4096.0 if mutation == "release-size-float" else True
                        )
                    else:
                        case = next(
                            item
                            for item in receipt["argumentCases"]
                            if item["id"] == "reject-release-binary-conflict"
                        )
                        case["requestedExecutable"]["binaryDigest"] = (
                            "sha256:" + "0" * 64
                        )
                    self.refresh_receipt(evidence_path, evidence, relative, receipt)
                    self.assert_validation_code(
                        expected,
                        lambda: wp001.validate_cell_evidence(
                            evidence_path,
                            self.candidate,
                            self.candidate_digest,
                            root / "production",
                        ),
                    )

    def test_app_server_and_namespace_are_bound_to_the_selected_cell(self) -> None:
        cell = cell_by_id(self.candidate, wp001.REQUIRED_CELL_IDS[0])
        selected_pair = self.candidate["releasePairs"][cell["pairIndex"]]
        alternate_pair = next(
            pair
            for pair in self.candidate["releasePairs"]
            if pair["environmentAsset"] != selected_pair["environmentAsset"]
        )
        alternate_asset = self.candidate["assets"][alternate_pair["environmentAsset"]]
        for mutation, expected in (
            ("other-cell-digest", "DIGEST_MISMATCH"),
            ("wrong-positive-size", "VALUE_MISMATCH"),
        ):
            with self.subTest(app_server=mutation), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _, _, evidence_path, evidence = self.build_fixture(root)
                if mutation == "other-cell-digest":
                    evidence["appServer"]["executableDigest"] = alternate_asset[
                        "binaryDigest"
                    ]
                else:
                    evidence["appServer"]["executableSize"] += 1
                write_json(evidence_path, evidence)
                self.assert_validation_code(
                    expected,
                    lambda: wp001.validate_cell_evidence(
                        evidence_path,
                        self.candidate,
                        self.candidate_digest,
                        root / "production",
                    ),
                )

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root)
            relative = "runtime-placement.json"
            receipt_path = evidence_path.parent / relative
            receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
            receipt["primaryEnvironment"]["namespaceIdentityDigest"] = digest_text(
                "other-signed-namespace"
            )
            self.refresh_receipt(evidence_path, evidence, relative, receipt)
            self.assert_validation_code(
                "DIGEST_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path,
                    self.candidate,
                    self.candidate_digest,
                    root / "production",
                ),
            )

    def test_transport_aggregation_binds_plan_runtime_placement_and_build_identity(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            cell_id = wp001.REQUIRED_CELL_IDS[0]
            baseline = self.aggregate_fixture_records(root, (cell_id,))
            discovery = wp001.Discovery(host={}, runtimes={})
            for mutation in (
                "source",
                "plan",
                "public-content",
                "environment-image",
                "runtime-backend",
                "enforcement",
                "container",
                "namespace",
                "probe-build",
                "collector-build",
            ):
                with self.subTest(mutation=mutation):
                    records = copy.deepcopy(baseline)
                    websocket = next(record for record in records if record.transport == "websocket")
                    if mutation == "source":
                        websocket.payload["matrixFacts"]["sourceRevision"] = "d" * 40
                    elif mutation == "plan":
                        websocket.payload["matrixFacts"]["resolvedPlanFingerprint"] = digest_text(
                            "other-plan"
                        )
                    elif mutation == "public-content":
                        websocket.payload["matrixFacts"][
                            "publicContentManifestFingerprint"
                        ] = digest_text("other-public-content")
                    elif mutation == "environment-image":
                        websocket.payload["matrixFacts"]["environmentImage"]["digest"] = (
                            digest_text("other-image")
                        )
                    elif mutation == "runtime-backend":
                        websocket.payload["matrixFacts"]["runtime"][
                            "backendConfigurationDigest"
                        ] = digest_text("other-backend")
                    elif mutation == "enforcement":
                        websocket.payload["matrixFacts"]["enforcement"][
                            "kernelPolicyReceiptDigest"
                        ] = digest_text("other-enforcement")
                    elif mutation in {"container", "namespace"}:
                        placement = next(
                            artifact
                            for artifact in websocket.evidence_artifacts
                            if artifact.relative_path == "runtime-placement.json"
                        )
                        field = (
                            "containerIdentityDigest"
                            if mutation == "container"
                            else "namespaceIdentityDigest"
                        )
                        placement.parsed_json["primaryEnvironment"][field] = digest_text(
                            f"other-{mutation}"
                        )
                    elif mutation == "probe-build":
                        websocket.payload["probeImplementation"]["buildDigest"] = digest_text(
                            "other-probe-build"
                        )
                    else:
                        websocket.payload["collector"]["buildDigest"] = digest_text(
                            "other-collector-build"
                        )
                    cells = wp001.aggregate_cells(
                        self.candidate, records, [], discovery
                    )
                    result = next(cell for cell in cells if cell["cellId"] == cell_id)
                    self.assertEqual(result["status"], "failed")
                    self.assertIn(
                        "CONTINUITY_MISMATCH",
                        {finding["code"] for finding in result["findings"]},
                    )

    def test_gate_aggregation_requires_one_source_and_expected_build_identities(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            baseline = self.aggregate_fixture_records(root, wp001.REQUIRED_CELL_IDS)
            discovery = wp001.Discovery(host={}, runtimes={})
            for mutation in ("source", "probe-build", "collector-build"):
                with self.subTest(mutation=mutation):
                    records = copy.deepcopy(baseline)
                    target = wp001.REQUIRED_CELL_IDS[-1]
                    for record in records:
                        if record.cell_id != target:
                            continue
                        if mutation == "source":
                            record.payload["matrixFacts"]["sourceRevision"] = "d" * 40
                        elif mutation == "probe-build":
                            record.payload["probeImplementation"]["buildDigest"] = digest_text(
                                "other-gate-probe-build"
                            )
                        else:
                            record.payload["collector"]["buildDigest"] = digest_text(
                                "other-gate-collector-build"
                            )
                    cells = wp001.aggregate_cells(
                        self.candidate, records, [], discovery
                    )
                    for cell in cells:
                        codes = {finding["code"] for finding in cell["findings"]}
                        self.assertEqual(cell["status"], "failed")
                        self.assertIn("GATE_IMPLEMENTATION_IDENTITY_MISMATCH", codes)
                        self.assertNotIn("CONTINUITY_MISMATCH", codes)

    def test_collector_and_primary_environment_placements_cannot_be_swapped(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root)
            evidence["collector"] = copy.deepcopy(evidence["probeImplementation"])
            write_json(evidence_path, evidence)
            self.assert_validation_code(
                "VALUE_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root)
            relative = "runtime-placement.json"
            receipt_path = evidence_path.parent / relative
            receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
            receipt["primaryEnvironment"]["processLocation"] = "trusted-host"
            self.refresh_receipt(evidence_path, evidence, relative, receipt)
            self.assert_validation_code(
                "VALUE_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )

    def test_trace_source_timeline_redaction_and_matrix_facts_are_bound(self) -> None:
        for mutation, expected in (
            ("trace", "TRACE_MISMATCH"),
            ("source", "SOURCE_REVISION_MISMATCH"),
            ("timeline", "INTERVAL_MISMATCH"),
            ("redaction", "VALUE_MISMATCH"),
        ):
            with self.subTest(mutation=mutation), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                _, _, evidence_path, evidence = self.build_fixture(root)
                relative = "scenario-G1-CDX-001.json"
                receipt_path = evidence_path.parent / relative
                receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
                if mutation == "trace":
                    receipt["trace"]["testcaseIds"] = list(
                        reversed(receipt["trace"]["testcaseIds"])
                    )
                elif mutation == "source":
                    receipt["sourceRevision"] = "d" * 40
                elif mutation == "timeline":
                    receipt["timeline"]["durationMillis"] -= 1
                else:
                    receipt["redaction"]["matchCount"] = 1
                self.refresh_receipt(evidence_path, evidence, relative, receipt)
                self.assert_validation_code(
                    expected,
                    lambda: wp001.validate_cell_evidence(
                        evidence_path,
                        self.candidate,
                        self.candidate_digest,
                        root / "production",
                    ),
                )

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, _, evidence_path, evidence = self.build_fixture(root)
            del evidence["matrixFacts"]["environmentImage"]
            write_json(evidence_path, evidence)
            self.assert_validation_code(
                "MISSING_FIELD",
                lambda: wp001.validate_cell_evidence(
                    evidence_path, self.candidate, self.candidate_digest, root / "production"
                ),
            )
        trust = self.frozen_candidate["attestationTrust"]
        self.assertEqual(trust["principal"], "@emyhrer")
        self.assertEqual(
            wp001_attest.ssh_public_key_fingerprint(trust["publicKey"]),
            trust["fingerprint"],
        )
        self.assertEqual(
            {
                name: (asset["binaryDigest"], asset["binarySize"])
                for name, asset in self.frozen_candidate["assets"].items()
            },
            {
                "macos-arm64": (
                    "sha256:19c4f144c5226a9f17c58e6f0fa854843b0f77a6eb420f40e2745a12f10f5d37",
                    219997536,
                ),
                "macos-amd64": (
                    "sha256:8080a42da4cef9c4216dace512f29acfe2e526aeeec2a0ce450e5a2b18b84d8a",
                    238056656,
                ),
                "windows11-amd64": (
                    "sha256:935a1911ed2556e4ffcec995f4886ac2ac425863ba26fed264df62e30272ad9d",
                    298668336,
                ),
                "linux-arm64": (
                    "sha256:e23d0be344d2496986c985cd3db61e6f649b1ddd900e6afc1b5aaabbffcbb4e2",
                    222231296,
                ),
                "linux-amd64": (
                    "sha256:cb0a15567e9a60a5820d54b0f6ae86d504dc3805c1eab21a47f70e3eb7b73a40",
                    258278208,
                ),
            },
        )

    def test_fixture_evidence_validates_but_never_satisfies_real_cell(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            fixture_root = Path(temporary) / "fixtures"
            fixture_marker(fixture_root)
            production_root = Path(temporary) / "production"
            ids = list(STDIO_SCENARIO_IDS)
            probe_path, _, evidence_path, _ = self.factory.build(
                fixture_root,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                ids,
                evidence_kind="fixture",
            )
            probe, evidence = self.validate_bundle(
                probe_path, evidence_path, production_root
            )
            report, gate = wp001.build_reports(
                self.candidate,
                self.candidate_digest,
                [evidence],
                [probe],
                wp001.discover_local_capabilities(),
                [],
            )
            self.assertEqual(report["status"], "blocked")
            self.assertFalse(gate["eligibleForOwnerReview"])

    def test_unsigned_real_evidence_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            production_root = Path(temporary) / "tests" / "evidence" / "remote"
            ids = list(STDIO_SCENARIO_IDS)
            _, _, evidence_path, _ = self.factory.build(
                production_root,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                ids,
                evidence_kind="real",
                sign=False,
            )
            self.assert_validation_code(
                "ATTESTATION_REQUIRED",
                lambda: wp001.validate_cell_evidence(
                    evidence_path,
                    self.candidate,
                    self.candidate_digest,
                    production_root,
                ),
            )

    def test_valid_owner_signed_five_cell_matrix_passes_and_is_snapshotted(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            candidate, candidate_digest, factory = self.signed_factory(base)
            production_root = base / "tests" / "evidence" / "remote"
            probes: list[wp001.ValidatedProbe] = []
            evidence: list[wp001.ValidatedCellEvidence] = []
            for cell_id in wp001.REQUIRED_CELL_IDS:
                for transport, scenario_ids in (
                    ("stdio", list(STDIO_SCENARIO_IDS)),
                    ("websocket", list(WEBSOCKET_SCENARIO_IDS)),
                ):
                    probe_path, _, evidence_path, _ = factory.build(
                        production_root,
                        cell_id,
                        transport,
                        scenario_ids,
                        evidence_kind="real",
                    )
                    probe = wp001.validate_probe(
                        probe_path,
                        candidate,
                        candidate_digest,
                        production_root,
                    )
                    record = wp001.validate_cell_evidence(
                        evidence_path,
                        candidate,
                        candidate_digest,
                        production_root,
                    )
                    probes.append(probe)
                    evidence.append(record)
            self.assertEqual(wp001.cross_validate_references(evidence, probes), [])
            probe_map = {probe.probe_id: probe for probe in probes}
            evidence = [
                wp001.snapshot_real_evidence(base / "cas", record, probe_map)
                for record in evidence
            ]
            report, gate = wp001.build_reports(
                candidate,
                candidate_digest,
                evidence,
                probes,
                wp001.discover_local_capabilities(),
                [],
            )
            self.assertEqual(report["status"], "passed")
            self.assertTrue(gate["eligibleForOwnerReview"])
            self.assertFalse(gate["accepted"])
            self.assertTrue(
                all(
                    item["snapshotDigest"]
                    for cell in report["cells"]
                    for item in cell["realEvidence"]
                )
            )

    def test_wrong_signature_and_cross_cell_replay_are_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            candidate, candidate_digest, factory = self.signed_factory(base)
            production_root = base / "tests" / "evidence" / "remote"
            ids = list(STDIO_SCENARIO_IDS)
            _, _, evidence_path, _ = factory.build(
                production_root,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                ids,
                evidence_kind="real",
            )
            signature = evidence_path.parent / "attestation.sig"
            canonical_signature = signature.read_bytes()
            signature.write_bytes(canonical_signature.replace(b"\n", b"\r\n"))
            self.assert_validation_code(
                "ATTESTATION_SIGNATURE_FORMAT",
                lambda: wp001.validate_cell_evidence(
                    evidence_path,
                    candidate,
                    candidate_digest,
                    production_root,
                ),
            )
            signature.write_bytes(canonical_signature)
            wrong_signer_root = base / "wrong-signer"
            wrong_signer_root.mkdir()
            wrong_private_key, _, _ = create_test_signer(wrong_signer_root)
            attestation = json.loads(
                (evidence_path.parent / "attestation.json").read_text(encoding="utf-8")
            )
            signature.write_bytes(
                sign_message(
                    wrong_private_key, wp001.attestation_message(attestation)
                )
            )
            self.assert_validation_code(
                "ATTESTATION_SIGNATURE",
                lambda: wp001.validate_cell_evidence(
                    evidence_path,
                    candidate,
                    candidate_digest,
                    production_root,
                ),
            )

            first_root = base / "first" / "tests" / "evidence" / "remote"
            second_root = base / "second" / "tests" / "evidence" / "remote"
            _, _, first_evidence, _ = factory.build(
                first_root,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                ids,
                evidence_kind="real",
            )
            _, _, second_evidence, _ = factory.build(
                second_root,
                wp001.REQUIRED_CELL_IDS[1],
                "stdio",
                ids,
                evidence_kind="real",
            )
            (second_evidence.parent / "attestation.json").write_bytes(
                (first_evidence.parent / "attestation.json").read_bytes()
            )
            (second_evidence.parent / "attestation.sig").write_bytes(
                (first_evidence.parent / "attestation.sig").read_bytes()
            )
            self.assert_validation_code(
                "VALUE_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    second_evidence,
                    candidate,
                    candidate_digest,
                    second_root,
                ),
            )

            transport_root = base / "transport" / "tests" / "evidence" / "remote"
            _, _, transport_evidence, _ = factory.build(
                transport_root,
                wp001.REQUIRED_CELL_IDS[0],
                "websocket",
                list(WEBSOCKET_SCENARIO_IDS),
                evidence_kind="real",
            )
            (transport_evidence.parent / "attestation.json").write_bytes(
                (first_evidence.parent / "attestation.json").read_bytes()
            )
            (transport_evidence.parent / "attestation.sig").write_bytes(
                (first_evidence.parent / "attestation.sig").read_bytes()
            )
            self.assert_validation_code(
                "VALUE_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    transport_evidence,
                    candidate,
                    candidate_digest,
                    transport_root,
                ),
            )

            changed_candidate = copy.deepcopy(candidate)
            changed_candidate["product"]["repository"] = "github.com/littleware/other"  # type: ignore[index]
            changed_digest = wp001.sha256_bytes(
                wp001.canonical_bytes(changed_candidate)
            )
            self.assert_validation_code(
                "DIGEST_MISMATCH",
                lambda: wp001.validate_cell_evidence(
                    first_evidence,
                    changed_candidate,
                    changed_digest,
                    first_root,
                ),
            )

    def test_attestation_manifest_rejects_bool_and_float_sizes(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            candidate, candidate_digest, factory = self.signed_factory(base)
            production_root = base / "tests" / "evidence" / "remote"
            ids = list(STDIO_SCENARIO_IDS)
            _, _, evidence_path, _ = factory.build(
                production_root,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                ids,
                evidence_kind="real",
            )
            attestation_path = evidence_path.parent / "attestation.json"
            original = json.loads(attestation_path.read_text(encoding="utf-8"))
            for invalid in (True, float(original["fileManifest"][0]["size"])):
                with self.subTest(invalid=invalid):
                    attestation = copy.deepcopy(original)
                    attestation["fileManifest"][0]["size"] = invalid
                    write_json(attestation_path, attestation)
                    self.assert_validation_code(
                        "TYPE_INTEGER_REQUIRED",
                        lambda: wp001.validate_cell_evidence(
                            evidence_path,
                            candidate,
                            candidate_digest,
                            production_root,
                        ),
                    )

    def test_exact_initialize_response_and_schema_are_enforced(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            fixture_root = Path(temporary) / "fixtures"
            fixture_marker(fixture_root)
            ids = list(STDIO_SCENARIO_IDS)
            probe_path, probe, _, _ = self.factory.build(
                fixture_root,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                ids,
                evidence_kind="fixture",
            )
            del probe["handshake"]["initializeResponse"]["platformOs"]  # type: ignore[index]
            write_json(probe_path, probe)
            self.assert_validation_code(
                "MISSING_FIELD",
                lambda: wp001.validate_probe(
                    probe_path,
                    self.candidate,
                    self.candidate_digest,
                    Path(temporary) / "production",
                ),
            )
            probe["handshake"]["initializeResponse"]["platformOs"] = "linux"  # type: ignore[index]
            probe["generatedSchemaDigest"] = "sha256:" + "0" * 64
            write_json(probe_path, probe)
            self.assert_validation_code(
                "DIGEST_MISMATCH",
                lambda: wp001.validate_probe(
                    probe_path,
                    self.candidate,
                    self.candidate_digest,
                    Path(temporary) / "production",
                ),
            )

    def test_ads_hardlinks_and_true_persistence_flags_are_rejected(self) -> None:
        self.assert_validation_code(
            "INVALID_RELATIVE_PATH",
            lambda: wp001._require_relative_path(
                "receipt.json:hidden", "fixture.path"
            ),
        )
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            fixture_root = base / "fixtures"
            fixture_marker(fixture_root)
            ids = list(STDIO_SCENARIO_IDS)
            _, _, evidence_path, evidence = self.factory.build(
                fixture_root,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                ids,
                evidence_kind="fixture",
            )
            receipt = evidence_path.parent / "scenario-G1-CDX-001.json"
            outside = base / "outside.json"
            outside.write_bytes(receipt.read_bytes())
            receipt.unlink()
            os.link(outside, receipt)
            self.assert_validation_code(
                "HARDLINK_REJECTED",
                lambda: wp001.validate_cell_evidence(
                    evidence_path,
                    self.candidate,
                    self.candidate_digest,
                    base / "production",
                ),
            )

            receipt.unlink()
            content = json.loads(outside.read_text(encoding="utf-8"))
            content["secretValuePersisted"] = True
            write_json(receipt, content)
            raw = receipt.read_bytes()
            for entry in evidence["evidenceFiles"]:  # type: ignore[index]
                if entry["path"] == "scenario-G1-CDX-001.json":
                    entry["size"] = len(raw)
                    entry["digest"] = wp001.sha256_bytes(raw)
            write_json(evidence_path, evidence)
            self.assert_validation_code(
                "PERSISTENCE_FLAG",
                lambda: wp001.validate_cell_evidence(
                    evidence_path,
                    self.candidate,
                    self.candidate_digest,
                    base / "production",
                ),
            )

    def test_symlink_and_reparse_components_are_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            target = root / "target.json"
            target.write_text("{}\n", encoding="utf-8")
            link = root / "linked.json"
            try:
                link.symlink_to(target)
            except OSError as exc:
                self.skipTest(f"test filesystem cannot create symlinks: {exc}")
            self.assert_validation_code(
                "SYMLINK_OR_REPARSE_POINT",
                lambda: wp001._reject_link_chain(link, "test.path"),
            )
            dangling = root / "dangling.json"
            dangling.symlink_to(root / "absent.json")
            self.assert_validation_code(
                "SYMLINK_OR_REPARSE_POINT",
                lambda: wp001._reject_link_chain(dangling, "test.path"),
            )
            directory = root / "directory"
            directory.mkdir()
            directory_link = root / "directory-link"
            directory_link.symlink_to(directory, target_is_directory=True)
            self.assert_validation_code(
                "SYMLINK_OR_REPARSE_POINT",
                lambda: wp001._reject_link_chain(
                    directory_link / "child.json", "test.path"
                ),
            )

    @unittest.skipUnless(os.name == "nt", "NTFS alternate streams are Windows-only")
    def test_actual_windows_alternate_streams_are_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            candidate_path = root / "candidate.json"
            candidate_path.write_bytes((ROOT / "candidate.json").read_bytes())
            try:
                Path(str(candidate_path) + ":hidden").write_bytes(b"hidden")
            except OSError as exc:
                self.skipTest(f"test filesystem does not support file ADS: {exc}")
            self.assert_validation_code(
                "WINDOWS_ALTERNATE_STREAM",
                lambda: wp001._load_candidate(candidate_path),
            )

            directory = root / "bundle"
            directory.mkdir()
            try:
                Path(str(directory) + ":hidden").write_bytes(b"hidden")
            except OSError as exc:
                self.fail(
                    "NTFS accepted a file alternate stream but could not create the "
                    f"required directory alternate-stream fixture: {exc}"
                )
            self.assert_validation_code(
                "WINDOWS_ALTERNATE_STREAM",
                lambda: wp001._reject_link_chain(
                    directory / "receipt.json", "test.bundle"
                ),
            )

    def test_soak_receipt_fields_do_not_accept_bool_or_float_aliases(self) -> None:
        mutations = (("ordered", 1, "TYPE_BOOLEAN_REQUIRED"),)
        mutations += (("outputBytes", float(wp001.MIN_SOAK_OUTPUT_BYTES), "TYPE_INTEGER_REQUIRED"),)
        for index, (field, invalid, expected) in enumerate(mutations):
            with self.subTest(field=field), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                fixture_root = root / f"fixtures-{index}"
                fixture_marker(fixture_root)
                ids = list(WEBSOCKET_SCENARIO_IDS)
                _, _, evidence_path, evidence = self.factory.build(
                    fixture_root,
                    wp001.REQUIRED_CELL_IDS[0],
                    "websocket",
                    ids,
                    evidence_kind="fixture",
                )
                receipt_path = evidence_path.parent / "soak.json"
                receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
                receipt[field] = invalid
                write_json(receipt_path, receipt)
                raw = receipt_path.read_bytes()
                for entry in evidence["evidenceFiles"]:
                    if entry["path"] == "soak.json":
                        entry["size"] = len(raw)
                        entry["digest"] = wp001.sha256_bytes(raw)
                write_json(evidence_path, evidence)
                self.assert_validation_code(
                    expected,
                    lambda: wp001.validate_cell_evidence(
                        evidence_path,
                        self.candidate,
                        self.candidate_digest,
                        root / "production",
                    ),
                )

    def test_failed_child_cannot_be_masked_as_unavailable(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            fixture_root = Path(temporary) / "fixtures"
            fixture_marker(fixture_root)
            ids = list(STDIO_SCENARIO_IDS)
            _, _, evidence_path, evidence = self.factory.build(
                fixture_root,
                wp001.REQUIRED_CELL_IDS[0],
                "stdio",
                ids,
                evidence_kind="fixture",
            )
            evidence["status"] = "unavailable"
            evidence["findings"] = [
                {"code": "ACTUAL-FAILURE", "status": "failed", "message": "failure"}
            ]
            write_json(evidence_path, evidence)
            self.assert_validation_code(
                "STATUS_CONTRADICTION",
                lambda: wp001.validate_cell_evidence(
                    evidence_path,
                    self.candidate,
                    self.candidate_digest,
                    Path(temporary) / "production",
                ),
            )

    def test_diagnostics_are_excluded_and_discovery_is_hermetic(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            production = base / "production"
            diagnostics = production / "diagnostics"
            diagnostics.mkdir(parents=True)
            write_json(
                diagnostics / "diagnostic.json",
                {
                    "schema": wp001.DIAGNOSTIC_PROBE_SCHEMA,
                    "processLocation": "diagnostic-container",
                },
            )
            probes, evidence, errors = wp001.discover_evidence_paths(
                production, (), (), (diagnostics,)
            )
            self.assertEqual((probes, evidence, errors), ([], [], []))
            explicit = diagnostics / "diagnostic.json"
            _, _, explicit_errors = wp001.discover_evidence_paths(
                production, (), (explicit,), ()
            )
            self.assertEqual(
                [error.code for error in explicit_errors], ["DIAGNOSTIC_EVIDENCE"]
            )
        first = wp001.discover_local_capabilities()
        second = wp001.discover_local_capabilities()
        self.assertEqual(first, second)
        self.assertEqual(first.host["os"], "not-probed")

    def test_content_addressed_output_is_read_only_reusable_and_detects_tampering(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "out"
            payload = {"schema": "fixture/v1", "status": "blocked"}
            path, digest = wp001._write_content_addressed(root, "package.json", payload)
            self.assertEqual(path.parent.name, digest.removeprefix("sha256:"))
            original = path.read_bytes()
            self.assertTrue(wp001._is_read_only(path))
            self.assertTrue(wp001._is_read_only(path.parent))
            reused, reused_digest = wp001._write_content_addressed(
                root, "package.json", payload
            )
            self.assertEqual((reused, reused_digest), (path, digest))
            self.assertEqual(reused.read_bytes(), original)
            self.assertTrue(wp001._is_read_only(reused))

            os.chmod(path, stat.S_IREAD | stat.S_IWRITE)
            self.assertFalse(wp001._is_read_only(path))
            repaired, _ = wp001._write_content_addressed(root, "package.json", payload)
            self.assertEqual(repaired.read_bytes(), original)
            self.assertTrue(wp001._is_read_only(repaired))

            os.chmod(path, stat.S_IREAD | stat.S_IWRITE)
            path.write_bytes(b"tampered\n")
            self.assert_validation_code(
                "IMMUTABLE_OUTPUT_CONFLICT",
                lambda: wp001._write_content_addressed(root, "package.json", payload),
            )
            self.assertEqual(path.read_bytes(), b"tampered\n")

    def test_empty_verifier_run_is_blocked_without_host_probing(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            namespace = type(
                "Args",
                (),
                {
                    "candidate": ROOT / "candidate.json",
                    "production_root": base / "production",
                    "fixture_roots": (base / "fixtures",),
                    "diagnostic_roots": (base / "diagnostics",),
                    "probe": [],
                    "output": base / "package",
                    "gate_output": base / "g1",
                    "matrix": "G1",
                },
            )()
            stdout = io.StringIO()
            with (
                mock.patch.object(wp001, "_parse_args", return_value=namespace),
                mock.patch("sys.stdout", stdout),
            ):
                self.assertEqual(wp001.main([]), 2)
            result = json.loads(stdout.getvalue())
            self.assertEqual(result["status"], "blocked")
            self.assertTrue(
                all(item["status"] == "unavailable" for item in result["requiredCells"])
            )


if __name__ == "__main__":
    unittest.main()
