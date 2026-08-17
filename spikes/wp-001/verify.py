#!/usr/bin/env python3
"""Verify immutable WP-001 Codex feasibility evidence.

This verifier consumes pre-collected ``spacesuit.wp001.probe/v2`` handshake
records and ``spacesuit.wp001.cell-evidence/v2`` verdict records. It never
starts Codex, a container runtime, or the Rust probe. Production evidence is
accepted only below ``tests/evidence/remote``. Test fixtures are accepted only
below a root carrying the exact fixture marker described below, and never
satisfy a release cell.

Exit codes:
    0: all five required real cells passed and a G1 candidate was written
    1: evidence or candidate validation failed
    2: the candidate is blocked because required real evidence is unavailable
"""

from __future__ import annotations

import argparse
import dataclasses
import datetime as dt
import hashlib
import json
import os
import re
import stat
import unicodedata
import uuid
from pathlib import Path, PurePosixPath, PureWindowsPath
from typing import Any, Iterable, Mapping, Sequence
from urllib.parse import urlsplit

import attest as wp001_attest


CANDIDATE_SCHEMA = "spacesuit.wp001.candidate/v2"
PROBE_SCHEMA = "spacesuit.wp001.probe/v2"
DIAGNOSTIC_PROBE_SCHEMA = "spacesuit.wp001.diagnostic-probe/v1"
CELL_EVIDENCE_SCHEMA = "spacesuit.wp001.cell-evidence/v2"
FIXTURE_ROOT_SCHEMA = "spacesuit.wp001.fixture-root/v1"
PACKAGE_REPORT_SCHEMA = "spacesuit.wp001.package-report/v2"
G1_CANDIDATE_SCHEMA = "spacesuit.wp001.g1-candidate/v2"
OUTPUT_ENVELOPE_SCHEMA = "spacesuit.content-addressed/v1"
ATTESTATION_SCHEMA = "spacesuit.wp001.bundle-attestation/v2"
ATTESTATION_REFERENCE_SCHEMA = "spacesuit.wp001.attestation-reference/v2"
ASSET_RECEIPT_SCHEMA = "spacesuit.wp001.asset-receipt/v2"
SCHEMA_RECEIPT_SCHEMA = "spacesuit.wp001.schema-receipt/v2"
SCENARIO_RECEIPT_SCHEMA = "spacesuit.wp001.scenario-receipt/v2"
SOAK_RECEIPT_SCHEMA = "spacesuit.wp001.soak-receipt/v2"
RUNTIME_PLACEMENT_RECEIPT_SCHEMA = "spacesuit.wp001.runtime-placement-receipt/v2"
MATRIX_FACTS_SCHEMA = "spacesuit.wp001.matrix-facts/v2"
SNAPSHOT_SCHEMA = "spacesuit.wp001.evidence-snapshot/v2"
COMMAND_RESOLUTION_SCHEMA = "spacesuit.wp001.command-resolution/v2"

EXPECTED_CANDIDATE_DIGEST = "sha256:b99bfd357adae4e514d39039a27a153ef119f14b4ae3ca8d88c331c363b88a9f"
FIXTURE_MARKER = ".wp001-fixture-root.json"
STATUSES = frozenset({"passed", "failed", "blocked", "unavailable"})
TRANSPORTS = frozenset({"stdio", "websocket"})
OBSERVATION_TRANSPORTS = frozenset({"stdio", "websocket", "headless", "host"})
OBSERVATION_KINDS = frozenset(
    {
        "direct-app-server",
        "official-remote-tui",
        "official-headless",
        "host-runtime",
        "security-probe",
        "performance-probe",
        "static-contract",
    }
)
DIGEST_RE = re.compile(r"^sha256:[0-9a-f]{64}$")
SOURCE_REVISION_RE = re.compile(r"^[0-9a-f]{40}$")
SAFE_ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._:-]{0,255}$")
MAX_JSON_BYTES = 2 * 1024 * 1024
MAX_EVIDENCE_FILE_BYTES = 16 * 1024 * 1024
MAX_EVIDENCE_PACKAGE_BYTES = 256 * 1024 * 1024
MIN_SOAK_SECONDS = 30 * 60
MIN_SOAK_OUTPUT_BYTES = 1024 * 1024 * 1024

REQUIRED_CELL_IDS = (
    "LOCAL-MACOS-ARM64-ORBSTACK",
    "LOCAL-MACOS-ARM64-DOCKER-DESKTOP",
    "LOCAL-MACOS-AMD64-ORBSTACK",
    "LOCAL-MACOS-AMD64-DOCKER-DESKTOP",
    "LOCAL-WINDOWS11-AMD64-DOCKER-DESKTOP",
)

STDIO_OWNED_SCENARIOS = frozenset(
    {
        "G1-CDX-001",
        "G1-CDX-002",
        "G1-CDX-003",
        "G1-CDX-004",
        "G1-CDX-010",
        "G1-CDX-012",
        "G1-CDX-013",
        "G1-CDX-021",
        "G1-CDX-022",
        "G1-CDX-023",
        "G1-CDX-024",
        "G1-CDX-028",
        "G1-CDX-030",
        "G1-CDX-031",
        "G1-CDX-032",
        "G1-CDX-033",
    }
)
HYBRID_SCENARIOS = frozenset(
    {
        "G1-CDX-005",
        "G1-CDX-007",
        "G1-CDX-020",
        "G1-CDX-027",
        "G1-CDX-034",
        "G1-CDX-035",
    }
)
CONDITIONED_CLAUSES = frozenset(
    {
        ("G1-CDX-004", "archive"),
        ("G1-CDX-018", "local-audio-file-input"),
    }
)

LEGACY_REAL_EVIDENCE_SCHEMAS = frozenset(
    {
        "spacesuit.wp001.probe/v1",
        "spacesuit.wp001.cell-evidence/v1",
        "spacesuit.wp001.bundle-attestation/v1",
        "spacesuit.wp001.attestation-reference/v1",
        "spacesuit.wp001.asset-receipt/v1",
        "spacesuit.wp001.schema-receipt/v1",
        "spacesuit.wp001.scenario-receipt/v1",
        "spacesuit.wp001.soak-receipt/v1",
        "spacesuit.wp001.runtime-placement-receipt/v1",
        "spacesuit.wp001.matrix-facts/v1",
        "spacesuit.wp001.evidence-snapshot/v1",
    }
)

SCENARIO_REQUIRED_CHECKS: Mapping[str, tuple[str, ...]] = {
    "G1-CDX-001": ("artifact-pair-verified", "schema-fingerprint-matched", "single-app-server", "typed-handshake"),
    "G1-CDX-002": ("stdio-no-listener", "thread-created", "prompt-submitted", "ordered-output", "model-controls-exercised", "reasoning-controls-exercised"),
    "G1-CDX-003": ("transport-loss-injected", "same-thread-reconciled", "no-duplicate-work", "no-output-loss", "single-app-server"),
    "G1-CDX-004": ("resume-state-preserved", "fork-parentage-preserved"),
    "G1-CDX-005": ("official-interrupt", "client-close-outcome", "app-server-exit-outcome", "host-sleep-outcome", "network-transition-outcome", "visible-terminal-outcome", "no-host-fallback"),
    "G1-CDX-006": ("terminal-resize", "alternate-screen", "unicode-round-trip", "color-preserved", "long-lines-preserved", "large-burst-preserved", "control-keys", "terminal-restored"),
    "G1-CDX-007": ("approval-surfaced-all-clients", "all-offered-responses", "no-interpretation", "no-auto-answer", "no-fabricated-approval-semantics", "outer-plan-unchanged"),
    "G1-CDX-008": ("slash-commands", "interactive-error", "recovery", "same-thread"),
    "G1-CDX-009": ("shell-escape-inside", "cwd-inside", "mounts-inside", "namespace-inside"),
    "G1-CDX-010": ("mcp-server-inside", "mcp-children-inside"),
    "G1-CDX-011": ("declared-project-state-only", "declared-user-state-only", "skills-resolved", "hooks-resolved", "instructions-resolved", "configuration-resolved", "status-line-resolved"),
    "G1-CDX-012": ("subagents-started", "subagent-tools-inside", "subagent-processes-inside", "subagent-credentials-inside", "outer-policy-unchanged"),
    "G1-CDX-013": ("file-search", "git", "allowed-web-search", "browser-or-tool", "background-process", "all-processes-inside"),
    "G1-CDX-014": ("ordinary-paste", "large-paste", "no-truncation", "no-corruption", "no-host-execution", "no-protocol-rewrite"),
    "G1-CDX-015": ("initial-image", "all-native-path-classes", "opaque-attachment-mechanism"),
    "G1-CDX-016": ("clipboard-image", "opaque-attachment-mechanism", "no-broad-host-exposure"),
    "G1-CDX-017": ("image-drag-drop", "accepted-non-image-kinds", "workspace-paths", "declared-external-paths"),
    "G1-CDX-018": (),
    "G1-CDX-019": ("declared-paths-accepted", "undeclared-paths-rejected", "spaces-covered", "unicode-covered", "macos-temp-covered", "drive-letter-covered", "unc-disposition-recorded"),
    "G1-CDX-020": ("attachment-history-resumed", "no-invalid-host-path", "no-grant-widening", "no-provider-text-reconstruction"),
    "G1-CDX-021": ("concurrent-threads-independent", "detach-with-active-work", "reconnect", "no-thread-crossing", "no-environment-crossing", "no-credential-crossing", "no-output-crossing"),
    "G1-CDX-022": ("argument-input", "prompt-file-input", "stdin-input", "ordered-native-events", "final-output-identifiable", "json-envelope", "jsonl-envelope"),
    "G1-CDX-023": ("cancellation", "timeout", "signals", "consumer-disconnect", "exact-exit-disposition", "terminal-outcomes-distinct"),
    "G1-CDX-024": ("buffer-bound", "retained-byte-bound", "retention-time-bound", "consumer-stall-bound", "exact-backpressure-accounting", "no-reorder", "no-drop", "no-fabrication"),
    "G1-CDX-025": ("compatible-arguments-byte-exact", "spaces-preserved", "empty-values-preserved", "repeats-preserved", "leading-dashes-preserved", "protected-conflicts-rejected"),
    "G1-CDX-026": ("raw-tunnel", "ipv4-loopback", "ipv6-loopback", "wildcard-rejected", "lan-rejected", "missing-auth-rejected", "wrong-auth-rejected", "expired-auth-rejected", "replayed-auth-rejected", "rotated-auth-rejected", "exact-thread-and-pair"),
    "G1-CDX-027": ("mixed-pair-rejected", "unverifiable-pair-rejected", "runtime-schema-mismatch-rejected", "unavailable-capability-rejected", "killed-components-rejected", "rejected-before-credentials", "no-host-runtime-or-tool", "no-private-protocol", "no-proxy", "no-wire-rewrite", "no-second-server-container-or-sidecar", "no-silent-fallback"),
    "G1-CDX-028": ("advertised-control-inventory", "every-permission-control", "every-sandbox-profile", "same-thread", "next-turn-profile-effective", "outer-plan-unchanged", "process-placement-preserved", "no-fabricated-control"),
    "G1-CDX-029": ("duration-threshold", "output-threshold", "deterministic-index", "ordered-output", "zero-duplicates", "detach-reconnect", "same-thread", "interrupt-responsive", "controller-memory-bounded", "retained-storage-bounded", "terminal-restored", "no-transport-loss", "no-host-fallback"),
    "G1-CDX-030": ("schema-generated", "rust-types-generated", "direct-client-compiled", "unknown-major-rejected", "missing-method-rejected", "runtime-schema-mismatch-rejected", "ad-hoc-object-rejected"),
    "G1-CDX-031": ("rust-client-trusted-host", "one-app-server-primary-environment", "codex-runtime-primary-environment", "all-tools-primary-environment", "no-environment-spacesuit-driver"),
    "G1-CDX-032": ("no-python-sdk", "no-typescript-sdk", "no-wrapper", "no-tui-driving", "no-pty-driving", "documented-methods-only", "methods-in-generated-schema"),
    "G1-CDX-033": ("typed-requests", "typed-responses", "typed-notifications", "typed-errors", "typed-reconnect", "raw-frames-process-private", "no-proxy-persistence-replay-forward-or-rewrite"),
    "G1-CDX-034": ("quiescent-boundary", "no-active-turn", "no-pending-request", "stdio-to-websocket", "websocket-to-stdio", "stable-managed-instance", "process-generation-increased", "no-generation-overlap", "same-persisted-thread", "official-tui-resumed", "no-g1-controller-handoff-claim"),
    "G1-CDX-035": ("exact-official-commands", "maturity-recorded", "support-designations-recorded", "unpinned-command-rejected", "changed-command-rejected", "no-fallback"),
}

FORBIDDEN_SECRET_KEYS = frozenset(
    {
        "apikey",
        "authorization",
        "bearer",
        "cookie",
        "credential",
        "credentials",
        "password",
        "privatekey",
        "secret",
        "secrets",
        "token",
        "tokens",
    }
)
ALLOWED_SECRET_METADATA_KEYS = frozenset(
    {"secretvaluepersisted", "rawprotocolpersisted"}
)
FORBIDDEN_SECRET_KEY_FRAGMENTS = frozenset(
    {
        "apikey",
        "authorization",
        "bearer",
        "cookie",
        "credential",
        "password",
        "privatekey",
        "secret",
        "token",
    }
)

SECRET_PATTERNS = (
    ("openai-key", re.compile(rb"\bsk-[A-Za-z0-9_-]{16,}\b")),
    ("slack-token", re.compile(rb"\bxox[a-z]-[A-Za-z0-9-]{10,}\b", re.I)),
    ("github-token", re.compile(rb"\bgh[pousr]_[A-Za-z0-9]{20,}\b")),
    ("aws-access-key", re.compile(rb"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b")),
    ("private-key", re.compile(rb"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----")),
    ("bearer-header", re.compile(rb"authorization\s*:\s*bearer\s+\S+", re.I)),
    (
        "jwt",
        re.compile(rb"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b"),
    ),
    ("url-userinfo", re.compile(rb"https?://[^\s/:@]+:[^\s/@]+@", re.I)),
)


class ValidationError(Exception):
    """A stable, value-free validation failure."""

    def __init__(self, code: str, location: str, message: str):
        super().__init__(f"{code} at {location}: {message}")
        self.code = code
        self.location = location
        self.message = message

    def safe_finding(self) -> dict[str, str]:
        return {
            "code": self.code,
            "location": self.location,
            "message": self.message,
            "status": "failed",
        }


@dataclasses.dataclass(frozen=True)
class EvidenceArtifact:
    relative_path: str
    digest: str
    size: int
    media_type: str
    content: bytes
    parsed_json: Any | None


@dataclasses.dataclass(frozen=True)
class ValidatedCellEvidence:
    path: Path
    payload: Mapping[str, Any]
    cell_evidence_digest: str
    evidence_package_digest: str
    evidence_artifacts: tuple[EvidenceArtifact, ...]
    attestation_payload: Mapping[str, Any] | None
    attestation_digest: str | None
    attestation_bytes: bytes | None
    signature_bytes: bytes | None
    snapshot_digest: str | None = None
    snapshot_path: str | None = None

    @property
    def cell_id(self) -> str:
        return str(self.payload["cellId"])

    @property
    def status(self) -> str:
        return str(self.payload["status"])

    @property
    def evidence_kind(self) -> str:
        return str(self.payload["evidenceKind"])

    @property
    def transport(self) -> str:
        return str(self.payload["transport"]["kind"])


@dataclasses.dataclass(frozen=True)
class ValidatedProbe:
    path: Path
    payload: Mapping[str, Any]
    probe_digest: str
    evidence_kind: str
    canonical_payload: bytes

    @property
    def probe_id(self) -> str:
        return str(self.payload["probeId"])

    @property
    def cell_id(self) -> str:
        return str(self.payload["cellId"])

    @property
    def status(self) -> str:
        return str(self.payload["status"])

    @property
    def transport(self) -> str:
        return str(self.payload["transport"])


@dataclasses.dataclass(frozen=True)
class Discovery:
    host: Mapping[str, Any]
    runtimes: Mapping[str, Mapping[str, Any]]


def canonical_bytes(value: Any) -> bytes:
    try:
        return json.dumps(
            value,
            sort_keys=True,
            separators=(",", ":"),
            ensure_ascii=False,
            allow_nan=False,
        ).encode("utf-8")
    except (TypeError, ValueError, UnicodeError) as exc:
        raise ValidationError(
            "INVALID_CANONICAL_JSON",
            "canonicalJson",
            "value cannot be represented as canonical UTF-8 JSON",
        ) from exc


def sha256_bytes(value: bytes) -> str:
    return "sha256:" + hashlib.sha256(value).hexdigest()


def _same_file_identity(left: os.stat_result, right: os.stat_result) -> bool:
    if left.st_dev != right.st_dev or left.st_size != right.st_size:
        return False
    left_inode = getattr(left, "st_ino", 0)
    right_inode = getattr(right, "st_ino", 0)
    if left_inode and right_inode and left_inode != right_inode:
        return False
    return getattr(left, "st_mtime_ns", 0) == getattr(right, "st_mtime_ns", 0)


def _read_regular_snapshot(path: Path, *, location: str, maximum: int) -> bytes:
    """Read one single-link regular file and reject check/open mutation."""

    _reject_link_chain(path, location)
    try:
        before = path.lstat()
    except OSError as exc:
        raise ValidationError("FILE_UNAVAILABLE", location, "required file is unavailable") from exc
    if not stat.S_ISREG(before.st_mode):
        raise ValidationError("NOT_REGULAR_FILE", location, "path is not a regular file")
    if getattr(before, "st_nlink", 1) != 1:
        raise ValidationError(
            "HARDLINK_REJECTED", location, "multiply-linked files are not accepted as evidence"
        )
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0)
    try:
        descriptor = os.open(path, flags)
    except OSError as exc:
        raise ValidationError("FILE_UNAVAILABLE", location, "required file is unavailable") from exc
    try:
        opened = os.fstat(descriptor)
        if not stat.S_ISREG(opened.st_mode) or not _same_file_identity(before, opened):
            raise ValidationError(
                "FILE_IDENTITY_CHANGED", location, "file identity changed while it was opened"
            )
        if getattr(opened, "st_nlink", 1) != 1:
            raise ValidationError(
                "HARDLINK_REJECTED", location, "multiply-linked files are not accepted as evidence"
            )
        captured = bytearray()
        while True:
            chunk = os.read(descriptor, min(1024 * 1024, maximum + 1 - len(captured)))
            if not chunk:
                break
            captured.extend(chunk)
            if len(captured) > maximum:
                raise ValidationError(
                    "FILE_TOO_LARGE", location, "file exceeds its fixed byte limit"
                )
        after = os.fstat(descriptor)
    finally:
        os.close(descriptor)
    try:
        final_path = path.lstat()
    except OSError as exc:
        raise ValidationError(
            "FILE_IDENTITY_CHANGED", location, "file disappeared during verification"
        ) from exc
    if (
        _is_link_or_reparse(path)
        or not _same_file_identity(opened, after)
        or not _same_file_identity(after, final_path)
        or getattr(final_path, "st_nlink", 1) != 1
    ):
        raise ValidationError(
            "FILE_IDENTITY_CHANGED", location, "file changed during verification"
        )
    _reject_link_chain(path, location)
    return bytes(captured)


def sha256_file(path: Path) -> tuple[str, int, bytes]:
    content = _read_regular_snapshot(
        path, location="evidenceFiles", maximum=MAX_EVIDENCE_FILE_BYTES
    )
    return sha256_bytes(content), len(content), content


def _reject_json_constant(_: str) -> None:
    raise ValueError("non-finite JSON number")


def _reject_duplicate_keys(pairs: Sequence[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON object key")
        result[key] = value
    return result


def load_json(path: Path, *, location: str) -> Any:
    try:
        content = _read_regular_snapshot(path, location=location, maximum=MAX_JSON_BYTES)
        text = content.decode("utf-8")
        value = json.loads(
            text,
            object_pairs_hook=_reject_duplicate_keys,
            parse_constant=_reject_json_constant,
        )
        canonical_bytes(value)
        return value
    except ValidationError:
        raise
    except (UnicodeError, ValueError, json.JSONDecodeError) as exc:
        raise ValidationError("INVALID_JSON", location, "input is not strict UTF-8 JSON") from exc


def _is_link_or_reparse(path: Path) -> bool:
    try:
        info = path.lstat()
    except OSError:
        return False
    if stat.S_ISLNK(info.st_mode):
        return True
    attributes = getattr(info, "st_file_attributes", 0)
    reparse_flag = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0)
    return bool(reparse_flag and attributes & reparse_flag)


def _windows_extended_path(path: Path) -> str:
    value = str(path.absolute())
    if value.startswith("\\\\?\\"):
        return value
    if value.startswith("\\\\"):
        return "\\\\?\\UNC\\" + value[2:]
    return "\\\\?\\" + value


def _reject_windows_alternate_streams(path: Path, location: str) -> None:
    """Reject every non-default NTFS data stream on an existing path."""

    if os.name != "nt":
        return
    import ctypes

    class Win32FindStreamData(ctypes.Structure):
        _fields_ = [
            ("stream_size", ctypes.c_longlong),
            ("stream_name", ctypes.c_wchar * 296),
        ]

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    find_first = kernel32.FindFirstStreamW
    find_first.argtypes = [
        ctypes.c_wchar_p,
        ctypes.c_int,
        ctypes.POINTER(Win32FindStreamData),
        ctypes.c_uint,
    ]
    find_first.restype = ctypes.c_void_p
    find_next = kernel32.FindNextStreamW
    find_next.argtypes = [ctypes.c_void_p, ctypes.POINTER(Win32FindStreamData)]
    find_next.restype = ctypes.c_int
    find_close = kernel32.FindClose
    find_close.argtypes = [ctypes.c_void_p]
    find_close.restype = ctypes.c_int

    data = Win32FindStreamData()
    invalid_handle = ctypes.c_void_p(-1).value
    handle = find_first(_windows_extended_path(path), 0, ctypes.byref(data), 0)
    if handle == invalid_handle:
        error = ctypes.get_last_error()
        if error in {1, 38, 50}:  # unsupported filesystem or no streams
            return
        raise ValidationError(
            "ADS_ENUMERATION_FAILED",
            location,
            "Windows alternate-stream enumeration failed closed",
        )
    try:
        while True:
            if data.stream_name != "::$DATA":
                raise ValidationError(
                    "WINDOWS_ALTERNATE_STREAM",
                    location,
                    "non-default NTFS alternate streams are not accepted",
                )
            if not find_next(handle, ctypes.byref(data)):
                error = ctypes.get_last_error()
                if error == 38:
                    break
                raise ValidationError(
                    "ADS_ENUMERATION_FAILED",
                    location,
                    "Windows alternate-stream enumeration failed closed",
                )
    finally:
        find_close(handle)


def _existing_chain(path: Path) -> Iterable[Path]:
    current = path.absolute()
    chain: list[Path] = []
    while True:
        chain.append(current)
        if current.parent == current:
            break
        current = current.parent
    yield from reversed(chain)


def _reject_link_chain(path: Path, location: str) -> None:
    for component in _existing_chain(path):
        try:
            component.lstat()
        except FileNotFoundError:
            continue
        except OSError as exc:
            raise ValidationError(
                "PATH_INSPECTION_FAILED",
                location,
                "path metadata could not be inspected safely",
            ) from exc
        if _is_link_or_reparse(component):
            raise ValidationError(
                "SYMLINK_OR_REPARSE_POINT",
                location,
                "links and reparse points are not accepted in evidence paths",
            )
        _reject_windows_alternate_streams(component, location)


def _require_regular_without_links(path: Path, location: str) -> None:
    _reject_link_chain(path, location)
    try:
        info = path.stat()
    except OSError as exc:
        raise ValidationError("FILE_UNAVAILABLE", location, "required file is unavailable") from exc
    if not stat.S_ISREG(info.st_mode):
        raise ValidationError("NOT_REGULAR_FILE", location, "path is not a regular file")


def _inside(path: Path, root: Path) -> bool:
    try:
        path.absolute().relative_to(root.absolute())
        return True
    except ValueError:
        return False


def _require_object(value: Any, location: str) -> Mapping[str, Any]:
    if not isinstance(value, dict):
        raise ValidationError("TYPE_OBJECT_REQUIRED", location, "value must be an object")
    return value


def _require_keys(
    value: Any,
    *,
    required: Iterable[str],
    optional: Iterable[str] = (),
    location: str,
) -> Mapping[str, Any]:
    obj = _require_object(value, location)
    required_set = set(required)
    allowed = required_set | set(optional)
    missing = sorted(required_set - set(obj))
    unknown = sorted(set(obj) - allowed)
    if missing:
        raise ValidationError(
            "MISSING_FIELD", location, "required field set is incomplete"
        )
    if unknown:
        raise ValidationError(
            "UNKNOWN_FIELD", location, "object contains a field outside the closed schema"
        )
    return obj


def _require_string(
    value: Any,
    location: str,
    *,
    exact: str | None = None,
    choices: Iterable[str] | None = None,
    max_length: int = 1024,
) -> str:
    if not isinstance(value, str) or not value or len(value) > max_length:
        raise ValidationError("TYPE_STRING_REQUIRED", location, "value must be bounded text")
    if any(ord(char) < 0x20 and char not in "\t\n\r" for char in value):
        raise ValidationError("CONTROL_CHARACTER", location, "text contains a control character")
    if exact is not None and value != exact:
        raise ValidationError("VALUE_MISMATCH", location, "value does not match the frozen candidate")
    if choices is not None and value not in set(choices):
        raise ValidationError("ENUM_VALUE", location, "value is outside the closed enumeration")
    return value


def _require_argv(
    value: Any,
    location: str,
    *,
    nonempty: bool,
    reject_placeholders: bool = False,
) -> list[str]:
    if not isinstance(value, list) or (nonempty and not value):
        raise ValidationError(
            "TYPE_ARRAY_REQUIRED", location, "argv must be an array with the required cardinality"
        )
    result: list[str] = []
    for index, argument in enumerate(value):
        argument_location = f"{location}[{index}]"
        if not isinstance(argument, str) or len(argument) > 4096:
            raise ValidationError(
                "TYPE_STRING_REQUIRED", argument_location, "argv value must be bounded text"
            )
        if index == 0 and nonempty and not argument:
            raise ValidationError(
                "TYPE_STRING_REQUIRED", argument_location, "argv executable must be nonempty"
            )
        if any(ord(char) < 0x20 for char in argument):
            raise ValidationError(
                "CONTROL_CHARACTER", argument_location, "argv contains a control character"
            )
        if reject_placeholders and ("{" in argument or "}" in argument):
            raise ValidationError(
                "UNRESOLVED_PLACEHOLDER",
                argument_location,
                "executed argv contains an unresolved or untyped placeholder",
            )
        result.append(argument)
    return result


def _require_bool(value: Any, location: str, *, exact: bool | None = None) -> bool:
    if type(value) is not bool:
        raise ValidationError("TYPE_BOOLEAN_REQUIRED", location, "value must be boolean")
    if exact is not None and value is not exact:
        raise ValidationError("VALUE_MISMATCH", location, "boolean violates the frozen contract")
    return value


def _require_int(
    value: Any,
    location: str,
    *,
    minimum: int | None = None,
    maximum: int | None = None,
    exact: int | None = None,
) -> int:
    if type(value) is not int:
        raise ValidationError("TYPE_INTEGER_REQUIRED", location, "value must be an integer")
    if exact is not None and value != exact:
        raise ValidationError("VALUE_MISMATCH", location, "integer violates the frozen contract")
    if minimum is not None and value < minimum:
        raise ValidationError("VALUE_TOO_SMALL", location, "integer is below the required bound")
    if maximum is not None and value > maximum:
        raise ValidationError("VALUE_TOO_LARGE", location, "integer exceeds the required bound")
    return value


def _require_digest(value: Any, location: str, *, exact: str | None = None) -> str:
    digest = _require_string(value, location, max_length=71)
    if not DIGEST_RE.fullmatch(digest):
        raise ValidationError("INVALID_DIGEST", location, "digest must be lowercase SHA-256")
    if exact is not None and digest != exact:
        raise ValidationError("DIGEST_MISMATCH", location, "digest does not match the frozen value")
    return digest


def _require_id(value: Any, location: str, *, exact: str | None = None) -> str:
    identifier = _require_string(value, location, exact=exact, max_length=256)
    if not SAFE_ID_RE.fullmatch(identifier):
        raise ValidationError("INVALID_IDENTIFIER", location, "identifier has an invalid shape")
    return identifier


def _require_probe_id(value: Any, location: str) -> str:
    identifier = _require_string(value, location, max_length=160)
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._:/-]{0,159}", identifier):
        raise ValidationError("INVALID_IDENTIFIER", location, "probe identifier has an invalid shape")
    return identifier


def _require_timestamp(value: Any, location: str) -> str:
    timestamp = _require_string(value, location, max_length=64)
    if not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z", timestamp):
        raise ValidationError(
            "INVALID_TIMESTAMP",
            location,
            "timestamp must use canonical UTC YYYY-MM-DDTHH:MM:SSZ form",
        )
    try:
        parsed = dt.datetime.strptime(timestamp, "%Y-%m-%dT%H:%M:%SZ")
    except ValueError as exc:
        raise ValidationError(
            "INVALID_TIMESTAMP", location, "timestamp is not a valid canonical UTC instant"
        ) from exc
    if parsed.strftime("%Y-%m-%dT%H:%M:%SZ") != timestamp:
        raise ValidationError(
            "INVALID_TIMESTAMP", location, "timestamp is not canonically serialized"
        )
    return timestamp


def _require_relative_path(value: Any, location: str) -> str:
    raw = _require_string(value, location, max_length=1024)
    if unicodedata.normalize("NFC", raw) != raw:
        raise ValidationError(
            "INVALID_RELATIVE_PATH", location, "path must use canonical Unicode normalization"
        )
    if "\\" in raw or ":" in raw or re.match(r"^[A-Za-z]:", raw):
        raise ValidationError(
            "INVALID_RELATIVE_PATH",
            location,
            "path must use portable relative POSIX syntax without alternate streams",
        )
    parsed = PurePosixPath(raw)
    if parsed.is_absolute() or not parsed.parts or any(part in {"", ".", ".."} for part in parsed.parts):
        raise ValidationError("INVALID_RELATIVE_PATH", location, "path traversal is not accepted")
    normalized = parsed.as_posix()
    if normalized != raw:
        raise ValidationError("INVALID_RELATIVE_PATH", location, "path must be normalized")
    windows_reserved = {
        "con",
        "prn",
        "aux",
        "nul",
        *(f"com{index}" for index in range(1, 10)),
        *(f"lpt{index}" for index in range(1, 10)),
    }
    for part in parsed.parts:
        if (
            not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}", part)
            or part.endswith((".", " "))
            or part.split(".", 1)[0].casefold() in windows_reserved
        ):
            raise ValidationError(
                "INVALID_RELATIVE_PATH",
                location,
                "path contains a non-portable or ambiguous component",
            )
    return normalized


def _scan_secret_keys(value: Any, location: str = "probe") -> None:
    if isinstance(value, dict):
        for key, child in value.items():
            normalized = re.sub(r"[^a-z0-9]", "", str(key).lower())
            if normalized not in ALLOWED_SECRET_METADATA_KEYS and (
                normalized in FORBIDDEN_SECRET_KEYS
                or any(fragment in normalized for fragment in FORBIDDEN_SECRET_KEY_FRAGMENTS)
            ):
                raise ValidationError(
                    "SECRET_FIELD",
                    location,
                    "evidence contains a forbidden secret-bearing field",
                )
            if normalized in ALLOWED_SECRET_METADATA_KEYS and child is not False:
                raise ValidationError(
                    "PERSISTENCE_FLAG",
                    location,
                    "secret and raw-protocol persistence flags must be false",
                )
            _scan_secret_keys(child, f"{location}.{key}")
    elif isinstance(value, list):
        for index, child in enumerate(value):
            _scan_secret_keys(child, f"{location}[{index}]")


def _scan_secret_bytes(content: bytes, location: str) -> None:
    for name, pattern in SECRET_PATTERNS:
        if pattern.search(content):
            raise ValidationError(
                "SECRET_CONTENT",
                location,
                f"content matched the forbidden {name} signature",
            )


def _require_absolute_posix_path(value: Any, location: str) -> str:
    path = _require_string(value, location, max_length=1024)
    parsed = PurePosixPath(path)
    if (
        not parsed.is_absolute()
        or "\\" in path
        or "{" in path
        or "}" in path
        or any(part in {".", ".."} for part in parsed.parts)
    ):
        raise ValidationError(
            "ABSOLUTE_PATH_REQUIRED",
            location,
            "path must be one resolved absolute POSIX path",
        )
    return path


def _require_native_executable_path(value: Any, host_os: str, location: str) -> str:
    path = _require_string(value, location, max_length=1024)
    if "{" in path or "}" in path:
        raise ValidationError(
            "UNRESOLVED_PLACEHOLDER", location, "executable path is unresolved"
        )
    if host_os.startswith("windows"):
        parsed_windows = PureWindowsPath(path)
        valid = parsed_windows.is_absolute() and bool(parsed_windows.drive)
    else:
        parsed_posix = PurePosixPath(path)
        valid = parsed_posix.is_absolute() and "\\" not in path
    if not valid:
        raise ValidationError(
            "ABSOLUTE_PATH_REQUIRED",
            location,
            "native executable must use the host's absolute path form",
        )
    return path


def _validate_loopback_endpoint(
    value: Any, *, scheme: str, host: str, port: int, location: str
) -> str:
    endpoint = _require_string(value, location, max_length=256)
    if "{" in endpoint or "}" in endpoint:
        raise ValidationError(
            "UNRESOLVED_PLACEHOLDER", location, "endpoint contains an unresolved placeholder"
        )
    try:
        parsed = urlsplit(endpoint)
        parsed_port = parsed.port
    except ValueError as exc:
        raise ValidationError(
            "INVALID_LOOPBACK_ENDPOINT", location, "endpoint cannot be parsed"
        ) from exc
    if (
        parsed.scheme != scheme
        or parsed.hostname != host
        or parsed_port != port
        or parsed.username is not None
        or parsed.password is not None
        or parsed.netloc != f"{host}:{port}"
        or parsed.path
        or parsed.query
        or parsed.fragment
    ):
        raise ValidationError(
            "INVALID_LOOPBACK_ENDPOINT",
            location,
            "endpoint must be the exact literal authenticated host-loopback authority",
        )
    return endpoint


def _validate_candidate_command_resolution(
    value: Any, command_keys: set[str]
) -> Mapping[str, Any]:
    location = "candidate.commandResolution"
    resolution = _require_keys(
        value,
        required=(
            "schema",
            "endpoints",
            "projectedSecretPath",
            "projectedSecretEnvironmentName",
            "promptFixture",
            "emptySchemaDirectory",
            "executionSurfaces",
        ),
        location=location,
    )
    _require_string(resolution["schema"], f"{location}.schema", exact=COMMAND_RESOLUTION_SCHEMA)
    endpoints = _require_keys(
        resolution["endpoints"],
        required=("environmentAppServer", "hostRawTunnel"),
        location=f"{location}.endpoints",
    )
    for endpoint_name in ("environmentAppServer", "hostRawTunnel"):
        endpoint_location = f"{location}.endpoints.{endpoint_name}"
        endpoint = _require_keys(
            endpoints[endpoint_name],
            required=("scheme", "host", "minimumPort", "maximumPort", "reservation"),
            location=endpoint_location,
        )
        _require_string(endpoint["scheme"], f"{endpoint_location}.scheme", exact="ws")
        _require_string(endpoint["host"], f"{endpoint_location}.host", exact="127.0.0.1")
        _require_int(endpoint["minimumPort"], f"{endpoint_location}.minimumPort", exact=1)
        _require_int(endpoint["maximumPort"], f"{endpoint_location}.maximumPort", exact=65535)
        _require_string(
            endpoint["reservation"], f"{endpoint_location}.reservation", exact="os-reserved"
        )
    _require_absolute_posix_path(
        resolution["projectedSecretPath"], f"{location}.projectedSecretPath"
    )
    environment_name = _require_string(
        resolution["projectedSecretEnvironmentName"],
        f"{location}.projectedSecretEnvironmentName",
        max_length=64,
    )
    if not re.fullmatch(r"[A-Z][A-Z0-9_]{0,63}", environment_name):
        raise ValidationError(
            "INVALID_ENVIRONMENT_NAME",
            f"{location}.projectedSecretEnvironmentName",
            "projected secret environment name is outside the strict public-name grammar",
        )
    prompt = _require_string(resolution["promptFixture"], f"{location}.promptFixture")
    if "{" in prompt or "}" in prompt:
        raise ValidationError(
            "UNRESOLVED_PLACEHOLDER", f"{location}.promptFixture", "prompt fixture is unresolved"
        )
    _require_absolute_posix_path(
        resolution["emptySchemaDirectory"], f"{location}.emptySchemaDirectory"
    )
    surfaces = _require_object(resolution["executionSurfaces"], f"{location}.executionSurfaces")
    expected_surfaces = {
        "version": "trusted-host",
        "appServerHelp": "primary-environment",
        "schema": "primary-environment",
        "stdio": "primary-environment",
        "websocket": "primary-environment",
        "remote": "trusted-host",
        "headlessArgument": "primary-environment",
        "headlessPromptFile": "primary-environment",
        "headlessStdin": "primary-environment",
    }
    if set(surfaces) != command_keys or surfaces != expected_surfaces:
        raise ValidationError(
            "COMMAND_SURFACE_MISMATCH",
            f"{location}.executionSurfaces",
            "command execution surfaces differ from the frozen native/environment boundary",
        )
    return resolution


def _validate_requested_executable_identity(
    value: Any, location: str
) -> Mapping[str, Any]:
    identity = _require_keys(
        value,
        required=("release", "binaryDigest", "binarySize"),
        location=location,
    )
    _require_string(identity["release"], f"{location}.release", exact="0.146.0")
    _require_digest(identity["binaryDigest"], f"{location}.binaryDigest")
    _require_int(identity["binarySize"], f"{location}.binarySize", minimum=1)
    return identity


def _validate_candidate_compatible_argument_cases(
    value: Any, command_keys: set[str]
) -> Mapping[int, tuple[str, ...]]:
    location = "candidate.corpus.compatibleArgumentCases"
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", location, "argument cases must be an array")
    expected_ids = (
        "spaces",
        "empty-values",
        "repeats",
        "leading-dashes",
        "remote-baseline",
        "reject-endpoint-conflict",
        "reject-release-binary-conflict",
        "reject-working-directory-conflict",
    )
    expected_metadata = {
        "spaces": (0, "remote", "forwarded", None),
        "empty-values": (0, "remote", "forwarded", None),
        "repeats": (0, "remote", "forwarded", None),
        "leading-dashes": (1, "remote", "forwarded", None),
        "remote-baseline": (2, "remote", "forwarded", None),
        "reject-endpoint-conflict": (2, "remote", "rejected", "endpoint"),
        "reject-release-binary-conflict": (2, "remote", "rejected", "release-binary"),
        "reject-working-directory-conflict": (2, "remote", "rejected", "working-directory"),
    }
    seen: list[str] = []
    by_observation: dict[int, list[str]] = {0: [], 1: [], 2: []}
    rejected_classes: set[str] = set()
    for index, case_value in enumerate(value):
        case_location = f"{location}[{index}]"
        case = _require_keys(
            case_value,
            required=(
                "id",
                "observationIndex",
                "commandKey",
                "disposition",
                "requestedArgv",
                "requestedExecutable",
                "decisionLayer",
                "conflictClass",
                "stableError",
            ),
            location=case_location,
        )
        case_id = _require_id(case["id"], f"{case_location}.id")
        seen.append(case_id)
        observation_index = _require_int(
            case["observationIndex"], f"{case_location}.observationIndex", minimum=0, maximum=2
        )
        by_observation[observation_index].append(case_id)
        command_key = _require_string(case["commandKey"], f"{case_location}.commandKey")
        if command_key not in command_keys:
            raise ValidationError(
                "UNKNOWN_COMMAND_KEY", f"{case_location}.commandKey", "case command is not frozen"
            )
        disposition = _require_string(
            case["disposition"],
            f"{case_location}.disposition",
            choices=("forwarded", "rejected"),
        )
        expected_observation, expected_command, expected_disposition, expected_conflict = (
            expected_metadata.get(case_id, (-1, "", "", ""))
        )
        if (
            observation_index != expected_observation
            or command_key != expected_command
            or disposition != expected_disposition
            or case["conflictClass"] != expected_conflict
        ):
            raise ValidationError(
                "ARGUMENT_CASE_MISMATCH",
                case_location,
                "argument case surface, observation, disposition, or conflict class differs",
            )
        requested = _require_argv(
            case["requestedArgv"], f"{case_location}.requestedArgv", nonempty=False
        )
        if disposition == "forwarded":
            _require_string(
                case["decisionLayer"],
                f"{case_location}.decisionLayer",
                exact="codex-compatible-argv",
            )
            if (
                not requested
                or case["requestedExecutable"] is not None
                or case["conflictClass"] is not None
                or case["stableError"] is not None
            ):
                raise ValidationError(
                    "ARGUMENT_CASE_MISMATCH",
                    case_location,
                    "forwarded cases cannot carry rejection metadata",
                )
        else:
            _require_string(
                case["decisionLayer"],
                f"{case_location}.decisionLayer",
                exact="spacesuit-pre-execution",
            )
            conflict_class = _require_string(
                case["conflictClass"],
                f"{case_location}.conflictClass",
                choices=("endpoint", "release-binary", "working-directory"),
            )
            rejected_classes.add(conflict_class)
            _require_id(case["stableError"], f"{case_location}.stableError")
            if conflict_class == "release-binary":
                _validate_requested_executable_identity(
                    case["requestedExecutable"],
                    f"{case_location}.requestedExecutable",
                )
                if requested:
                    raise ValidationError(
                        "ARGUMENT_CASE_MISMATCH",
                        case_location,
                        "release/binary conflict is a typed launch input, not an invented Codex flag",
                    )
            elif case["requestedExecutable"] is not None:
                raise ValidationError(
                    "ARGUMENT_CASE_MISMATCH",
                    case_location,
                    "only the release/binary conflict may request another executable identity",
                )
        if case_id == "spaces" and (
            requested[:1] != ["--config"]
            or not any(item.startswith("developer_instructions=") and " " in item for item in requested[1:])
        ):
            raise ValidationError("ARGUMENT_CASE_MISMATCH", case_location, "spaces case lacks spaces")
        if case_id == "empty-values" and (
            requested[:1] != ["--config"]
            or not any(item == "developer_instructions=''" for item in requested[1:])
        ):
            raise ValidationError("ARGUMENT_CASE_MISMATCH", case_location, "empty case lacks empty value")
        if case_id == "repeats" and (
            requested.count("--config") != 2
            or len(requested) != 4
            or any(
                not requested[index].startswith("developer_instructions=")
                for index in (1, 3)
            )
        ):
            raise ValidationError("ARGUMENT_CASE_MISMATCH", case_location, "repeat case lacks repetition")
        if case_id == "leading-dashes" and (
            requested[:1] != ["--config"]
            or not any(
                item == "developer_instructions='--literal-leading-dash'"
                for item in requested[1:]
            )
        ):
            raise ValidationError(
                "ARGUMENT_CASE_MISMATCH", case_location, "leading-dash case lacks its literal"
            )
        if case_id == "remote-baseline" and requested != ["--no-alt-screen"]:
            raise ValidationError(
                "ARGUMENT_CASE_MISMATCH", case_location, "Remote baseline is not an official flag"
            )
        if case_id == "reject-endpoint-conflict":
            if len(requested) != 2 or requested[0] != "--remote":
                raise ValidationError(
                    "ARGUMENT_CASE_MISMATCH", case_location, "endpoint conflict is not duplicate --remote"
                )
            _validate_loopback_endpoint(
                requested[1],
                scheme="ws",
                host="127.0.0.1",
                port=6553,
                location=f"{case_location}.requestedArgv[1]",
            )
        if case_id == "reject-working-directory-conflict" and requested != ["--cd", "."]:
            raise ValidationError(
                "ARGUMENT_CASE_MISMATCH", case_location, "working-directory conflict is not --cd"
            )
    if tuple(seen) != expected_ids or rejected_classes != {
        "endpoint",
        "release-binary",
        "working-directory",
    }:
        raise ValidationError(
            "ARGUMENT_CASE_MISMATCH",
            location,
            "compatible argument matrix does not cover the exact frozen cases",
        )
    return {key: tuple(items) for key, items in by_observation.items()}


def _validate_candidate_record_plans(
    value: Any,
    record_ids: Sequence[str],
    command_keys: set[str],
    compatible_case_groups: Mapping[int, tuple[str, ...]],
) -> None:
    if not isinstance(value, list):
        raise ValidationError(
            "TYPE_ARRAY_REQUIRED", "candidate.corpus.recordPlans", "value must be an array"
        )
    if len(value) != len(record_ids):
        raise ValidationError(
            "CORPUS_PLAN_MISMATCH",
            "candidate.corpus.recordPlans",
            "every frozen corpus record needs exactly one collection plan",
        )
    seen: set[str] = set()
    conditioned: set[tuple[str, str]] = set()
    for index, item in enumerate(value):
        location = f"candidate.corpus.recordPlans[{index}]"
        plan = _require_keys(
            item,
            required=("id", "owningTransport", "clauses", "observations"),
            location=location,
        )
        scenario_id = _require_id(plan["id"], f"{location}.id", exact=record_ids[index])
        if scenario_id in seen:
            raise ValidationError("DUPLICATE_SCENARIO", f"{location}.id", "record plan is repeated")
        seen.add(scenario_id)
        owner = _require_string(
            plan["owningTransport"], f"{location}.owningTransport", choices=TRANSPORTS
        )
        expected_owner = "stdio" if scenario_id in STDIO_OWNED_SCENARIOS else "websocket"
        if owner != expected_owner:
            raise ValidationError(
                "SCENARIO_OWNER_MISMATCH",
                f"{location}.owningTransport",
                "scenario owner differs from the frozen transport partition",
            )

        clauses_value = plan["clauses"]
        if not isinstance(clauses_value, list) or not clauses_value:
            raise ValidationError(
                "TYPE_ARRAY_REQUIRED", f"{location}.clauses", "clauses must be a nonempty array"
            )
        clause_ids: list[str] = []
        for clause_index, clause_value in enumerate(clauses_value):
            clause_location = f"{location}.clauses[{clause_index}]"
            clause = _require_keys(
                clause_value, required=("id", "conditioned"), location=clause_location
            )
            clause_id = _require_id(clause["id"], f"{clause_location}.id")
            if clause_id in clause_ids:
                raise ValidationError(
                    "DUPLICATE_CLAUSE", f"{clause_location}.id", "clause is repeated"
                )
            clause_ids.append(clause_id)
            is_conditioned = _require_bool(
                clause["conditioned"], f"{clause_location}.conditioned"
            )
            if is_conditioned:
                conditioned.add((scenario_id, clause_id))
        expected_clauses = (
            ["resume", "fork", "archive"]
            if scenario_id == "G1-CDX-004"
            else ["local-audio-file-input"]
            if scenario_id == "G1-CDX-018"
            else ["required"]
        )
        if clause_ids != expected_clauses:
            raise ValidationError(
                "CLAUSE_SET_MISMATCH",
                f"{location}.clauses",
                "scenario clauses differ from the frozen clause contract",
            )
        for clause_index, clause_id in enumerate(clause_ids):
            expected_conditioned = (scenario_id, clause_id) in CONDITIONED_CLAUSES
            if clauses_value[clause_index]["conditioned"] is not expected_conditioned:
                raise ValidationError(
                    "CLAUSE_CONDITION_MISMATCH",
                    f"{location}.clauses[{clause_index}].conditioned",
                    "conditioned clause differs from the frozen contract",
                )

        observations_value = plan["observations"]
        if not isinstance(observations_value, list) or not observations_value:
            raise ValidationError(
                "TYPE_ARRAY_REQUIRED",
                f"{location}.observations",
                "record plan needs at least one typed observation",
            )
        observed_transports: set[str] = set()
        planned_command_keys: list[str] = []
        for observation_index, observation_value in enumerate(observations_value):
            observation_location = f"{location}.observations[{observation_index}]"
            observation = _require_keys(
                observation_value,
                required=("kind", "transport", "commandKey"),
                optional=("argumentCaseIds",),
                location=observation_location,
            )
            _require_string(
                observation["kind"], f"{observation_location}.kind", choices=OBSERVATION_KINDS
            )
            observed_transports.add(
                _require_string(
                    observation["transport"],
                    f"{observation_location}.transport",
                    choices=OBSERVATION_TRANSPORTS,
                )
            )
            command_key = _require_string(
                observation["commandKey"], f"{observation_location}.commandKey"
            )
            if command_key not in command_keys:
                raise ValidationError(
                    "UNKNOWN_COMMAND_KEY",
                    f"{observation_location}.commandKey",
                    "record plan references an unfrozen command",
                )
            planned_command_keys.append(command_key)
            argument_case_ids = observation.get("argumentCaseIds")
            if scenario_id == "G1-CDX-025":
                if not isinstance(argument_case_ids, list):
                    raise ValidationError(
                        "ARGUMENT_CASE_MISMATCH",
                        f"{observation_location}.argumentCaseIds",
                        "every G1-CDX-025 observation needs its frozen argument cases",
                    )
                validated_case_ids = [
                    _require_id(item, f"{observation_location}.argumentCaseIds[{case_index}]")
                    for case_index, item in enumerate(argument_case_ids)
                ]
                if validated_case_ids != list(compatible_case_groups[observation_index]):
                    raise ValidationError(
                        "ARGUMENT_CASE_MISMATCH",
                        f"{observation_location}.argumentCaseIds",
                        "observation argument cases differ from the frozen typed matrix",
                    )
            elif argument_case_ids is not None:
                raise ValidationError(
                    "ARGUMENT_CASE_MISMATCH",
                    f"{observation_location}.argumentCaseIds",
                    "compatible argument cases are confined to G1-CDX-025",
                )
        if scenario_id in HYBRID_SCENARIOS and not {"stdio", "websocket"}.issubset(
            observed_transports
        ):
            raise ValidationError(
                "HYBRID_OBSERVATION_REQUIRED",
                f"{location}.observations",
                "hybrid record must bind both stdio and WebSocket observations",
            )
        special_commands = {
            "G1-CDX-001": ["version", "appServerHelp", "schema", "stdio"],
            "G1-CDX-022": ["headlessArgument", "headlessPromptFile", "headlessStdin"],
            "G1-CDX-030": ["schema", "stdio"],
            "G1-CDX-035": [
                "version",
                "appServerHelp",
                "schema",
                "stdio",
                "websocket",
                "remote",
            ],
        }
        if scenario_id in special_commands and planned_command_keys != special_commands[scenario_id]:
            raise ValidationError(
                "COMMAND_PLAN_MISMATCH",
                f"{location}.observations",
                "record command plan differs from the frozen special-case plan",
            )
    if seen != set(record_ids) or conditioned != CONDITIONED_CLAUSES:
        raise ValidationError(
            "CORPUS_PLAN_MISMATCH",
            "candidate.corpus.recordPlans",
            "record or conditioned-clause coverage is incomplete",
        )


def _validate_candidate_required_checks(
    value: Any, record_ids: Sequence[str]
) -> None:
    checks = _require_object(value, "candidate.corpus.requiredChecks")
    if set(checks) != set(record_ids):
        raise ValidationError(
            "SEMANTIC_CHECK_SET_MISMATCH",
            "candidate.corpus.requiredChecks",
            "semantic check map must cover the ordered frozen corpus exactly",
        )
    for scenario_id in record_ids:
        location = f"candidate.corpus.requiredChecks.{scenario_id}"
        scenario_checks = checks[scenario_id]
        if not isinstance(scenario_checks, list):
            raise ValidationError(
                "TYPE_ARRAY_REQUIRED", location, "semantic checks must be an array"
            )
        validated = [
            _require_id(item, f"{location}[{index}]")
            for index, item in enumerate(scenario_checks)
        ]
        if len(validated) != len(set(validated)):
            raise ValidationError(
                "DUPLICATE_CHECK", location, "semantic check is repeated"
            )
        if validated != list(SCENARIO_REQUIRED_CHECKS[scenario_id]):
            raise ValidationError(
                "SEMANTIC_CHECK_SET_MISMATCH",
                location,
                "candidate semantic checks differ from the corpus-specific invariant",
            )


def _load_candidate(path: Path) -> tuple[Mapping[str, Any], str]:
    payload = _require_keys(
        load_json(path, location="candidate"),
        required=(
            "schema",
            "candidateId",
            "product",
            "attestationTrust",
            "release",
            "upstreamSupport",
            "checksumManifest",
            "assets",
            "releasePairs",
            "corpus",
            "generatedSchema",
            "requiredCells",
            "interfaces",
            "requirements",
            "tests",
            "ownedPaths",
            "commands",
            "commandDigests",
            "commandResolution",
            "officialSources",
        ),
        location="candidate",
    )
    digest = sha256_bytes(canonical_bytes(payload))
    _require_digest(digest, "candidate.digest", exact=EXPECTED_CANDIDATE_DIGEST)
    _require_string(payload.get("schema"), "candidate.schema", exact=CANDIDATE_SCHEMA)

    product = _require_keys(
        payload.get("product"),
        required=("id", "repository"),
        location="candidate.product",
    )
    _require_string(product["id"], "candidate.product.id", exact="spacesuit")
    _require_string(
        product["repository"],
        "candidate.product.repository",
        exact="github.com/littleware/spacesuit",
    )
    trust = _require_keys(
        payload.get("attestationTrust"),
        required=("namespace", "principal", "publicKey", "fingerprint"),
        location="candidate.attestationTrust",
    )
    _require_string(
        trust["namespace"],
        "candidate.attestationTrust.namespace",
        exact=wp001_attest.ATTESTATION_NAMESPACE,
    )
    for field in ("principal", "publicKey", "fingerprint"):
        _require_string(trust[field], f"candidate.attestationTrust.{field}", max_length=512)
    try:
        actual_fingerprint = wp001_attest.ssh_public_key_fingerprint(trust["publicKey"])
    except wp001_attest.AttestationError as exc:
        raise ValidationError(
            "ATTESTATION_TRUST", "candidate.attestationTrust", str(exc)
        ) from exc
    if actual_fingerprint != trust["fingerprint"]:
        raise ValidationError(
            "ATTESTATION_TRUST",
            "candidate.attestationTrust.fingerprint",
            "pinned owner key and fingerprint differ",
        )

    release = _require_object(payload.get("release"), "candidate.release")
    _require_string(release.get("version"), "candidate.release.version", exact="0.147.0")
    _require_string(release.get("resolutionBasis"), "candidate.release.resolutionBasis", exact="exact")
    _require_string(release.get("source"), "candidate.release.source", exact="official")

    cells = payload.get("requiredCells")
    if not isinstance(cells, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", "candidate.requiredCells", "value must be an array")
    cell_ids = tuple(str(item.get("cellId")) for item in cells if isinstance(item, dict))
    if cell_ids != REQUIRED_CELL_IDS:
        raise ValidationError(
            "CELL_MATRIX_MISMATCH",
            "candidate.requiredCells",
            "required cell ordering or identity differs from the frozen matrix",
        )

    corpus = _require_keys(
        payload.get("corpus"),
        required=(
            "id",
            "version",
            "digest",
            "recordCount",
            "recordIds",
            "conditionedClauses",
            "compatibleArgumentCases",
            "requiredChecks",
            "recordPlans",
        ),
        location="candidate.corpus",
    )
    record_ids = corpus["recordIds"]
    if not isinstance(record_ids, list) or len(record_ids) != 35 or len(set(record_ids)) != 35:
        raise ValidationError(
            "CORPUS_MISMATCH", "candidate.corpus.recordIds", "corpus must contain 35 unique records"
        )
    _require_int(corpus["recordCount"], "candidate.corpus.recordCount", exact=35)
    conditioned_value = corpus["conditionedClauses"]
    if not isinstance(conditioned_value, list):
        raise ValidationError(
            "TYPE_ARRAY_REQUIRED", "candidate.corpus.conditionedClauses", "value must be an array"
        )
    conditioned: list[tuple[str, str]] = []
    for index, item in enumerate(conditioned_value):
        location = f"candidate.corpus.conditionedClauses[{index}]"
        clause = _require_keys(
            item, required=("recordId", "clauseId"), location=location
        )
        conditioned.append(
            (
                _require_id(clause["recordId"], f"{location}.recordId"),
                _require_id(clause["clauseId"], f"{location}.clauseId"),
            )
        )
    if conditioned != sorted(CONDITIONED_CLAUSES):
        raise ValidationError(
            "CONDITIONED_CLAUSE_MISMATCH",
            "candidate.corpus.conditionedClauses",
            "conditioned clause list differs from the frozen contract",
        )
    _validate_candidate_required_checks(corpus["requiredChecks"], record_ids)

    generated_schema = _require_keys(
        payload.get("generatedSchema"),
        required=("digest", "fileCount", "totalBytes", "experimental"),
        location="candidate.generatedSchema",
    )
    _require_digest(generated_schema["digest"], "candidate.generatedSchema.digest")
    _require_int(generated_schema["fileCount"], "candidate.generatedSchema.fileCount", minimum=1)
    _require_int(generated_schema["totalBytes"], "candidate.generatedSchema.totalBytes", minimum=1)
    _require_bool(
        generated_schema["experimental"], "candidate.generatedSchema.experimental", exact=False
    )

    commands = _require_object(payload.get("commands"), "candidate.commands")
    command_digests = _require_object(
        payload.get("commandDigests"), "candidate.commandDigests"
    )
    if set(commands) != set(command_digests):
        raise ValidationError(
            "COMMAND_MATRIX_MISMATCH",
            "candidate.commandDigests",
            "every frozen command must have exactly one digest",
        )
    expected_command_keys = {
        "version",
        "appServerHelp",
        "schema",
        "stdio",
        "websocket",
        "remote",
        "headlessArgument",
        "headlessPromptFile",
        "headlessStdin",
    }
    if set(commands) != expected_command_keys:
        raise ValidationError(
            "COMMAND_MATRIX_MISMATCH",
            "candidate.commands",
            "candidate command keys differ from the closed official command matrix",
        )
    for name, vector in commands.items():
        if not isinstance(vector, list) or not vector:
            raise ValidationError(
                "COMMAND_VECTOR", f"candidate.commands.{name}", "command must be a nonempty array"
            )
        for index, argument in enumerate(vector):
            _require_string(argument, f"candidate.commands.{name}[{index}]", max_length=512)
        _require_digest(
            command_digests[name],
            f"candidate.commandDigests.{name}",
            exact=sha256_bytes(canonical_bytes(vector)),
        )

    _validate_candidate_command_resolution(payload["commandResolution"], set(commands))
    allowed_placeholders = {
        "{codex}",
        "{environment-app-server-port}",
        "{host-raw-tunnel-port}",
        "{absolute-projected-secret-path}",
        "{projected-secret-environment-name}",
        "{prompt}",
        "{empty-schema-dir}",
    }
    for command_name, vector in commands.items():
        for index, argument in enumerate(vector):
            placeholders = set(re.findall(r"\{[^{}]*\}", argument))
            residual = argument
            for placeholder in placeholders:
                residual = residual.replace(placeholder, "")
            if not placeholders.issubset(allowed_placeholders) or "{" in residual or "}" in residual:
                raise ValidationError(
                    "UNRESOLVED_PLACEHOLDER",
                    f"candidate.commands.{command_name}[{index}]",
                    "command template uses an unknown untyped placeholder",
                )
    compatible_case_groups = _validate_candidate_compatible_argument_cases(
        corpus["compatibleArgumentCases"], set(commands)
    )
    _validate_candidate_record_plans(
        corpus["recordPlans"], record_ids, set(commands), compatible_case_groups
    )

    requirements = payload["requirements"]
    tests = payload["tests"]
    for value, location in (
        (requirements, "candidate.requirements"),
        (tests, "candidate.tests"),
    ):
        if not isinstance(value, list) or not value:
            raise ValidationError("TYPE_ARRAY_REQUIRED", location, "value must be a nonempty array")
        validated = [_require_id(item, f"{location}[{index}]") for index, item in enumerate(value)]
        if len(validated) != len(set(validated)):
            raise ValidationError("DUPLICATE_IDENTIFIER", location, "trace identifier is repeated")

    assets = _require_object(payload.get("assets"), "candidate.assets")
    for asset_name, asset_value in assets.items():
        asset = _require_object(asset_value, f"candidate.assets.{asset_name}")
        for field in ("digest", "binaryDigest", "packageManifestDigest"):
            _require_digest(asset.get(field), f"candidate.assets.{asset_name}.{field}")
        for field in ("size", "binarySize", "packageManifestSize"):
            _require_int(asset.get(field), f"candidate.assets.{asset_name}.{field}", minimum=1)
    return payload, digest


def _candidate_cell(candidate: Mapping[str, Any], cell_id: str) -> Mapping[str, Any]:
    for cell in candidate["requiredCells"]:
        if cell["cellId"] == cell_id:
            return cell
    raise ValidationError("UNKNOWN_CELL", "probe.cellId", "probe does not name a required cell")


def _candidate_pair(candidate: Mapping[str, Any], cell: Mapping[str, Any]) -> Mapping[str, Any]:
    return candidate["releasePairs"][cell["pairIndex"]]


def _candidate_asset(candidate: Mapping[str, Any], key: str) -> Mapping[str, Any]:
    return candidate["assets"][key]


def _candidate_record_plan(candidate: Mapping[str, Any], scenario_id: str) -> Mapping[str, Any]:
    for plan in candidate["corpus"]["recordPlans"]:
        if plan["id"] == scenario_id:
            return plan
    raise ValidationError(
        "UNKNOWN_SCENARIO", "scenario.id", "scenario has no frozen collection plan"
    )


def _require_source_revision(value: Any, location: str) -> str:
    revision = _require_string(value, location, max_length=40)
    if not SOURCE_REVISION_RE.fullmatch(revision):
        raise ValidationError(
            "INVALID_SOURCE_REVISION",
            location,
            "source revision must be one lowercase 40-character Git object identity",
        )
    return revision


def _validate_interval(value: Any, location: str) -> tuple[str, str, int]:
    interval = _require_keys(
        value,
        required=("startedAt", "endedAt", "durationMillis"),
        location=location,
    )
    started = _require_timestamp(interval["startedAt"], f"{location}.startedAt")
    ended = _require_timestamp(interval["endedAt"], f"{location}.endedAt")
    duration = _require_int(interval["durationMillis"], f"{location}.durationMillis", minimum=0)
    started_value = dt.datetime.strptime(started, "%Y-%m-%dT%H:%M:%SZ")
    ended_value = dt.datetime.strptime(ended, "%Y-%m-%dT%H:%M:%SZ")
    expected = int((ended_value - started_value).total_seconds() * 1000)
    if expected < 0 or duration != expected:
        raise ValidationError(
            "INTERVAL_MISMATCH",
            location,
            "canonical start, end, and duration do not describe one interval",
        )
    return started, ended, duration


def _require_interval_within(
    inner: Mapping[str, Any],
    outer: Mapping[str, Any],
    location: str,
) -> None:
    inner_started = dt.datetime.strptime(str(inner["startedAt"]), "%Y-%m-%dT%H:%M:%SZ")
    inner_ended = dt.datetime.strptime(str(inner["endedAt"]), "%Y-%m-%dT%H:%M:%SZ")
    outer_started = dt.datetime.strptime(str(outer["startedAt"]), "%Y-%m-%dT%H:%M:%SZ")
    outer_ended = dt.datetime.strptime(str(outer["endedAt"]), "%Y-%m-%dT%H:%M:%SZ")
    if inner_started < outer_started or inner_ended > outer_ended:
        raise ValidationError(
            "INTERVAL_MISMATCH",
            location,
            "child evidence interval falls outside its signed collection interval",
        )


def _validate_trace(value: Any, candidate: Mapping[str, Any], location: str) -> None:
    trace = _require_keys(
        value, required=("testcaseIds", "requirementIds"), location=location
    )
    expected_tests = candidate["tests"]
    expected_requirements = candidate["requirements"]
    if trace["testcaseIds"] != expected_tests or trace["requirementIds"] != expected_requirements:
        raise ValidationError(
            "TRACE_MISMATCH", location, "trace IDs differ from the frozen package contract"
        )
    for field in ("testcaseIds", "requirementIds"):
        values = trace[field]
        if not isinstance(values, list):
            raise ValidationError(
                "TYPE_ARRAY_REQUIRED", f"{location}.{field}", "trace IDs must be an array"
            )
        for index, item in enumerate(values):
            _require_id(item, f"{location}.{field}[{index}]")


def _validate_redaction(value: Any, location: str) -> None:
    redaction = _require_keys(
        value,
        required=(
            "verdict",
            "scannerVersion",
            "bytesScanned",
            "matchCount",
            "rawProtocolPersisted",
            "secretValuePersisted",
            "userContentPersisted",
            "hostPrivatePathPersisted",
        ),
        location=location,
    )
    _require_string(redaction["verdict"], f"{location}.verdict", exact="passed")
    _require_string(redaction["scannerVersion"], f"{location}.scannerVersion", max_length=64)
    _require_int(redaction["bytesScanned"], f"{location}.bytesScanned", minimum=1)
    _require_int(redaction["matchCount"], f"{location}.matchCount", exact=0)
    for field in (
        "rawProtocolPersisted",
        "secretValuePersisted",
        "userContentPersisted",
        "hostPrivatePathPersisted",
    ):
        _require_bool(redaction[field], f"{location}.{field}", exact=False)


def _validate_corpus_key(value: Any, candidate: Mapping[str, Any], location: str) -> None:
    obj = _require_keys(
        value,
        required=("id", "version", "digest"),
        location=location,
    )
    corpus = candidate["corpus"]
    _require_string(obj["id"], f"{location}.id", exact=corpus["id"])
    _require_string(obj["version"], f"{location}.version", exact=corpus["version"])
    _require_digest(obj["digest"], f"{location}.digest", exact=corpus["digest"])


def _validate_pair_asset(
    value: Any,
    expected: Mapping[str, Any],
    location: str,
    *,
    passed: bool,
) -> set[str]:
    obj = _require_keys(
        value,
        required=(
            "assetId",
            "digest",
            "size",
            "binaryDigest",
            "binarySize",
            "packageManifestDigest",
            "packageManifestSize",
            "verified",
            "evidence",
        ),
        location=location,
    )
    _require_int(obj["assetId"], f"{location}.assetId", exact=expected["assetId"])
    _require_digest(obj["digest"], f"{location}.digest", exact=expected["digest"])
    _require_int(obj["size"], f"{location}.size", exact=expected["size"])
    _require_digest(
        obj["binaryDigest"], f"{location}.binaryDigest", exact=expected["binaryDigest"]
    )
    _require_int(
        obj["binarySize"], f"{location}.binarySize", exact=expected["binarySize"]
    )
    _require_digest(
        obj["packageManifestDigest"],
        f"{location}.packageManifestDigest",
        exact=expected["packageManifestDigest"],
    )
    _require_int(
        obj["packageManifestSize"],
        f"{location}.packageManifestSize",
        exact=expected["packageManifestSize"],
    )
    _require_bool(obj["verified"], f"{location}.verified", exact=True if passed else None)
    evidence = _validate_path_list(obj["evidence"], f"{location}.evidence", nonempty=passed)
    return set(evidence)


def _validate_pair(
    value: Any,
    candidate: Mapping[str, Any],
    cell: Mapping[str, Any],
    *,
    passed: bool,
) -> set[str]:
    obj = _require_keys(
        value,
        required=("key", "nativeAsset", "environmentAsset"),
        location="probe.pair",
    )
    expected_pair = _candidate_pair(candidate, cell)
    key = _require_keys(
        obj["key"],
        required=("release", "nativePlatform", "environmentPlatform", "architecture"),
        location="probe.pair.key",
    )
    for field, expected in expected_pair["pairKey"].items():
        _require_string(key[field], f"probe.pair.key.{field}", exact=expected)
    refs = set()
    refs |= _validate_pair_asset(
        obj["nativeAsset"],
        _candidate_asset(candidate, expected_pair["nativeAsset"]),
        "probe.pair.nativeAsset",
        passed=passed,
    )
    refs |= _validate_pair_asset(
        obj["environmentAsset"],
        _candidate_asset(candidate, expected_pair["environmentAsset"]),
        "probe.pair.environmentAsset",
        passed=passed,
    )
    return refs


def _validate_path_list(value: Any, location: str, *, nonempty: bool) -> list[str]:
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", location, "value must be an array")
    if nonempty and not value:
        raise ValidationError("EMPTY_EVIDENCE", location, "passed evidence must name a receipt")
    result = [_require_relative_path(item, f"{location}[{index}]") for index, item in enumerate(value)]
    portable_identities = {item.casefold() for item in result}
    if len(result) != len(set(result)) or len(result) != len(portable_identities):
        raise ValidationError("DUPLICATE_PATH", location, "evidence path is repeated")
    return result


def _validate_implementation(
    value: Any, *, expected_name: str, location: str
) -> Mapping[str, Any]:
    obj = _require_keys(
        value,
        required=(
            "name",
            "version",
            "processLocation",
            "executableDigest",
            "executableSize",
            "buildDigest",
        ),
        location=location,
    )
    _require_string(obj["name"], f"{location}.name", exact=expected_name)
    _require_string(obj["version"], f"{location}.version", max_length=64)
    _require_string(
        obj["processLocation"], f"{location}.processLocation", exact="trusted-host"
    )
    _require_digest(obj["executableDigest"], f"{location}.executableDigest")
    _require_int(obj["executableSize"], f"{location}.executableSize", minimum=1)
    _require_digest(obj["buildDigest"], f"{location}.buildDigest")
    return obj


def _validate_probe_implementation(value: Any) -> Mapping[str, Any]:
    return _validate_implementation(
        value, expected_name="wp001-codex-probe", location="probe.probeImplementation"
    )


def _validate_collector(
    value: Any, location: str = "probe.collector"
) -> Mapping[str, Any]:
    return _validate_implementation(
        value, expected_name="wp001-cell-collector", location=location
    )


def _validate_host_runtime(
    host_value: Any,
    runtime_value: Any,
    cell: Mapping[str, Any],
    *,
    passed: bool,
    evidence_kind: str,
) -> None:
    host = _require_keys(
        host_value,
        required=(
            "os",
            "osVersion",
            "osEdition",
            "osBuild",
            "architecture",
            "hardware",
            "invocation",
            "realHardware",
        ),
        location="probe.host",
    )
    expected_host = cell["host"]
    for field in ("os", "architecture", "invocation"):
        _require_string(host[field], f"probe.host.{field}", exact=expected_host[field])
    _require_string(host["osVersion"], "probe.host.osVersion", max_length=256)
    _require_string(host["osEdition"], "probe.host.osEdition", max_length=256)
    _require_string(host["osBuild"], "probe.host.osBuild", max_length=256)
    _require_string(host["hardware"], "probe.host.hardware", max_length=256)
    _require_bool(
        host["realHardware"],
        "probe.host.realHardware",
        exact=True if passed and evidence_kind == "real" else None,
    )

    runtime = _require_keys(
        runtime_value,
        required=(
            "provider",
            "productVersion",
            "engineApiVersion",
            "context",
            "backendConfigurationDigest",
            "environmentOs",
            "environmentArchitecture",
            "emulated",
        ),
        location="probe.runtime",
    )
    _require_string(runtime["provider"], "probe.runtime.provider", exact=cell["runtime"])
    _require_string(runtime["productVersion"], "probe.runtime.productVersion", max_length=256)
    _require_string(runtime["engineApiVersion"], "probe.runtime.engineApiVersion", max_length=64)
    _require_string(runtime["context"], "probe.runtime.context", max_length=256)
    _require_digest(
        runtime["backendConfigurationDigest"], "probe.runtime.backendConfigurationDigest"
    )
    _require_string(
        runtime["environmentOs"],
        "probe.runtime.environmentOs",
        exact=cell["environment"]["os"],
    )
    _require_string(
        runtime["environmentArchitecture"],
        "probe.runtime.environmentArchitecture",
        exact=cell["environment"]["architecture"],
    )
    _require_bool(
        runtime["emulated"],
        "probe.runtime.emulated",
        exact=False if passed else None,
    )


def _validate_matrix_facts(
    value: Any,
    candidate: Mapping[str, Any],
    cell: Mapping[str, Any],
    probe_implementation: Mapping[str, Any],
    collector: Mapping[str, Any],
    *,
    passed: bool,
    evidence_kind: str,
) -> str:
    location = "probe.matrixFacts"
    facts = _require_keys(
        value,
        required=(
            "schema",
            "sourceRevision",
            "trace",
            "timeline",
            "host",
            "runtime",
            "environmentImage",
            "api",
            "tools",
            "enforcement",
            "resolvedPlanFingerprint",
            "publicContentManifestFingerprint",
            "redaction",
        ),
        location=location,
    )
    _require_string(facts["schema"], f"{location}.schema", exact=MATRIX_FACTS_SCHEMA)
    _require_source_revision(facts["sourceRevision"], f"{location}.sourceRevision")
    _validate_trace(facts["trace"], candidate, f"{location}.trace")
    _validate_interval(facts["timeline"], f"{location}.timeline")
    _validate_host_runtime(
        facts["host"],
        facts["runtime"],
        cell,
        passed=passed,
        evidence_kind=evidence_kind,
    )

    image = _require_keys(
        facts["environmentImage"],
        required=("digest", "configurationDigest", "manifestDigest", "os", "architecture"),
        location=f"{location}.environmentImage",
    )
    for field in ("digest", "configurationDigest", "manifestDigest"):
        _require_digest(image[field], f"{location}.environmentImage.{field}")
    _require_string(image["os"], f"{location}.environmentImage.os", exact=cell["environment"]["os"])
    _require_string(
        image["architecture"],
        f"{location}.environmentImage.architecture",
        exact=cell["environment"]["architecture"],
    )

    api = _require_keys(
        facts["api"],
        required=(
            "appServerVersion",
            "appServerProtocolVersion",
            "generatedSchemaDigest",
            "generatedSchemaFileCount",
            "generatedSchemaBytes",
            "engineApiVersion",
        ),
        location=f"{location}.api",
    )
    schema = candidate["generatedSchema"]
    _require_string(api["appServerVersion"], f"{location}.api.appServerVersion", exact="0.147.0")
    _require_string(
        api["appServerProtocolVersion"],
        f"{location}.api.appServerProtocolVersion",
        exact="2.0.0",
    )
    _require_digest(
        api["generatedSchemaDigest"],
        f"{location}.api.generatedSchemaDigest",
        exact=schema["digest"],
    )
    _require_int(
        api["generatedSchemaFileCount"],
        f"{location}.api.generatedSchemaFileCount",
        exact=schema["fileCount"],
    )
    _require_int(
        api["generatedSchemaBytes"],
        f"{location}.api.generatedSchemaBytes",
        exact=schema["totalBytes"],
    )
    _require_string(
        api["engineApiVersion"],
        f"{location}.api.engineApiVersion",
        exact=facts["runtime"]["engineApiVersion"],
    )

    tools_value = facts["tools"]
    if not isinstance(tools_value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", f"{location}.tools", "value must be an array")
    pair = _candidate_pair(candidate, cell)
    native_asset = _candidate_asset(candidate, pair["nativeAsset"])
    environment_asset = _candidate_asset(candidate, pair["environmentAsset"])
    expected_tools: Mapping[str, tuple[str, str, str, int]] = {
        "official-native-codex": (
            "0.147.0",
            "trusted-host",
            native_asset["binaryDigest"],
            native_asset["binarySize"],
        ),
        "official-environment-codex": (
            "0.147.0",
            "primary-environment",
            environment_asset["binaryDigest"],
            environment_asset["binarySize"],
        ),
        "wp001-codex-probe": (
            probe_implementation["version"],
            "trusted-host",
            probe_implementation["executableDigest"],
            probe_implementation["executableSize"],
        ),
        "wp001-cell-collector": (
            collector["version"],
            "trusted-host",
            collector["executableDigest"],
            collector["executableSize"],
        ),
    }
    seen_tools: set[str] = set()
    for index, tool_value in enumerate(tools_value):
        tool_location = f"{location}.tools[{index}]"
        tool = _require_keys(
            tool_value,
            required=("name", "version", "processLocation", "executableDigest", "executableSize"),
            location=tool_location,
        )
        name = _require_id(tool["name"], f"{tool_location}.name")
        if name in seen_tools:
            raise ValidationError("DUPLICATE_TOOL", f"{tool_location}.name", "tool is repeated")
        seen_tools.add(name)
        if name not in expected_tools:
            raise ValidationError("UNKNOWN_TOOL", f"{tool_location}.name", "tool is outside the core matrix")
        version, process_location, digest, size = expected_tools[name]
        _require_string(tool["version"], f"{tool_location}.version", exact=version)
        _require_string(
            tool["processLocation"], f"{tool_location}.processLocation", exact=process_location
        )
        _require_digest(tool["executableDigest"], f"{tool_location}.executableDigest", exact=digest)
        _require_int(tool["executableSize"], f"{tool_location}.executableSize", exact=size)
    if seen_tools != set(expected_tools):
        raise ValidationError(
            "TOOL_INVENTORY_MISMATCH", f"{location}.tools", "core tool inventory is incomplete"
        )

    enforcement = _require_keys(
        facts["enforcement"],
        required=(
            "capabilityReportDigest",
            "namespaceIdentityDigest",
            "admissionIdentityDigest",
            "kernelPolicyReceiptDigest",
            "helperRemoved",
            "primaryEnvironmentContainerCount",
            "persistentControlPlaneContainerCount",
        ),
        location=f"{location}.enforcement",
    )
    for field in (
        "capabilityReportDigest",
        "namespaceIdentityDigest",
        "admissionIdentityDigest",
        "kernelPolicyReceiptDigest",
    ):
        _require_digest(enforcement[field], f"{location}.enforcement.{field}")
    _require_bool(enforcement["helperRemoved"], f"{location}.enforcement.helperRemoved", exact=True)
    _require_int(
        enforcement["primaryEnvironmentContainerCount"],
        f"{location}.enforcement.primaryEnvironmentContainerCount",
        exact=1,
    )
    _require_int(
        enforcement["persistentControlPlaneContainerCount"],
        f"{location}.enforcement.persistentControlPlaneContainerCount",
        exact=0,
    )
    _require_digest(facts["resolvedPlanFingerprint"], f"{location}.resolvedPlanFingerprint")
    _require_digest(
        facts["publicContentManifestFingerprint"],
        f"{location}.publicContentManifestFingerprint",
    )
    _validate_redaction(facts["redaction"], f"{location}.redaction")
    return sha256_bytes(canonical_bytes(facts))


def _validate_app_server(
    value: Any,
    candidate: Mapping[str, Any],
    cell: Mapping[str, Any],
    *,
    passed: bool,
) -> set[str]:
    if value is None:
        if passed:
            raise ValidationError("MISSING_APP_SERVER", "probe.appServer", "passed probe needs app-server evidence")
        return set()
    obj = _require_keys(
        value,
        required=(
            "version",
            "processLocation",
            "instanceCount",
            "instanceIdentityDigest",
            "processGeneration",
            "executableDigest",
            "executableSize",
            "generatedSchemaDigest",
            "generatedSchemaManifest",
            "generatedSchemaFileCount",
            "generatedSchemaBytes",
            "experimentalSchema",
            "maturity",
            "websocketSupport",
        ),
        location="probe.appServer",
    )
    _require_string(obj["version"], "probe.appServer.version", exact="0.147.0")
    _require_string(
        obj["processLocation"],
        "probe.appServer.processLocation",
        exact="primary-environment",
    )
    _require_int(obj["instanceCount"], "probe.appServer.instanceCount", exact=1)
    _require_digest(obj["instanceIdentityDigest"], "probe.appServer.instanceIdentityDigest")
    _require_int(obj["processGeneration"], "probe.appServer.processGeneration", minimum=1)
    pair = _candidate_pair(candidate, cell)
    environment_asset = _candidate_asset(candidate, pair["environmentAsset"])
    _require_digest(
        obj["executableDigest"],
        "probe.appServer.executableDigest",
        exact=environment_asset["binaryDigest"],
    )
    _require_int(
        obj["executableSize"],
        "probe.appServer.executableSize",
        exact=environment_asset["binarySize"],
    )
    schema = candidate["generatedSchema"]
    _require_digest(
        obj["generatedSchemaDigest"],
        "probe.appServer.generatedSchemaDigest",
        exact=schema["digest"],
    )
    schema_path = _require_relative_path(
        obj["generatedSchemaManifest"], "probe.appServer.generatedSchemaManifest"
    )
    _require_bool(obj["experimentalSchema"], "probe.appServer.experimentalSchema", exact=False)
    _require_int(
        obj["generatedSchemaFileCount"],
        "probe.appServer.generatedSchemaFileCount",
        exact=schema["fileCount"],
    )
    _require_int(
        obj["generatedSchemaBytes"],
        "probe.appServer.generatedSchemaBytes",
        exact=schema["totalBytes"],
    )
    _require_string(obj["maturity"], "probe.appServer.maturity", exact="experimental")
    _require_string(
        obj["websocketSupport"],
        "probe.appServer.websocketSupport",
        exact="unsupported-for-production",
    )
    return {schema_path}


def _validate_clients(
    native_value: Any,
    rust_value: Any,
    candidate: Mapping[str, Any],
    cell: Mapping[str, Any],
    probe_implementation: Mapping[str, Any],
    transport: str,
    *,
    passed: bool,
) -> None:
    if native_value is None or rust_value is None:
        if passed:
            raise ValidationError("MISSING_CLIENT", "probe", "passed probe needs both client identities")
        return
    native = _require_keys(
        native_value,
        required=(
            "version",
            "implementation",
            "processLocation",
            "executableDigest",
            "executableSize",
            "commandVector",
            "commandDigest",
            "executed",
        ),
        location="probe.nativeClient",
    )
    _require_string(native["version"], "probe.nativeClient.version", exact="0.147.0")
    _require_string(
        native["implementation"],
        "probe.nativeClient.implementation",
        exact="official-codex-cli",
    )
    _require_string(
        native["processLocation"],
        "probe.nativeClient.processLocation",
        exact="trusted-host",
    )
    pair = _candidate_pair(candidate, cell)
    native_asset = _candidate_asset(candidate, pair["nativeAsset"])
    _require_digest(
        native["executableDigest"],
        "probe.nativeClient.executableDigest",
        exact=native_asset["binaryDigest"],
    )
    _require_int(
        native["executableSize"],
        "probe.nativeClient.executableSize",
        exact=native_asset["binarySize"],
    )
    if native["commandVector"] != candidate["commands"]["remote"]:
        raise ValidationError(
            "COMMAND_VECTOR",
            "probe.nativeClient.commandVector",
            "native client command differs from the frozen remote command",
        )
    _require_digest(
        native["commandDigest"],
        "probe.nativeClient.commandDigest",
        exact=candidate["commandDigests"]["remote"],
    )
    _require_bool(
        native["executed"],
        "probe.nativeClient.executed",
        exact=transport == "websocket",
    )

    rust = _require_keys(
        rust_value,
        required=(
            "implementation",
            "processLocation",
            "executableDigest",
            "buildDigest",
            "commandVector",
            "commandDigest",
            "generatedTypes",
            "pythonSdk",
            "typescriptSdk",
            "protocolProxy",
            "rawFramePersistence",
        ),
        location="probe.rustClient",
    )
    _require_string(
        rust["implementation"],
        "probe.rustClient.implementation",
        exact="native-rust-direct",
    )
    _require_string(
        rust["processLocation"], "probe.rustClient.processLocation", exact="trusted-host"
    )
    _require_digest(
        rust["executableDigest"],
        "probe.rustClient.executableDigest",
        exact=probe_implementation["executableDigest"],
    )
    if rust["commandVector"] != candidate["commands"][transport]:
        raise ValidationError(
            "COMMAND_VECTOR",
            "probe.rustClient.commandVector",
            "Rust client command differs from the frozen transport command",
        )
    _require_digest(
        rust["commandDigest"],
        "probe.rustClient.commandDigest",
        exact=candidate["commandDigests"][transport],
    )
    _require_digest(
        rust["buildDigest"],
        "probe.rustClient.buildDigest",
        exact=probe_implementation["buildDigest"],
    )
    _require_bool(rust["generatedTypes"], "probe.rustClient.generatedTypes", exact=True)
    _require_bool(rust["pythonSdk"], "probe.rustClient.pythonSdk", exact=False)
    _require_bool(rust["typescriptSdk"], "probe.rustClient.typescriptSdk", exact=False)
    _require_bool(rust["protocolProxy"], "probe.rustClient.protocolProxy", exact=False)
    _require_bool(
        rust["rawFramePersistence"], "probe.rustClient.rawFramePersistence", exact=False
    )


def _validate_transport(
    value: Any, candidate: Mapping[str, Any], *, passed: bool
) -> tuple[str, str]:
    obj = _require_keys(
        value,
        required=(
            "kind",
            "endpoint",
            "port",
            "environmentAppServerEndpoint",
            "environmentAppServerPort",
            "portReservation",
            "listenerCount",
            "authenticated",
            "hostLoopbackIpv4",
            "hostLoopbackIpv6",
            "wildcardReachable",
            "lanReachable",
            "rawTunnel",
            "remoteTui",
            "sameThreadContinuity",
            "threadIdentityDigest",
        ),
        location="probe.transport",
    )
    kind = _require_string(obj["kind"], "probe.transport.kind", choices=TRANSPORTS)
    thread_digest = _require_digest(obj["threadIdentityDigest"], "probe.transport.threadIdentityDigest")
    endpoint_contracts = candidate["commandResolution"]["endpoints"]
    if kind == "stdio":
        if any(
            obj[field] is not None
            for field in (
                "endpoint",
                "port",
                "environmentAppServerEndpoint",
                "environmentAppServerPort",
                "portReservation",
            )
        ):
            raise ValidationError(
                "TRANSPORT_ENDPOINT",
                "probe.transport",
                "stdio transport cannot declare a network endpoint",
            )
        expected = {
            "listenerCount": 0,
            "authenticated": False,
            "hostLoopbackIpv4": False,
            "hostLoopbackIpv6": False,
            "wildcardReachable": False,
            "lanReachable": False,
            "rawTunnel": False,
            "remoteTui": False,
            "sameThreadContinuity": True,
        }
    else:
        host_contract = endpoint_contracts["hostRawTunnel"]
        environment_contract = endpoint_contracts["environmentAppServer"]
        host_port = _require_int(
            obj["port"],
            "probe.transport.port",
            minimum=host_contract["minimumPort"],
            maximum=host_contract["maximumPort"],
        )
        _validate_loopback_endpoint(
            obj["endpoint"],
            scheme=host_contract["scheme"],
            host=host_contract["host"],
            port=host_port,
            location="probe.transport.endpoint",
        )
        environment_port = _require_int(
            obj["environmentAppServerPort"],
            "probe.transport.environmentAppServerPort",
            minimum=environment_contract["minimumPort"],
            maximum=environment_contract["maximumPort"],
        )
        _validate_loopback_endpoint(
            obj["environmentAppServerEndpoint"],
            scheme=environment_contract["scheme"],
            host=environment_contract["host"],
            port=environment_port,
            location="probe.transport.environmentAppServerEndpoint",
        )
        if host_port == environment_port:
            raise ValidationError(
                "TRANSPORT_ENDPOINT",
                "probe.transport",
                "environment app-server and host raw-tunnel endpoints need distinct reserved ports",
            )
        _require_string(
            obj["portReservation"],
            "probe.transport.portReservation",
            exact="os-reserved",
        )
        expected = {
            "listenerCount": 1,
            "authenticated": True,
            "hostLoopbackIpv4": True,
            "hostLoopbackIpv6": True,
            "wildcardReachable": False,
            "lanReachable": False,
            "rawTunnel": True,
            "remoteTui": True,
            "sameThreadContinuity": True,
        }
    _require_int(
        obj["listenerCount"],
        "probe.transport.listenerCount",
        exact=expected["listenerCount"] if passed else None,
        minimum=0,
    )
    for field in (
        "authenticated",
        "hostLoopbackIpv4",
        "hostLoopbackIpv6",
        "wildcardReachable",
        "lanReachable",
        "rawTunnel",
        "remoteTui",
        "sameThreadContinuity",
    ):
        _require_bool(
            obj[field],
            f"probe.transport.{field}",
            exact=expected[field] if passed else None,
        )
    return kind, thread_digest


def _validate_clause_results(
    value: Any,
    plan: Mapping[str, Any],
    scenario_id: str,
    scenario_status: str,
    location: str,
) -> list[Mapping[str, Any]]:
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", location, "clauses must be an array")
    planned = plan["clauses"]
    if len(value) != len(planned):
        raise ValidationError(
            "CLAUSE_SET_MISMATCH", location, "scenario clause count differs from its frozen plan"
        )
    results: list[Mapping[str, Any]] = []
    seen: set[str] = set()
    for index, (item, planned_clause) in enumerate(zip(value, planned, strict=True)):
        clause_location = f"{location}[{index}]"
        clause = _require_keys(
            item,
            required=("id", "status", "disposition", "emulated"),
            location=clause_location,
        )
        clause_id = _require_id(
            clause["id"], f"{clause_location}.id", exact=planned_clause["id"]
        )
        if clause_id in seen:
            raise ValidationError("DUPLICATE_CLAUSE", f"{clause_location}.id", "clause is repeated")
        seen.add(clause_id)
        status_value = _require_string(
            clause["status"], f"{clause_location}.status", choices=STATUSES
        )
        disposition = _require_string(
            clause["disposition"],
            f"{clause_location}.disposition",
            choices=("exercised", "not-exposed"),
        )
        _require_bool(clause["emulated"], f"{clause_location}.emulated", exact=False)
        conditioned = bool(planned_clause["conditioned"])
        if disposition == "not-exposed" and (
            not conditioned
            or (scenario_id, clause_id) not in CONDITIONED_CLAUSES
            or status_value != "passed"
        ):
            raise ValidationError(
                "INVALID_NOT_EXPOSED",
                f"{clause_location}.disposition",
                "not-exposed is allowed only for its exact conditioned clause with a pass verdict",
            )
        if not conditioned and disposition != "exercised":
            raise ValidationError(
                "INVALID_NOT_EXPOSED",
                f"{clause_location}.disposition",
                "unconditional work must be exercised",
            )
        results.append(clause)
    clause_status = _status_precedence(str(item["status"]) for item in results)
    if clause_status != scenario_status:
        raise ValidationError(
            "STATUS_CONTRADICTION",
            location,
            "scenario status must equal the precedence-derived clause status",
        )
    return results


def _validate_scenarios(
    value: Any,
    candidate: Mapping[str, Any],
    transport: str,
    *,
    probe_status: str,
) -> tuple[list[Mapping[str, Any]], set[str]]:
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", "probe.scenarioResults", "value must be an array")
    if probe_status == "passed" and not value:
        raise ValidationError(
            "EMPTY_SCENARIOS", "probe.scenarioResults", "passed transport must cover scenarios"
        )
    allowed_ids = set(candidate["corpus"]["recordIds"])
    seen: set[str] = set()
    refs: set[str] = set()
    results: list[Mapping[str, Any]] = []
    for index, item in enumerate(value):
        location = f"probe.scenarioResults[{index}]"
        obj = _require_keys(
            item,
            required=("id", "status", "owningTransport", "clauses", "evidence"),
            location=location,
        )
        scenario_id = _require_id(obj["id"], f"{location}.id")
        if scenario_id not in allowed_ids:
            raise ValidationError("UNKNOWN_SCENARIO", f"{location}.id", "scenario is outside the corpus")
        if scenario_id in seen:
            raise ValidationError("DUPLICATE_SCENARIO", f"{location}.id", "scenario is repeated")
        seen.add(scenario_id)
        plan = _candidate_record_plan(candidate, scenario_id)
        status_value = _require_string(obj["status"], f"{location}.status", choices=STATUSES)
        owner = _require_string(
            obj["owningTransport"], f"{location}.owningTransport", choices=TRANSPORTS
        )
        if owner != plan["owningTransport"] or owner != transport:
            raise ValidationError(
                "SCENARIO_OWNER_MISMATCH",
                f"{location}.owningTransport",
                "scenario appears outside its frozen owning transport",
            )
        _validate_clause_results(
            obj["clauses"], plan, scenario_id, status_value, f"{location}.clauses"
        )
        evidence = _validate_path_list(
            obj["evidence"], f"{location}.evidence", nonempty=status_value == "passed"
        )
        refs.update(evidence)
        results.append(obj)
    return results, refs


def _validate_soak(value: Any, *, transport: str, passed: bool) -> set[str]:
    if value is None:
        if passed and transport == "websocket":
            raise ValidationError("MISSING_SOAK", "probe.soak", "passed WebSocket probe needs soak evidence")
        return set()
    if transport != "websocket":
        raise ValidationError("SOAK_TRANSPORT", "probe.soak", "interactive soak belongs to WebSocket")
    obj = _require_keys(
        value,
        required=(
            "durationSeconds",
            "outputBytes",
            "deterministicIndexed",
            "ordered",
            "duplicateCount",
            "detachReconnect",
            "sameThread",
            "interruptResponsive",
            "terminalRestored",
            "controllerPeakBytes",
            "controllerLimitBytes",
            "retainedPeakBytes",
            "retainedLimitBytes",
            "evidence",
        ),
        location="probe.soak",
    )
    duration = _require_int(obj["durationSeconds"], "probe.soak.durationSeconds", minimum=0)
    output_bytes = _require_int(obj["outputBytes"], "probe.soak.outputBytes", minimum=0)
    duplicate_count = _require_int(obj["duplicateCount"], "probe.soak.duplicateCount", minimum=0)
    controller_peak = _require_int(
        obj["controllerPeakBytes"], "probe.soak.controllerPeakBytes", minimum=0
    )
    controller_limit = _require_int(
        obj["controllerLimitBytes"], "probe.soak.controllerLimitBytes", minimum=1
    )
    retained_peak = _require_int(
        obj["retainedPeakBytes"], "probe.soak.retainedPeakBytes", minimum=0
    )
    retained_limit = _require_int(
        obj["retainedLimitBytes"], "probe.soak.retainedLimitBytes", minimum=1
    )
    for field in (
        "deterministicIndexed",
        "ordered",
        "detachReconnect",
        "sameThread",
        "interruptResponsive",
        "terminalRestored",
    ):
        _require_bool(obj[field], f"probe.soak.{field}", exact=True if passed else None)
    if passed and (
        duration < MIN_SOAK_SECONDS
        or output_bytes < MIN_SOAK_OUTPUT_BYTES
        or duplicate_count != 0
        or controller_peak > controller_limit
        or retained_peak > retained_limit
    ):
        raise ValidationError(
            "SOAK_THRESHOLD",
            "probe.soak",
            "passed soak does not satisfy duration, output, ordering, or declared bounds",
        )
    return set(_validate_path_list(obj["evidence"], "probe.soak.evidence", nonempty=passed))


def _validate_findings(value: Any, *, probe_status: str) -> list[Mapping[str, Any]]:
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", "probe.findings", "value must be an array")
    if probe_status != "passed" and not value:
        raise ValidationError("MISSING_FINDING", "probe.findings", "non-passing probe needs a finding")
    results: list[Mapping[str, Any]] = []
    for index, item in enumerate(value):
        location = f"probe.findings[{index}]"
        obj = _require_keys(
            item,
            required=("code", "status", "message"),
            location=location,
        )
        _require_id(obj["code"], f"{location}.code")
        _require_string(obj["status"], f"{location}.status", choices=STATUSES - {"passed"})
        _require_string(obj["message"], f"{location}.message", max_length=1024)
        results.append(obj)
    return results


def _resolve_evidence_path(probe_path: Path, relative: str, location: str) -> Path:
    root = probe_path.parent.absolute()
    candidate = root.joinpath(*PurePosixPath(relative).parts)
    _reject_link_chain(candidate, location)
    if not _inside(candidate, root):
        raise ValidationError("PATH_ESCAPE", location, "evidence path escapes its probe package")
    _require_regular_without_links(candidate, location)
    return candidate


def _validate_evidence_files(
    value: Any,
    probe_path: Path,
    referenced: set[str],
) -> tuple[
    list[Mapping[str, Any]],
    list[tuple[str, str, int]],
    tuple[EvidenceArtifact, ...],
]:
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", "probe.evidenceFiles", "value must be an array")
    declared: set[str] = set()
    declared_portable: set[str] = set()
    entries: list[Mapping[str, Any]] = []
    identities: list[tuple[str, str, int]] = []
    artifacts: list[EvidenceArtifact] = []
    total_size = 0
    for index, item in enumerate(value):
        location = f"probe.evidenceFiles[{index}]"
        obj = _require_keys(
            item,
            required=("path", "size", "digest", "mediaType"),
            location=location,
        )
        relative = _require_relative_path(obj["path"], f"{location}.path")
        portable_identity = relative.casefold()
        if relative in declared or portable_identity in declared_portable:
            raise ValidationError("DUPLICATE_PATH", f"{location}.path", "evidence file is repeated")
        declared.add(relative)
        declared_portable.add(portable_identity)
        expected_size = _require_int(
            obj["size"],
            f"{location}.size",
            minimum=0,
            maximum=MAX_EVIDENCE_FILE_BYTES,
        )
        expected_digest = _require_digest(obj["digest"], f"{location}.digest")
        media_type = _require_string(
            obj["mediaType"],
            f"{location}.mediaType",
            choices=("application/json",),
        )
        actual_path = _resolve_evidence_path(probe_path, relative, f"{location}.path")
        actual_digest, actual_size, content = sha256_file(actual_path)
        if actual_size != expected_size or actual_digest != expected_digest:
            raise ValidationError(
                "EVIDENCE_DIGEST_MISMATCH",
                location,
                "evidence bytes do not match their declared identity",
            )
        total_size += actual_size
        if total_size > MAX_EVIDENCE_PACKAGE_BYTES:
            raise ValidationError(
                "EVIDENCE_PACKAGE_TOO_LARGE",
                "probe.evidenceFiles",
                "evidence package exceeds the 256 MiB bound",
            )
        _scan_secret_bytes(content, location)
        try:
            text = content.decode("utf-8")
        except UnicodeError as exc:
            raise ValidationError(
                "EVIDENCE_ENCODING", location, "JSON evidence must be UTF-8"
            ) from exc
        try:
            parsed = json.loads(
                text,
                object_pairs_hook=_reject_duplicate_keys,
                parse_constant=_reject_json_constant,
            )
        except (ValueError, json.JSONDecodeError) as exc:
            raise ValidationError(
                "INVALID_EVIDENCE_JSON", location, "JSON evidence is not strict JSON"
            ) from exc
        canonical_bytes(parsed)
        _scan_secret_keys(parsed, location)
        entries.append(obj)
        identities.append((relative, actual_digest, actual_size))
        artifacts.append(
            EvidenceArtifact(
                relative,
                actual_digest,
                actual_size,
                media_type,
                content,
                parsed,
            )
        )
    if declared != referenced:
        raise ValidationError(
            "EVIDENCE_INVENTORY_MISMATCH",
            "probe.evidenceFiles",
            "declared and referenced evidence paths must match exactly",
        )
    return entries, sorted(identities), tuple(artifacts)


def _one_receipt_path(value: Any, location: str) -> str:
    paths = _validate_path_list(value, location, nonempty=True)
    if len(paths) != 1:
        raise ValidationError(
            "RECEIPT_CARDINALITY", location, "each evidence claim needs exactly one dedicated receipt"
        )
    return paths[0]


def _receipt(
    artifacts: Mapping[str, EvidenceArtifact], path: str, schema: str, location: str
) -> Mapping[str, Any]:
    artifact = artifacts.get(path)
    if artifact is None or artifact.parsed_json is None:
        raise ValidationError("RECEIPT_MISSING", location, "typed receipt is unavailable")
    receipt = _require_object(artifact.parsed_json, location)
    _require_string(receipt.get("schema"), f"{location}.schema", exact=schema)
    return receipt


def _validate_receipt_context(
    receipt: Mapping[str, Any],
    *,
    schema: str,
    candidate_digest: str,
    cell_id: str,
    transport: str,
    collection_session_id: str,
    probe_ids: set[str],
    location: str,
) -> str:
    _require_string(receipt["schema"], f"{location}.schema", exact=schema)
    _require_digest(
        receipt["candidateDigest"], f"{location}.candidateDigest", exact=candidate_digest
    )
    _require_id(receipt["cellId"], f"{location}.cellId", exact=cell_id)
    _require_string(receipt["transport"], f"{location}.transport", exact=transport)
    _require_id(
        receipt["collectionSessionId"],
        f"{location}.collectionSessionId",
        exact=collection_session_id,
    )
    probe_id = _require_probe_id(receipt["probeId"], f"{location}.probeId")
    if probe_id not in probe_ids:
        raise ValidationError(
            "RECEIPT_PROBE", f"{location}.probeId", "receipt names an unreferenced probe"
        )
    _require_bool(
        receipt["rawProtocolPersisted"], f"{location}.rawProtocolPersisted", exact=False
    )
    _require_bool(
        receipt["secretValuePersisted"], f"{location}.secretValuePersisted", exact=False
    )
    return probe_id


def _argument_case_by_id(candidate: Mapping[str, Any], case_id: str) -> Mapping[str, Any]:
    for case in candidate["corpus"]["compatibleArgumentCases"]:
        if case["id"] == case_id:
            return case
    raise ValidationError(
        "ARGUMENT_CASE_MISMATCH", "scenario.argumentCases", "argument case is not frozen"
    )


def _forwarded_command(
    resolved_base: Sequence[str], command_key: str, requested: Sequence[str]
) -> list[str]:
    if command_key == "headlessArgument":
        return [*resolved_base[:2], *requested, *resolved_base[2:]]
    if command_key == "remote":
        return [resolved_base[0], *requested, *resolved_base[1:]]
    raise ValidationError(
        "ARGUMENT_CASE_MISMATCH",
        "scenario.argumentCases.commandKey",
        "compatible cases target only documented headless or Remote command surfaces",
    )


def _resolve_command_template(
    candidate: Mapping[str, Any],
    cell: Mapping[str, Any],
    payload: Mapping[str, Any],
    key: str,
    executable_value: Any,
    location: str,
) -> tuple[list[str], Mapping[str, Any]]:
    executable = _require_keys(
        executable_value,
        required=("path", "digest", "size", "processLocation"),
        location=f"{location}.executable",
    )
    resolution = candidate["commandResolution"]
    surface = resolution["executionSurfaces"][key]
    _require_string(
        executable["processLocation"],
        f"{location}.executable.processLocation",
        exact=surface,
    )
    pair = _candidate_pair(candidate, cell)
    asset_key = pair["nativeAsset"] if surface == "trusted-host" else pair["environmentAsset"]
    asset = _candidate_asset(candidate, asset_key)
    if surface == "trusted-host":
        executable_path = _require_native_executable_path(
            executable["path"], cell["host"]["os"], f"{location}.executable.path"
        )
    else:
        executable_path = _require_absolute_posix_path(
            executable["path"], f"{location}.executable.path"
        )
    _require_digest(
        executable["digest"],
        f"{location}.executable.digest",
        exact=asset["binaryDigest"],
    )
    _require_int(
        executable["size"], f"{location}.executable.size", exact=asset["binarySize"]
    )

    transport = payload["transport"]
    replacements = {
        "{codex}": executable_path,
        "{environment-app-server-port}": (
            str(transport["environmentAppServerPort"])
            if transport["environmentAppServerPort"] is not None
            else ""
        ),
        "{host-raw-tunnel-port}": str(transport["port"]) if transport["port"] is not None else "",
        "{absolute-projected-secret-path}": resolution["projectedSecretPath"],
        "{projected-secret-environment-name}": resolution["projectedSecretEnvironmentName"],
        "{prompt}": resolution["promptFixture"],
        "{empty-schema-dir}": resolution["emptySchemaDirectory"],
    }
    resolved: list[str] = []
    for index, template_argument in enumerate(candidate["commands"][key]):
        argument = str(template_argument)
        for placeholder, replacement in replacements.items():
            argument = argument.replace(placeholder, replacement)
        if "{" in argument or "}" in argument:
            raise ValidationError(
                "UNRESOLVED_PLACEHOLDER",
                f"{location}.templateArgv[{index}]",
                "command template contains an unknown or unresolved placeholder",
            )
        resolved.append(argument)
    if not resolved or resolved[0] != executable_path:
        raise ValidationError(
            "EXECUTABLE_BINDING_MISMATCH",
            f"{location}.executedArgv[0]",
            "resolved command does not begin with the measured executable",
        )

    endpoint_contracts = resolution["endpoints"]
    if key == "websocket":
        endpoint = transport["environmentAppServerEndpoint"]
        port = transport["environmentAppServerPort"]
        contract = endpoint_contracts["environmentAppServer"]
        _validate_loopback_endpoint(
            resolved[3],
            scheme=contract["scheme"],
            host=contract["host"],
            port=port,
            location=f"{location}.executedArgv[3]",
        )
        if resolved[3] != endpoint:
            raise ValidationError(
                "TRANSPORT_ENDPOINT", f"{location}.executedArgv[3]", "app-server argv endpoint differs"
            )
    elif key == "remote":
        endpoint = transport["endpoint"]
        port = transport["port"]
        contract = endpoint_contracts["hostRawTunnel"]
        _validate_loopback_endpoint(
            resolved[2],
            scheme=contract["scheme"],
            host=contract["host"],
            port=port,
            location=f"{location}.executedArgv[2]",
        )
        if resolved[2] != endpoint:
            raise ValidationError(
                "TRANSPORT_ENDPOINT", f"{location}.executedArgv[2]", "Remote argv endpoint differs"
            )
    return resolved, executable


def _validate_command_binding(
    value: Any,
    candidate: Mapping[str, Any],
    cell: Mapping[str, Any],
    scenario_id: str,
    observation_index: int,
    planned: Mapping[str, Any],
    payload: Mapping[str, Any],
    location: str,
) -> None:
    command = _require_keys(
        value,
        required=(
            "key",
            "templateArgv",
            "templateDigest",
            "executedArgv",
            "executedDigest",
            "argumentPolicy",
            "argumentCaseIds",
            "executable",
        ),
        location=location,
    )
    key = _require_string(command["key"], f"{location}.key", exact=planned["commandKey"])
    expected_vector = candidate["commands"][key]
    if command["templateArgv"] != expected_vector:
        raise ValidationError(
            "COMMAND_VECTOR", f"{location}.templateArgv", "command template differs from the frozen vector"
        )
    _require_digest(
        command["templateDigest"],
        f"{location}.templateDigest",
        exact=candidate["commandDigests"][key],
    )
    resolved_base, _executable = _resolve_command_template(
        candidate, cell, payload, key, command["executable"], location
    )
    executed = _require_argv(
        command["executedArgv"],
        f"{location}.executedArgv",
        nonempty=True,
        reject_placeholders=True,
    )
    _require_digest(
        command["executedDigest"],
        f"{location}.executedDigest",
        exact=sha256_bytes(canonical_bytes(executed)),
    )
    policy = _require_string(
        command["argumentPolicy"],
        f"{location}.argumentPolicy",
        choices=("exact-template", "compatible-extension"),
    )
    argument_case_ids = command["argumentCaseIds"]
    if not isinstance(argument_case_ids, list):
        raise ValidationError(
            "TYPE_ARRAY_REQUIRED", f"{location}.argumentCaseIds", "argument case IDs must be an array"
        )
    validated_case_ids = [
        _require_id(item, f"{location}.argumentCaseIds[{index}]")
        for index, item in enumerate(argument_case_ids)
    ]
    if scenario_id == "G1-CDX-025":
        if policy != "compatible-extension" or validated_case_ids != planned["argumentCaseIds"]:
            raise ValidationError(
                "COMMAND_POLICY",
                f"{location}.argumentPolicy",
                "G1-CDX-025 must exercise its exact frozen compatible argument cases",
            )
        forwarded_cases = [
            _argument_case_by_id(candidate, case_id)
            for case_id in validated_case_ids
            if _argument_case_by_id(candidate, case_id)["disposition"] == "forwarded"
        ]
        if not forwarded_cases:
            raise ValidationError(
                "ARGUMENT_CASE_MISMATCH", f"{location}.argumentCaseIds", "observation has no exercise case"
            )
        expected_executed = _forwarded_command(
            resolved_base, key, forwarded_cases[0]["requestedArgv"]
        )
    else:
        if policy != "exact-template" or validated_case_ids:
            raise ValidationError(
                "COMMAND_POLICY",
                f"{location}.argumentPolicy",
                "ordinary observations require exact typed template resolution with no argument cases",
            )
        expected_executed = resolved_base
    if executed != expected_executed:
        raise ValidationError(
            "COMMAND_VECTOR",
            f"{location}.executedArgv",
            "executed argv differs from the typed resolved command and frozen case binding",
        )


def _validate_argument_case_results(
    value: Any,
    *,
    candidate: Mapping[str, Any],
    cell: Mapping[str, Any],
    scenario_id: str,
    observations: Sequence[Mapping[str, Any]],
    payload: Mapping[str, Any],
    location: str,
) -> None:
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", location, "argument cases must be an array")
    planned_cases = (
        candidate["corpus"]["compatibleArgumentCases"]
        if scenario_id == "G1-CDX-025"
        else []
    )
    if len(value) != len(planned_cases):
        raise ValidationError(
            "ARGUMENT_CASE_MISMATCH", location, "receipt argument cases differ from the frozen matrix"
        )
    for index, (case_value, planned) in enumerate(zip(value, planned_cases, strict=True)):
        case_location = f"{location}[{index}]"
        case = _require_keys(
            case_value,
            required=(
                "id",
                "commandKey",
                "disposition",
                "decisionLayer",
                "conflictClass",
                "requestedArgv",
                "requestedDigest",
                "requestedExecutable",
                "forwardedArgv",
                "forwardedDigest",
                "executedArgv",
                "executedDigest",
                "stableError",
                "beforeExecution",
                "processSpawnCount",
                "authProjectionCount",
            ),
            location=case_location,
        )
        for field in ("id", "commandKey", "disposition", "decisionLayer"):
            _require_string(case[field], f"{case_location}.{field}", exact=planned[field])
        if case["conflictClass"] != planned["conflictClass"]:
            raise ValidationError(
                "ARGUMENT_CASE_MISMATCH", f"{case_location}.conflictClass", "conflict class differs"
            )
        requested = _require_argv(
            case["requestedArgv"], f"{case_location}.requestedArgv", nonempty=False
        )
        if requested != planned["requestedArgv"]:
            raise ValidationError(
                "ARGUMENT_CASE_MISMATCH", f"{case_location}.requestedArgv", "requested argv differs"
            )
        _require_digest(
            case["requestedDigest"],
            f"{case_location}.requestedDigest",
            exact=sha256_bytes(canonical_bytes(requested)),
        )
        requested_executable = case["requestedExecutable"]
        planned_executable = planned["requestedExecutable"]
        if planned_executable is None:
            if requested_executable is not None:
                raise ValidationError(
                    "ARGUMENT_CASE_MISMATCH",
                    f"{case_location}.requestedExecutable",
                    "this argument case cannot override the executable identity",
                )
        else:
            validated_executable = _validate_requested_executable_identity(
                requested_executable,
                f"{case_location}.requestedExecutable",
            )
            if validated_executable != planned_executable:
                raise ValidationError(
                    "ARGUMENT_CASE_MISMATCH",
                    f"{case_location}.requestedExecutable",
                    "requested executable override differs from the frozen launch input",
                )
        forwarded = _require_argv(
            case["forwardedArgv"], f"{case_location}.forwardedArgv", nonempty=False
        )
        executed = _require_argv(
            case["executedArgv"],
            f"{case_location}.executedArgv",
            nonempty=False,
            reject_placeholders=True,
        )
        for field, argv in (("forwardedDigest", forwarded), ("executedDigest", executed)):
            _require_digest(
                case[field],
                f"{case_location}.{field}",
                exact=sha256_bytes(canonical_bytes(argv)),
            )
        if planned["disposition"] == "forwarded":
            observation = observations[planned["observationIndex"]]
            resolved_base, _ = _resolve_command_template(
                candidate,
                cell,
                payload,
                planned["commandKey"],
                observation["command"]["executable"],
                case_location,
            )
            expected_executed = _forwarded_command(
                resolved_base, planned["commandKey"], requested
            )
            if forwarded != requested or executed != expected_executed:
                raise ValidationError(
                    "ARGUMENT_FORWARDING_MISMATCH",
                    case_location,
                    "compatible argv was not forwarded byte-for-byte into the resolved command",
                )
            if case["stableError"] is not None:
                raise ValidationError(
                    "ARGUMENT_CASE_MISMATCH", f"{case_location}.stableError", "forwarded case has error"
                )
            _require_bool(
                case["beforeExecution"], f"{case_location}.beforeExecution", exact=False
            )
            _require_int(
                case["processSpawnCount"],
                f"{case_location}.processSpawnCount",
                exact=1,
            )
            _require_int(
                case["authProjectionCount"],
                f"{case_location}.authProjectionCount",
                exact=1,
            )
        else:
            if forwarded or executed:
                raise ValidationError(
                    "ARGUMENT_REJECTION_MISMATCH",
                    case_location,
                    "protected conflict was forwarded or executed",
                )
            _require_id(
                case["stableError"],
                f"{case_location}.stableError",
                exact=planned["stableError"],
            )
            _require_bool(
                case["beforeExecution"], f"{case_location}.beforeExecution", exact=True
            )
            _require_int(
                case["processSpawnCount"],
                f"{case_location}.processSpawnCount",
                exact=0,
            )
            _require_int(
                case["authProjectionCount"],
                f"{case_location}.authProjectionCount",
                exact=0,
            )


def _expected_scenario_checks(
    candidate: Mapping[str, Any],
    scenario_id: str,
    clauses: Sequence[Mapping[str, Any]],
) -> tuple[str, ...]:
    expected = list(candidate["corpus"]["requiredChecks"][scenario_id])
    dispositions = {str(item["id"]): str(item["disposition"]) for item in clauses}
    if scenario_id == "G1-CDX-004":
        expected.append(
            "archive-preserved"
            if dispositions["archive"] == "exercised"
            else "archive-not-exposed-no-emulation"
        )
    elif scenario_id == "G1-CDX-018":
        expected.append(
            "audio-input-exercised"
            if dispositions["local-audio-file-input"] == "exercised"
            else "audio-not-exposed-no-emulation"
        )
    return tuple(expected)


def _validate_scenario_observations(
    value: Any,
    *,
    candidate: Mapping[str, Any],
    cell: Mapping[str, Any],
    scenario_id: str,
    scenario_status: str,
    clauses: Sequence[Mapping[str, Any]],
    plan: Mapping[str, Any],
    payload: Mapping[str, Any],
    collector: Mapping[str, Any],
    environment_identity_digest: str,
    scenario_timeline: Mapping[str, Any],
    location: str,
) -> None:
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", location, "observations must be an array")
    planned = plan["observations"]
    if len(value) != len(planned):
        raise ValidationError(
            "OBSERVATION_PLAN_MISMATCH",
            location,
            "observation count differs from the frozen record plan",
        )
    observation_ids: set[str] = set()
    check_ids: set[str] = set()
    check_sequence: list[str] = []
    for index, (item, planned_observation) in enumerate(zip(value, planned, strict=True)):
        observation_location = f"{location}[{index}]"
        observation = _require_keys(
            item,
            required=(
                "id",
                "kind",
                "transport",
                "command",
                "timeline",
                "checks",
                "identities",
                "metrics",
                "redaction",
            ),
            location=observation_location,
        )
        observation_id = _require_id(observation["id"], f"{observation_location}.id")
        if observation_id in observation_ids:
            raise ValidationError(
                "DUPLICATE_OBSERVATION", f"{observation_location}.id", "observation is repeated"
            )
        observation_ids.add(observation_id)
        _require_string(
            observation["kind"],
            f"{observation_location}.kind",
            exact=planned_observation["kind"],
        )
        _require_string(
            observation["transport"],
            f"{observation_location}.transport",
            exact=planned_observation["transport"],
        )
        _validate_command_binding(
            observation["command"],
            candidate,
            cell,
            scenario_id,
            index,
            planned_observation,
            payload,
            f"{observation_location}.command",
        )
        _validate_interval(observation["timeline"], f"{observation_location}.timeline")
        _require_interval_within(
            observation["timeline"],
            scenario_timeline,
            f"{observation_location}.timeline",
        )

        checks = observation["checks"]
        if not isinstance(checks, list):
            raise ValidationError(
                "TYPE_ARRAY_REQUIRED", f"{observation_location}.checks", "checks must be an array"
            )
        for check_index, check_value in enumerate(checks):
            check_location = f"{observation_location}.checks[{check_index}]"
            check = _require_keys(
                check_value, required=("id", "status", "observed"), location=check_location
            )
            check_id = _require_id(check["id"], f"{check_location}.id")
            if check_id in check_ids:
                raise ValidationError(
                    "DUPLICATE_CHECK", f"{check_location}.id", "semantic check is repeated"
                )
            check_ids.add(check_id)
            check_sequence.append(check_id)
            check_status = _require_string(
                check["status"], f"{check_location}.status", choices=STATUSES
            )
            observed = _require_bool(check["observed"], f"{check_location}.observed")
            if scenario_status == "passed" and (check_status != "passed" or not observed):
                raise ValidationError(
                    "SEMANTIC_CHECK_FAILED",
                    check_location,
                    "passed scenario contains an unproved semantic check",
                )

        identities = _require_keys(
            observation["identities"],
            required=(
                "probeId",
                "probeDigest",
                "collectionSessionId",
                "appServerInstanceDigest",
                "processGeneration",
                "threadIdentityDigest",
                "environmentIdentityDigest",
                "collectorExecutableDigest",
            ),
            location=f"{observation_location}.identities",
        )
        reference_transport = str(observation["transport"])
        if reference_transport in {"host", "headless"}:
            reference_transport = str(payload["transport"]["kind"])
        matching_references = [
            reference
            for reference in payload["probeReferences"]
            if reference["transport"] == reference_transport
        ]
        if len(matching_references) != 1:
            raise ValidationError(
                "OBSERVATION_PROBE_REFERENCE",
                f"{observation_location}.identities",
                "each observation must bind exactly one signed probe for its execution surface",
            )
        reference = matching_references[0]
        observation_probe_id = _require_probe_id(
            identities["probeId"],
            f"{observation_location}.identities.probeId",
        )
        if observation_probe_id != reference["probeId"]:
            raise ValidationError(
                "OBSERVATION_PROBE_REFERENCE",
                f"{observation_location}.identities.probeId",
                "observation probe differs from its signed transport reference",
            )
        _require_digest(
            identities["probeDigest"],
            f"{observation_location}.identities.probeDigest",
            exact=reference["probeDigest"],
        )
        _require_id(
            identities["collectionSessionId"],
            f"{observation_location}.identities.collectionSessionId",
            exact=payload["collectionSessionId"],
        )
        _require_digest(
            identities["appServerInstanceDigest"],
            f"{observation_location}.identities.appServerInstanceDigest",
            exact=payload["appServer"]["instanceIdentityDigest"],
        )
        _require_int(
            identities["processGeneration"],
            f"{observation_location}.identities.processGeneration",
            exact=payload["appServer"]["processGeneration"],
        )
        _require_digest(
            identities["threadIdentityDigest"],
            f"{observation_location}.identities.threadIdentityDigest",
            exact=payload["transport"]["threadIdentityDigest"],
        )
        _require_digest(
            identities["environmentIdentityDigest"],
            f"{observation_location}.identities.environmentIdentityDigest",
            exact=environment_identity_digest,
        )
        _require_digest(
            identities["collectorExecutableDigest"],
            f"{observation_location}.identities.collectorExecutableDigest",
            exact=collector["executableDigest"],
        )

        metrics = _require_keys(
            observation["metrics"],
            required=("eventCount", "byteCount", "duplicateCount", "unexpectedErrorCount"),
            location=f"{observation_location}.metrics",
        )
        minimum_observed = 1 if scenario_status == "passed" else 0
        _require_int(
            metrics["eventCount"],
            f"{observation_location}.metrics.eventCount",
            minimum=minimum_observed,
        )
        _require_int(
            metrics["byteCount"],
            f"{observation_location}.metrics.byteCount",
            minimum=minimum_observed,
        )
        _require_int(
            metrics["duplicateCount"],
            f"{observation_location}.metrics.duplicateCount",
            exact=0 if scenario_status == "passed" else None,
            minimum=0,
        )
        _require_int(
            metrics["unexpectedErrorCount"],
            f"{observation_location}.metrics.unexpectedErrorCount",
            exact=0 if scenario_status == "passed" else None,
            minimum=0,
        )
        _validate_redaction(observation["redaction"], f"{observation_location}.redaction")

    if check_sequence != list(
        _expected_scenario_checks(candidate, scenario_id, clauses)
    ):
        raise ValidationError(
            "SEMANTIC_CHECK_SET_MISMATCH",
            location,
            "reviewable semantic checks differ from the frozen scenario contract",
        )


def _validate_runtime_placement_receipt(
    receipt: Mapping[str, Any],
    *,
    candidate: Mapping[str, Any],
    candidate_digest: str,
    cell: Mapping[str, Any],
    cell_id: str,
    transport: str,
    collection_session_id: str,
    probe_ids: set[str],
    payload: Mapping[str, Any],
    collector: Mapping[str, Any],
    probe_implementation: Mapping[str, Any],
    matrix_facts_digest: str,
    location: str,
) -> str:
    receipt = _require_keys(
        receipt,
        required=(
            "schema",
            "candidateDigest",
            "cellId",
            "transport",
            "collectionSessionId",
            "probeId",
            "matrixFactsDigest",
            "collector",
            "rustClient",
            "primaryEnvironment",
            "processes",
            "topology",
            "verified",
            "redaction",
            "rawProtocolPersisted",
            "secretValuePersisted",
        ),
        location=location,
    )
    _validate_receipt_context(
        receipt,
        schema=RUNTIME_PLACEMENT_RECEIPT_SCHEMA,
        candidate_digest=candidate_digest,
        cell_id=cell_id,
        transport=transport,
        collection_session_id=collection_session_id,
        probe_ids=probe_ids,
        location=location,
    )
    _require_digest(
        receipt["matrixFactsDigest"],
        f"{location}.matrixFactsDigest",
        exact=matrix_facts_digest,
    )
    receipt_collector = _validate_implementation(
        receipt["collector"], expected_name="wp001-cell-collector", location=f"{location}.collector"
    )
    if receipt_collector != collector:
        raise ValidationError(
            "COLLECTOR_IDENTITY_MISMATCH",
            f"{location}.collector",
            "placement collector differs from the signed cell collector",
        )
    rust = _require_keys(
        receipt["rustClient"],
        required=("processLocation", "executableDigest", "executableSize", "buildDigest"),
        location=f"{location}.rustClient",
    )
    _require_string(
        rust["processLocation"], f"{location}.rustClient.processLocation", exact="trusted-host"
    )
    _require_digest(
        rust["executableDigest"],
        f"{location}.rustClient.executableDigest",
        exact=probe_implementation["executableDigest"],
    )
    _require_int(
        rust["executableSize"],
        f"{location}.rustClient.executableSize",
        exact=probe_implementation["executableSize"],
    )
    _require_digest(
        rust["buildDigest"],
        f"{location}.rustClient.buildDigest",
        exact=probe_implementation["buildDigest"],
    )

    primary = _require_keys(
        receipt["primaryEnvironment"],
        required=(
            "processLocation",
            "imageDigest",
            "containerIdentityDigest",
            "namespaceIdentityDigest",
            "cgroupIdentityDigest",
            "mountIdentityDigest",
        ),
        location=f"{location}.primaryEnvironment",
    )
    _require_string(
        primary["processLocation"],
        f"{location}.primaryEnvironment.processLocation",
        exact="primary-environment",
    )
    _require_digest(
        primary["imageDigest"],
        f"{location}.primaryEnvironment.imageDigest",
        exact=payload["matrixFacts"]["environmentImage"]["digest"],
    )
    for field in (
        "containerIdentityDigest",
        "cgroupIdentityDigest",
        "mountIdentityDigest",
    ):
        _require_digest(primary[field], f"{location}.primaryEnvironment.{field}")
    _require_digest(
        primary["namespaceIdentityDigest"],
        f"{location}.primaryEnvironment.namespaceIdentityDigest",
        exact=payload["matrixFacts"]["enforcement"]["namespaceIdentityDigest"],
    )

    processes = receipt["processes"]
    if not isinstance(processes, list) or not processes:
        raise ValidationError(
            "TYPE_ARRAY_REQUIRED", f"{location}.processes", "placement needs observed processes"
        )
    pair = _candidate_pair(candidate, cell)
    environment_asset = _candidate_asset(candidate, pair["environmentAsset"])
    required_roles = {"app-server", "codex-runtime", "model-generated-tool"}
    seen_roles: set[str] = set()
    for index, process_value in enumerate(processes):
        process_location = f"{location}.processes[{index}]"
        process = _require_keys(
            process_value,
            required=(
                "role",
                "processLocation",
                "executableDigest",
                "processIdentityDigest",
                "processGeneration",
            ),
            location=process_location,
        )
        role = _require_string(
            process["role"], f"{process_location}.role", choices=required_roles
        )
        if role in seen_roles:
            raise ValidationError(
                "DUPLICATE_PROCESS_ROLE", f"{process_location}.role", "process role is repeated"
            )
        seen_roles.add(role)
        _require_string(
            process["processLocation"],
            f"{process_location}.processLocation",
            exact="primary-environment",
        )
        executable_digest = _require_digest(
            process["executableDigest"], f"{process_location}.executableDigest"
        )
        if role in {"app-server", "codex-runtime"} and executable_digest != environment_asset[
            "binaryDigest"
        ]:
            raise ValidationError(
                "RUNTIME_ARTIFACT_MISMATCH",
                f"{process_location}.executableDigest",
                "official environment process differs from the frozen runtime artifact",
            )
        if executable_digest in {
            collector["executableDigest"],
            probe_implementation["executableDigest"],
        }:
            raise ValidationError(
                "PROCESS_IDENTITY_COLLISION",
                f"{process_location}.executableDigest",
                "one executable identity is asserted in both host and environment locations",
            )
        _require_digest(process["processIdentityDigest"], f"{process_location}.processIdentityDigest")
        generation = _require_int(
            process["processGeneration"], f"{process_location}.processGeneration", minimum=1
        )
        if role == "app-server" and generation != payload["appServer"]["processGeneration"]:
            raise ValidationError(
                "PROCESS_GENERATION_MISMATCH",
                f"{process_location}.processGeneration",
                "app-server generation differs from the cell evidence",
            )
    if seen_roles != required_roles:
        raise ValidationError(
            "PROCESS_INVENTORY_MISMATCH",
            f"{location}.processes",
            "placement process inventory is incomplete",
        )

    topology = _require_keys(
        receipt["topology"],
        required=(
            "primaryEnvironmentContainerCount",
            "appServerCount",
            "persistentSidecarCount",
            "environmentSpacesuitDriverCount",
            "hostCodexRuntimeCount",
            "hostAgentToolCount",
        ),
        location=f"{location}.topology",
    )
    for field, exact in (
        ("primaryEnvironmentContainerCount", 1),
        ("appServerCount", 1),
        ("persistentSidecarCount", 0),
        ("environmentSpacesuitDriverCount", 0),
        ("hostCodexRuntimeCount", 0),
        ("hostAgentToolCount", 0),
    ):
        _require_int(topology[field], f"{location}.topology.{field}", exact=exact)
    _require_bool(receipt["verified"], f"{location}.verified", exact=True)
    _validate_redaction(receipt["redaction"], f"{location}.redaction")
    return str(primary["containerIdentityDigest"])


def _validate_typed_receipts(
    payload: Mapping[str, Any],
    candidate: Mapping[str, Any],
    candidate_digest: str,
    cell: Mapping[str, Any],
    transport: str,
    artifacts_value: Sequence[EvidenceArtifact],
) -> None:
    artifacts = {artifact.relative_path: artifact for artifact in artifacts_value}
    session_id = str(payload["collectionSessionId"])
    cell_id = str(payload["cellId"])
    probe_ids = {str(reference["probeId"]) for reference in payload["probeReferences"]}
    probe_implementation = payload["probeImplementation"]
    collector = payload["collector"]
    matrix_facts_digest = sha256_bytes(canonical_bytes(payload["matrixFacts"]))
    used: set[str] = set()

    pair = _candidate_pair(candidate, cell)
    for role, field, asset_key in (
        ("native", "nativeAsset", pair["nativeAsset"]),
        ("environment", "environmentAsset", pair["environmentAsset"]),
    ):
        path = _one_receipt_path(
            payload["pair"][field]["evidence"], f"cellEvidence.pair.{field}.evidence"
        )
        if path in used:
            raise ValidationError(
                "RECEIPT_REUSE", f"cellEvidence.pair.{field}.evidence", "receipt is reused"
            )
        used.add(path)
        location = f"receipt.{field}"
        receipt = _receipt(artifacts, path, ASSET_RECEIPT_SCHEMA, location)
        receipt = _require_keys(
            receipt,
            required=(
                "schema",
                "candidateDigest",
                "cellId",
                "transport",
                "collectionSessionId",
                "probeId",
                "role",
                "assetId",
                "archiveDigest",
                "archiveSize",
                "binaryDigest",
                "binarySize",
                "packageManifestDigest",
                "packageManifestSize",
                "verified",
                "rawProtocolPersisted",
                "secretValuePersisted",
            ),
            location=location,
        )
        _validate_receipt_context(
            receipt,
            schema=ASSET_RECEIPT_SCHEMA,
            candidate_digest=candidate_digest,
            cell_id=cell_id,
            transport=transport,
            collection_session_id=session_id,
            probe_ids=probe_ids,
            location=location,
        )
        expected = _candidate_asset(candidate, asset_key)
        _require_string(receipt["role"], f"{location}.role", exact=role)
        _require_int(receipt["assetId"], f"{location}.assetId", exact=expected["assetId"])
        _require_digest(
            receipt["archiveDigest"], f"{location}.archiveDigest", exact=expected["digest"]
        )
        _require_int(
            receipt["archiveSize"], f"{location}.archiveSize", exact=expected["size"]
        )
        _require_digest(
            receipt["binaryDigest"],
            f"{location}.binaryDigest",
            exact=expected["binaryDigest"],
        )
        _require_int(
            receipt["binarySize"], f"{location}.binarySize", exact=expected["binarySize"]
        )
        _require_digest(
            receipt["packageManifestDigest"],
            f"{location}.packageManifestDigest",
            exact=expected["packageManifestDigest"],
        )
        _require_int(
            receipt["packageManifestSize"],
            f"{location}.packageManifestSize",
            exact=expected["packageManifestSize"],
        )
        _require_bool(receipt["verified"], f"{location}.verified", exact=True)

    schema_path = str(payload["appServer"]["generatedSchemaManifest"])
    if schema_path in used:
        raise ValidationError("RECEIPT_REUSE", "cellEvidence.appServer", "receipt is reused")
    used.add(schema_path)
    schema_receipt = _receipt(
        artifacts, schema_path, SCHEMA_RECEIPT_SCHEMA, "receipt.generatedSchema"
    )
    schema_receipt = _require_keys(
        schema_receipt,
        required=(
            "schema",
            "candidateDigest",
            "cellId",
            "transport",
            "collectionSessionId",
            "probeId",
            "appServerInstanceDigest",
            "digest",
            "fileCount",
            "totalBytes",
            "experimental",
            "rawProtocolPersisted",
            "secretValuePersisted",
        ),
        location="receipt.generatedSchema",
    )
    _validate_receipt_context(
        schema_receipt,
        schema=SCHEMA_RECEIPT_SCHEMA,
        candidate_digest=candidate_digest,
        cell_id=cell_id,
        transport=transport,
        collection_session_id=session_id,
        probe_ids=probe_ids,
        location="receipt.generatedSchema",
    )
    _require_digest(
        schema_receipt["appServerInstanceDigest"],
        "receipt.generatedSchema.appServerInstanceDigest",
        exact=payload["appServer"]["instanceIdentityDigest"],
    )
    schema = candidate["generatedSchema"]
    _require_digest(
        schema_receipt["digest"], "receipt.generatedSchema.digest", exact=schema["digest"]
    )
    _require_int(
        schema_receipt["fileCount"],
        "receipt.generatedSchema.fileCount",
        exact=schema["fileCount"],
    )
    _require_int(
        schema_receipt["totalBytes"],
        "receipt.generatedSchema.totalBytes",
        exact=schema["totalBytes"],
    )
    _require_bool(
        schema_receipt["experimental"],
        "receipt.generatedSchema.experimental",
        exact=False,
    )

    placement_path = _one_receipt_path(
        payload["runtimePlacement"]["evidence"], "cellEvidence.runtimePlacement.evidence"
    )
    if placement_path in used:
        raise ValidationError(
            "RECEIPT_REUSE", "cellEvidence.runtimePlacement.evidence", "receipt is reused"
        )
    used.add(placement_path)
    placement_receipt = _receipt(
        artifacts,
        placement_path,
        RUNTIME_PLACEMENT_RECEIPT_SCHEMA,
        "receipt.runtimePlacement",
    )
    environment_identity_digest = _validate_runtime_placement_receipt(
        placement_receipt,
        candidate=candidate,
        candidate_digest=candidate_digest,
        cell=cell,
        cell_id=cell_id,
        transport=transport,
        collection_session_id=session_id,
        probe_ids=probe_ids,
        payload=payload,
        collector=collector,
        probe_implementation=probe_implementation,
        matrix_facts_digest=matrix_facts_digest,
        location="receipt.runtimePlacement",
    )

    for index, scenario in enumerate(payload["scenarioResults"]):
        path = _one_receipt_path(
            scenario["evidence"], f"cellEvidence.scenarioResults[{index}].evidence"
        )
        if path in used:
            raise ValidationError(
                "RECEIPT_REUSE",
                f"cellEvidence.scenarioResults[{index}].evidence",
                "each scenario needs a dedicated receipt",
            )
        used.add(path)
        location = f"receipt.scenario[{index}]"
        receipt = _receipt(artifacts, path, SCENARIO_RECEIPT_SCHEMA, location)
        receipt = _require_keys(
            receipt,
            required=(
                "schema",
                "candidateDigest",
                "cellId",
                "transport",
                "collectionSessionId",
                "probeId",
                "id",
                "status",
                "owningTransport",
                "clauses",
                "trace",
                "sourceRevision",
                "matrixFactsDigest",
                "resolvedPlanFingerprint",
                "publicContentManifestFingerprint",
                "timeline",
                "observations",
                "argumentCases",
                "redaction",
                "rawProtocolPersisted",
                "secretValuePersisted",
            ),
            location=location,
        )
        _validate_receipt_context(
            receipt,
            schema=SCENARIO_RECEIPT_SCHEMA,
            candidate_digest=candidate_digest,
            cell_id=cell_id,
            transport=transport,
            collection_session_id=session_id,
            probe_ids=probe_ids,
            location=location,
        )
        scenario_id = _require_id(receipt["id"], f"{location}.id", exact=scenario["id"])
        scenario_status = _require_string(
            receipt["status"], f"{location}.status", exact=scenario["status"]
        )
        _require_string(
            receipt["owningTransport"],
            f"{location}.owningTransport",
            exact=scenario["owningTransport"],
        )
        if receipt["clauses"] != scenario["clauses"]:
            raise ValidationError(
                "CLAUSE_RECEIPT_MISMATCH",
                f"{location}.clauses",
                "scenario receipt clauses differ from cell evidence",
            )
        plan = _candidate_record_plan(candidate, scenario_id)
        clauses = _validate_clause_results(
            receipt["clauses"], plan, scenario_id, scenario_status, f"{location}.clauses"
        )
        _validate_trace(receipt["trace"], candidate, f"{location}.trace")
        _require_source_revision(
            receipt["sourceRevision"], f"{location}.sourceRevision"
        )
        if receipt["sourceRevision"] != payload["matrixFacts"]["sourceRevision"]:
            raise ValidationError(
                "SOURCE_REVISION_MISMATCH",
                f"{location}.sourceRevision",
                "scenario source revision differs from cell matrix facts",
            )
        _require_digest(
            receipt["matrixFactsDigest"],
            f"{location}.matrixFactsDigest",
            exact=matrix_facts_digest,
        )
        for field in ("resolvedPlanFingerprint", "publicContentManifestFingerprint"):
            _require_digest(
                receipt[field],
                f"{location}.{field}",
                exact=payload["matrixFacts"][field],
            )
        _validate_interval(receipt["timeline"], f"{location}.timeline")
        _require_interval_within(
            receipt["timeline"],
            payload["matrixFacts"]["timeline"],
            f"{location}.timeline",
        )
        _validate_scenario_observations(
            receipt["observations"],
            candidate=candidate,
            cell=cell,
            scenario_id=scenario_id,
            scenario_status=scenario_status,
            clauses=clauses,
            plan=plan,
            payload=payload,
            collector=collector,
            environment_identity_digest=environment_identity_digest,
            scenario_timeline=receipt["timeline"],
            location=f"{location}.observations",
        )
        _validate_argument_case_results(
            receipt["argumentCases"],
            candidate=candidate,
            cell=cell,
            scenario_id=scenario_id,
            observations=receipt["observations"],
            payload=payload,
            location=f"{location}.argumentCases",
        )
        _validate_redaction(receipt["redaction"], f"{location}.redaction")

    soak = payload["soak"]
    if soak is not None:
        path = _one_receipt_path(soak["evidence"], "cellEvidence.soak.evidence")
        if path in used:
            raise ValidationError("RECEIPT_REUSE", "cellEvidence.soak.evidence", "receipt is reused")
        used.add(path)
        receipt = _receipt(artifacts, path, SOAK_RECEIPT_SCHEMA, "receipt.soak")
        receipt = _require_keys(
            receipt,
            required=(
                "schema",
                "candidateDigest",
                "cellId",
                "transport",
                "collectionSessionId",
                "probeId",
                "sourceRevision",
                "matrixFactsDigest",
                "timeline",
                "durationSeconds",
                "outputBytes",
                "indexedOutputDigest",
                "indexRecordCount",
                "indexChunkBytes",
                "lastChunkBytes",
                "firstIndex",
                "lastIndex",
                "ordered",
                "duplicateCount",
                "detachReconnect",
                "sameThread",
                "interruptResponsive",
                "terminalRestored",
                "controllerPeakBytes",
                "controllerLimitBytes",
                "retainedPeakBytes",
                "retainedLimitBytes",
                "redaction",
                "rawProtocolPersisted",
                "secretValuePersisted",
            ),
            location="receipt.soak",
        )
        _validate_receipt_context(
            receipt,
            schema=SOAK_RECEIPT_SCHEMA,
            candidate_digest=candidate_digest,
            cell_id=cell_id,
            transport=transport,
            collection_session_id=session_id,
            probe_ids=probe_ids,
            location="receipt.soak",
        )
        _require_source_revision(
            receipt["sourceRevision"], "receipt.soak.sourceRevision"
        )
        if receipt["sourceRevision"] != payload["matrixFacts"]["sourceRevision"]:
            raise ValidationError(
                "SOURCE_REVISION_MISMATCH",
                "receipt.soak.sourceRevision",
                "soak source revision differs from cell matrix facts",
            )
        _require_digest(
            receipt["matrixFactsDigest"],
            "receipt.soak.matrixFactsDigest",
            exact=matrix_facts_digest,
        )
        _validate_interval(receipt["timeline"], "receipt.soak.timeline")
        _require_interval_within(
            receipt["timeline"],
            payload["matrixFacts"]["timeline"],
            "receipt.soak.timeline",
        )
        _require_int(
            receipt["timeline"]["durationMillis"],
            "receipt.soak.timeline.durationMillis",
            exact=soak["durationSeconds"] * 1000,
        )
        for field in (
            "durationSeconds",
            "outputBytes",
            "duplicateCount",
            "controllerPeakBytes",
            "controllerLimitBytes",
            "retainedPeakBytes",
            "retainedLimitBytes",
        ):
            receipt_value = _require_int(
                receipt[field], f"receipt.soak.{field}", minimum=0
            )
            if receipt_value != soak[field]:
                raise ValidationError(
                    "SOAK_RECEIPT_MISMATCH", f"receipt.soak.{field}", "soak receipt differs"
                )
        _validate_redaction(receipt["redaction"], "receipt.soak.redaction")
        for field in (
            "ordered",
            "detachReconnect",
            "sameThread",
            "interruptResponsive",
            "terminalRestored",
        ):
            receipt_value = _require_bool(receipt[field], f"receipt.soak.{field}")
            if receipt_value is not soak[field]:
                raise ValidationError(
                    "SOAK_RECEIPT_MISMATCH", f"receipt.soak.{field}", "soak receipt differs"
                )
        _require_digest(receipt["indexedOutputDigest"], "receipt.soak.indexedOutputDigest")
        count = _require_int(
            receipt["indexRecordCount"], "receipt.soak.indexRecordCount", minimum=1
        )
        chunk_bytes = _require_int(
            receipt["indexChunkBytes"],
            "receipt.soak.indexChunkBytes",
            exact=1024 * 1024,
        )
        expected_count = (soak["outputBytes"] + chunk_bytes - 1) // chunk_bytes
        if count != expected_count:
            raise ValidationError(
                "SOAK_INDEX",
                "receipt.soak.indexRecordCount",
                "indexed receipt count does not cover the declared output bytes",
            )
        expected_last_chunk = soak["outputBytes"] - (count - 1) * chunk_bytes
        _require_int(
            receipt["lastChunkBytes"],
            "receipt.soak.lastChunkBytes",
            exact=expected_last_chunk,
        )
        _require_int(receipt["firstIndex"], "receipt.soak.firstIndex", exact=0)
        _require_int(receipt["lastIndex"], "receipt.soak.lastIndex", exact=count - 1)

    if used != set(artifacts):
        raise ValidationError(
            "UNTYPED_EVIDENCE",
            "cellEvidence.evidenceFiles",
            "every evidence file must be one dedicated typed receipt",
        )


def _fixture_root_for(path: Path) -> Path | None:
    current = path.parent.absolute()
    while True:
        marker = current / FIXTURE_MARKER
        if marker.exists():
            marker_value = _require_keys(
                load_json(marker, location="fixtureMarker"),
                required=("schema", "fixture"),
                location="fixtureMarker",
            )
            _require_string(marker_value["schema"], "fixtureMarker.schema", exact=FIXTURE_ROOT_SCHEMA)
            _require_bool(marker_value["fixture"], "fixtureMarker.fixture", exact=True)
            return current
        if current.parent == current:
            return None
        current = current.parent


def _evidence_kind_for_path(path: Path, production_root: Path) -> str:
    fixture_root = _fixture_root_for(path)
    production = _inside(path, production_root)
    if production and fixture_root is None:
        return "real"
    if fixture_root is not None and not production:
        return "fixture"
    raise ValidationError(
        "UNTRUSTED_EVIDENCE_PATH",
        "evidence",
        "evidence must be below the production root or an explicitly marked fixture root",
    )


def _validate_evidence_trust(path: Path, evidence_kind: str, production_root: Path) -> None:
    if evidence_kind != _evidence_kind_for_path(path, production_root):
        raise ValidationError(
            "EVIDENCE_KIND_MISMATCH",
            "cellEvidence.evidenceKind",
            "declared evidence kind does not match its trusted root",
        )


def _validate_probe_references(value: Any, location: str, *, nonempty: bool) -> None:
    if not isinstance(value, list):
        raise ValidationError("TYPE_ARRAY_REQUIRED", location, "value must be an array")
    if nonempty and not value:
        raise ValidationError("EMPTY_PROBE_REFERENCES", location, "passed evidence needs a probe")
    seen: set[str] = set()
    for index, item in enumerate(value):
        item_location = f"{location}[{index}]"
        obj = _require_keys(
            item,
            required=("probeId", "probeDigest", "transport"),
            location=item_location,
        )
        probe_id = _require_probe_id(obj["probeId"], f"{item_location}.probeId")
        if probe_id in seen:
            raise ValidationError(
                "DUPLICATE_PROBE_REFERENCE",
                f"{item_location}.probeId",
                "probe identifier is repeated",
            )
        seen.add(probe_id)
        _require_digest(obj["probeDigest"], f"{item_location}.probeDigest")
        _require_string(obj["transport"], f"{item_location}.transport", choices=TRANSPORTS)


def attestation_message(payload: Mapping[str, Any]) -> bytes:
    """Return the exact domain-separated bytes covered by the SSH signature."""

    return (
        b"spacesuit.wp001.g1.bundle-attestation/v2\x00"
        + canonical_bytes(payload)
    )


def _validate_attestation(
    value: Any,
    *,
    evidence_kind: str,
    path: Path,
    payload: Mapping[str, Any],
    candidate: Mapping[str, Any],
    candidate_digest: str,
    cell_evidence_digest: str,
    evidence_package_digest: str,
    entries: Sequence[Mapping[str, Any]],
) -> tuple[Mapping[str, Any] | None, str | None, bytes | None, bytes | None]:
    if evidence_kind == "fixture":
        if value is not None:
            raise ValidationError(
                "FIXTURE_ATTESTATION",
                "cellEvidence.attestation",
                "fixture evidence must remain unsigned",
            )
        return None, None, None, None
    if value is None:
        raise ValidationError(
            "ATTESTATION_REQUIRED",
            "cellEvidence.attestation",
            "real evidence requires an owner-signed detached attestation",
        )
    reference = _require_keys(
        value,
        required=("schema", "payload", "signature"),
        location="cellEvidence.attestation",
    )
    _require_string(
        reference["schema"],
        "cellEvidence.attestation.schema",
        exact=ATTESTATION_REFERENCE_SCHEMA,
    )
    payload_relative = _require_relative_path(
        reference["payload"], "cellEvidence.attestation.payload"
    )
    signature_relative = _require_relative_path(
        reference["signature"], "cellEvidence.attestation.signature"
    )
    evidence_paths = {str(entry["path"]) for entry in entries}
    evidence_portable = {item.casefold() for item in evidence_paths}
    if (
        payload_relative.casefold() in evidence_portable
        or signature_relative.casefold() in evidence_portable
        or payload_relative.casefold() == signature_relative.casefold()
    ):
        raise ValidationError(
            "ATTESTATION_RECURSION",
            "cellEvidence.attestation",
            "attestation envelope files must be outside the signed evidence inventory",
        )
    attestation_path = _resolve_evidence_path(
        path, payload_relative, "cellEvidence.attestation.payload"
    )
    signature_path = _resolve_evidence_path(
        path, signature_relative, "cellEvidence.attestation.signature"
    )
    attestation_payload = _require_keys(
        load_json(attestation_path, location="attestation"),
        required=(
            "schema",
            "signatureNamespace",
            "product",
            "repository",
            "candidateDigest",
            "cellId",
            "transport",
            "cellEvidenceDigest",
            "evidencePackageDigest",
            "fileManifest",
            "probeDigests",
            "collector",
            "appServerInstanceDigest",
            "collectionSessionId",
            "matrixFactsDigest",
            "runtimePlacementDigest",
            "signedAt",
        ),
        location="attestation",
    )
    _scan_secret_keys(attestation_payload, "attestation")
    _scan_secret_bytes(canonical_bytes(attestation_payload), "attestation")
    _require_string(attestation_payload["schema"], "attestation.schema", exact=ATTESTATION_SCHEMA)
    _require_string(
        attestation_payload["signatureNamespace"],
        "attestation.signatureNamespace",
        exact=wp001_attest.ATTESTATION_NAMESPACE,
    )
    _require_string(
        attestation_payload["product"],
        "attestation.product",
        exact=candidate["product"]["id"],
    )
    _require_string(
        attestation_payload["repository"],
        "attestation.repository",
        exact=candidate["product"]["repository"],
    )
    _require_digest(
        attestation_payload["candidateDigest"],
        "attestation.candidateDigest",
        exact=candidate_digest,
    )
    _require_id(
        attestation_payload["cellId"],
        "attestation.cellId",
        exact=str(payload["cellId"]),
    )
    _require_string(
        attestation_payload["transport"],
        "attestation.transport",
        exact=str(payload["transport"]["kind"]),
    )
    _require_digest(
        attestation_payload["cellEvidenceDigest"],
        "attestation.cellEvidenceDigest",
        exact=cell_evidence_digest,
    )
    _require_digest(
        attestation_payload["evidencePackageDigest"],
        "attestation.evidencePackageDigest",
        exact=evidence_package_digest,
    )
    expected_manifest = sorted(
        [
            {
                "path": entry["path"],
                "digest": entry["digest"],
                "size": entry["size"],
                "mediaType": entry["mediaType"],
            }
            for entry in entries
        ],
        key=lambda item: item["path"],
    )
    manifest_value = attestation_payload["fileManifest"]
    if not isinstance(manifest_value, list):
        raise ValidationError(
            "TYPE_ARRAY_REQUIRED", "attestation.fileManifest", "value must be an array"
        )
    validated_manifest: list[dict[str, Any]] = []
    for index, item in enumerate(manifest_value):
        location = f"attestation.fileManifest[{index}]"
        manifest_entry = _require_keys(
            item,
            required=("path", "digest", "size", "mediaType"),
            location=location,
        )
        validated_manifest.append(
            {
                "path": _require_relative_path(
                    manifest_entry["path"], f"{location}.path"
                ),
                "digest": _require_digest(
                    manifest_entry["digest"], f"{location}.digest"
                ),
                "size": _require_int(
                    manifest_entry["size"], f"{location}.size", minimum=0
                ),
                "mediaType": _require_string(
                    manifest_entry["mediaType"],
                    f"{location}.mediaType",
                    exact="application/json",
                ),
            }
        )
    if validated_manifest != expected_manifest:
        raise ValidationError(
            "ATTESTATION_FILE_MANIFEST",
            "attestation.fileManifest",
            "signed file manifest differs from the complete evidence inventory",
        )
    expected_probes = sorted(
        [
            {
                "probeId": reference_value["probeId"],
                "probeDigest": reference_value["probeDigest"],
                "transport": reference_value["transport"],
            }
            for reference_value in payload["probeReferences"]
        ],
        key=lambda item: item["probeId"],
    )
    probe_manifest_value = attestation_payload["probeDigests"]
    if not isinstance(probe_manifest_value, list):
        raise ValidationError(
            "TYPE_ARRAY_REQUIRED", "attestation.probeDigests", "value must be an array"
        )
    validated_probes: list[dict[str, str]] = []
    for index, item in enumerate(probe_manifest_value):
        location = f"attestation.probeDigests[{index}]"
        probe_entry = _require_keys(
            item,
            required=("probeId", "probeDigest", "transport"),
            location=location,
        )
        validated_probes.append(
            {
                "probeId": _require_probe_id(
                    probe_entry["probeId"], f"{location}.probeId"
                ),
                "probeDigest": _require_digest(
                    probe_entry["probeDigest"], f"{location}.probeDigest"
                ),
                "transport": _require_string(
                    probe_entry["transport"],
                    f"{location}.transport",
                    choices=TRANSPORTS,
                ),
            }
        )
    if validated_probes != expected_probes:
        raise ValidationError(
            "ATTESTATION_PROBES",
            "attestation.probeDigests",
            "signed probe set differs from the cell evidence",
        )
    _validate_collector(attestation_payload["collector"], "attestation.collector")
    if attestation_payload["collector"] != payload["collector"]:
        raise ValidationError(
            "ATTESTATION_COLLECTOR",
            "attestation.collector",
            "signed collector identity differs from the evidence",
        )
    _require_digest(
        attestation_payload["appServerInstanceDigest"],
        "attestation.appServerInstanceDigest",
        exact=payload["appServer"]["instanceIdentityDigest"],
    )
    _require_id(
        attestation_payload["collectionSessionId"],
        "attestation.collectionSessionId",
        exact=str(payload["collectionSessionId"]),
    )
    _require_digest(
        attestation_payload["matrixFactsDigest"],
        "attestation.matrixFactsDigest",
        exact=sha256_bytes(canonical_bytes(payload["matrixFacts"])),
    )
    placement_paths = _validate_path_list(
        payload["runtimePlacement"]["evidence"],
        "cellEvidence.runtimePlacement.evidence",
        nonempty=True,
    )
    if len(placement_paths) != 1:
        raise ValidationError(
            "RECEIPT_CARDINALITY",
            "cellEvidence.runtimePlacement.evidence",
            "runtime placement needs one dedicated receipt",
        )
    placement_entry = next(
        (entry for entry in entries if entry["path"] == placement_paths[0]), None
    )
    if placement_entry is None:
        raise ValidationError(
            "RECEIPT_MISSING",
            "cellEvidence.runtimePlacement.evidence",
            "runtime placement receipt is absent from the signed inventory",
        )
    _require_digest(
        attestation_payload["runtimePlacementDigest"],
        "attestation.runtimePlacementDigest",
        exact=placement_entry["digest"],
    )
    _require_timestamp(attestation_payload["signedAt"], "attestation.signedAt")
    canonical_attestation = canonical_bytes(attestation_payload)
    signature_bytes = _read_regular_snapshot(
        signature_path,
        location="cellEvidence.attestation.signature",
        maximum=wp001_attest.MAX_SIGNATURE_BYTES,
    )
    try:
        signature_bytes = wp001_attest.canonical_sshsig(signature_bytes)
    except wp001_attest.AttestationError as exc:
        raise ValidationError(
            "ATTESTATION_SIGNATURE_FORMAT",
            "cellEvidence.attestation.signature",
            str(exc),
        ) from exc
    try:
        wp001_attest.verify_detached_signature(
            attestation_message(attestation_payload),
            signature_bytes,
            candidate["attestationTrust"],
        )
    except wp001_attest.AttestationError as exc:
        raise ValidationError(
            "ATTESTATION_SIGNATURE",
            "cellEvidence.attestation.signature",
            str(exc),
        ) from exc
    return (
        attestation_payload,
        sha256_bytes(canonical_attestation),
        canonical_attestation,
        signature_bytes,
    )


def validate_cell_evidence(
    path: Path,
    candidate: Mapping[str, Any],
    candidate_digest: str,
    production_root: Path,
) -> ValidatedCellEvidence:
    payload = _require_keys(
        load_json(path, location="cellEvidence"),
        required=(
            "schema",
            "evidenceKind",
            "cellId",
            "status",
            "candidateDigest",
            "collectedAt",
            "collectionSessionId",
            "probeReferences",
            "probeImplementation",
            "collector",
            "corpusKey",
            "pair",
            "matrixFacts",
            "appServer",
            "nativeClient",
            "rustClient",
            "transport",
            "runtimePlacement",
            "scenarioResults",
            "soak",
            "evidenceFiles",
            "findings",
            "attestation",
        ),
        location="cellEvidence",
    )
    _scan_secret_keys(payload)
    _scan_secret_bytes(canonical_bytes(payload), "probe")
    _require_string(payload["schema"], "cellEvidence.schema", exact=CELL_EVIDENCE_SCHEMA)
    evidence_kind = _require_string(
        payload["evidenceKind"], "probe.evidenceKind", choices=("real", "fixture")
    )
    _validate_evidence_trust(path, evidence_kind, production_root)
    cell_id = _require_id(payload["cellId"], "probe.cellId")
    cell = _candidate_cell(candidate, cell_id)
    status_value = _require_string(payload["status"], "probe.status", choices=STATUSES)
    passed = status_value == "passed"
    _require_digest(payload["candidateDigest"], "probe.candidateDigest", exact=candidate_digest)
    _require_timestamp(payload["collectedAt"], "probe.collectedAt")
    _require_id(payload["collectionSessionId"], "probe.collectionSessionId")
    _validate_probe_references(
        payload["probeReferences"], "cellEvidence.probeReferences", nonempty=passed
    )
    probe_implementation = _validate_probe_implementation(payload["probeImplementation"])
    collector = _validate_collector(payload["collector"])
    if collector["executableDigest"] == probe_implementation["executableDigest"]:
        raise ValidationError(
            "COLLECTOR_IDENTITY_COLLISION",
            "cellEvidence.collector.executableDigest",
            "the trusted-host collector and Rust protocol probe need distinct executable identities",
        )
    _validate_corpus_key(payload["corpusKey"], candidate, "probe.corpusKey")
    referenced = _validate_pair(payload["pair"], candidate, cell, passed=passed)
    _validate_matrix_facts(
        payload["matrixFacts"],
        candidate,
        cell,
        probe_implementation,
        collector,
        passed=passed,
        evidence_kind=evidence_kind,
    )
    if payload["collectedAt"] != payload["matrixFacts"]["timeline"]["endedAt"]:
        raise ValidationError(
            "COLLECTION_TIME_MISMATCH",
            "probe.collectedAt",
            "collection timestamp must equal the signed matrix interval end",
        )
    if evidence_kind == "real" and payload["appServer"] is None:
        raise ValidationError(
            "MISSING_APP_SERVER", "cellEvidence.appServer", "real evidence needs app-server identity"
        )
    referenced |= _validate_app_server(
        payload["appServer"], candidate, cell, passed=passed
    )
    transport, _thread_digest = _validate_transport(
        payload["transport"], candidate, passed=passed
    )
    _validate_clients(
        payload["nativeClient"],
        payload["rustClient"],
        candidate,
        cell,
        payload["probeImplementation"],
        transport,
        passed=passed,
    )
    reference_transports = [
        str(reference["transport"]) for reference in payload["probeReferences"]
    ]
    expected_reference_transports = (
        ["stdio"] if transport == "stdio" else ["stdio", "websocket"]
    )
    if sorted(reference_transports) != expected_reference_transports:
        raise ValidationError(
            "PROBE_TRANSPORT_MISMATCH",
            "cellEvidence.probeReferences",
            "stdio evidence needs its owning probe and WebSocket evidence needs one "
            "owning probe plus the same-session stdio dependency used by hybrid records",
        )
    placement = _require_keys(
        payload["runtimePlacement"],
        required=("evidence",),
        location="cellEvidence.runtimePlacement",
    )
    referenced.update(
        _validate_path_list(
            placement["evidence"],
            "cellEvidence.runtimePlacement.evidence",
            nonempty=passed,
        )
    )
    scenarios, scenario_refs = _validate_scenarios(
        payload["scenarioResults"], candidate, transport, probe_status=status_value
    )
    referenced |= scenario_refs
    referenced |= _validate_soak(payload["soak"], transport=transport, passed=passed)
    findings = _validate_findings(payload["findings"], probe_status=status_value)
    if status_value == "passed" and findings:
        raise ValidationError(
            "STATUS_CONTRADICTION",
            "cellEvidence.findings",
            "passed evidence cannot carry findings",
        )
    child_statuses = [str(item["status"]) for item in scenarios] + [
        str(item["status"]) for item in findings
    ]
    derived_status = _status_precedence(child_statuses)
    if derived_status != status_value:
        raise ValidationError(
            "STATUS_CONTRADICTION",
            "probe.status",
            "cell status must equal the precedence-derived child status",
        )
    entries, file_identities, artifacts = _validate_evidence_files(
        payload["evidenceFiles"], path, referenced
    )
    if payload["appServer"] is not None:
        _validate_typed_receipts(
            payload,
            candidate,
            candidate_digest,
            cell,
            transport,
            artifacts,
        )
    cell_evidence_digest = sha256_bytes(canonical_bytes(payload))
    evidence_package_digest = sha256_bytes(
        canonical_bytes(
            {
                "cellEvidenceDigest": cell_evidence_digest,
                "files": [
                    {"path": item[0], "digest": item[1], "size": item[2]}
                    for item in file_identities
                ],
            }
        )
    )
    (
        attestation_payload,
        attestation_digest,
        attestation_bytes,
        signature_bytes,
    ) = _validate_attestation(
        payload["attestation"],
        evidence_kind=evidence_kind,
        path=path,
        payload=payload,
        candidate=candidate,
        candidate_digest=candidate_digest,
        cell_evidence_digest=cell_evidence_digest,
        evidence_package_digest=evidence_package_digest,
        entries=entries,
    )
    return ValidatedCellEvidence(
        path,
        payload,
        cell_evidence_digest,
        evidence_package_digest,
        artifacts,
        attestation_payload,
        attestation_digest,
        attestation_bytes,
        signature_bytes,
    )


def _validate_handshake(value: Any, *, passed: bool) -> None:
    if value is None:
        if passed:
            raise ValidationError("MISSING_HANDSHAKE", "probe.handshake", "passed probe needs a handshake")
        return
    obj = _require_keys(
        value,
        required=(
            "outcome",
            "initializeResponse",
            "initializeResponseDigest",
            "notificationsBeforeInitialize",
            "serverRequestsBeforeInitialize",
            "protocolLinesObserved",
            "elapsedMillis",
        ),
        location="probe.handshake",
    )
    outcome = _require_string(
        obj["outcome"],
        "probe.handshake.outcome",
        choices=("result", "error"),
    )
    response_value = obj["initializeResponse"]
    if response_value is None:
        if passed:
            raise ValidationError(
                "MISSING_INITIALIZE_RESPONSE",
                "probe.handshake.initializeResponse",
                "passed probe needs the exact InitializeResponse DTO",
            )
        response_digest = obj["initializeResponseDigest"]
        if response_digest is not None:
            _require_digest(response_digest, "probe.handshake.initializeResponseDigest")
    else:
        response = _require_keys(
            response_value,
            required=("codexHome", "platformFamily", "platformOs", "userAgent"),
            location="probe.handshake.initializeResponse",
        )
        codex_home = _require_string(
            response["codexHome"], "probe.handshake.initializeResponse.codexHome", max_length=1024
        )
        if not codex_home.startswith("/") or "\\" in codex_home:
            raise ValidationError(
                "INITIALIZE_RESPONSE",
                "probe.handshake.initializeResponse.codexHome",
                "Codex home must be an absolute path inside the Linux environment",
            )
        for field in ("platformFamily", "platformOs", "userAgent"):
            _require_string(
                response[field], f"probe.handshake.initializeResponse.{field}", max_length=256
            )
        expected_response_digest = sha256_bytes(canonical_bytes(response))
        _require_digest(
            obj["initializeResponseDigest"],
            "probe.handshake.initializeResponseDigest",
            exact=expected_response_digest,
        )
    _require_int(
        obj["notificationsBeforeInitialize"],
        "probe.handshake.notificationsBeforeInitialize",
        minimum=0,
    )
    _require_int(
        obj["serverRequestsBeforeInitialize"],
        "probe.handshake.serverRequestsBeforeInitialize",
        minimum=0,
    )
    lines = _require_int(
        obj["protocolLinesObserved"], "probe.handshake.protocolLinesObserved", minimum=0
    )
    _require_int(obj["elapsedMillis"], "probe.handshake.elapsedMillis", minimum=0)
    if passed and (outcome != "result" or response_value is None or lines < 1):
        raise ValidationError(
            "HANDSHAKE_NOT_PASSED",
            "probe.handshake",
            "passed probe must record a result and bounded server identity",
        )


def _validate_stream_summary(value: Any, location: str) -> None:
    obj = _require_keys(value, required=("byteCount", "sha256"), location=location)
    _require_int(obj["byteCount"], f"{location}.byteCount", minimum=0)
    _require_digest(obj["sha256"], f"{location}.sha256")


def validate_probe(
    path: Path,
    candidate: Mapping[str, Any],
    candidate_digest: str,
    production_root: Path,
) -> ValidatedProbe:
    payload = _require_keys(
        load_json(path, location="probe"),
        required=(
            "schema",
            "probeId",
            "cellId",
            "candidateDigest",
            "collectedAt",
            "sourceRevision",
            "timeline",
            "status",
            "transport",
            "commandKey",
            "commandVector",
            "commandDigest",
            "processLocation",
            "collectionSessionId",
            "appServerInstanceDigest",
            "probeExecutableDigest",
            "probeExecutableSize",
            "probeBuildDigest",
            "runtimeVersion",
            "runtimeAssetDigest",
            "runtimeBinaryDigest",
            "runtimeBinarySize",
            "generatedSchemaDigest",
            "generatedSchemaFileCount",
            "generatedSchemaBytes",
            "handshake",
            "stderr",
            "redaction",
            "rawProtocolPersisted",
            "secretValuePersisted",
            "failureCode",
        ),
        location="probe",
    )
    _scan_secret_keys(payload)
    _scan_secret_bytes(canonical_bytes(payload), "probe")
    _require_string(payload["schema"], "probe.schema", exact=PROBE_SCHEMA)
    evidence_kind = _evidence_kind_for_path(path, production_root)
    _require_probe_id(payload["probeId"], "probe.probeId")
    cell_id = _require_id(payload["cellId"], "probe.cellId")
    cell = _candidate_cell(candidate, cell_id)
    pair = _candidate_pair(candidate, cell)
    environment_asset = _candidate_asset(candidate, pair["environmentAsset"])
    _require_digest(payload["candidateDigest"], "probe.candidateDigest", exact=candidate_digest)
    _require_timestamp(payload["collectedAt"], "probe.collectedAt")
    _require_source_revision(payload["sourceRevision"], "probe.sourceRevision")
    _validate_interval(payload["timeline"], "probe.timeline")
    if payload["collectedAt"] != payload["timeline"]["endedAt"]:
        raise ValidationError(
            "COLLECTION_TIME_MISMATCH",
            "probe.collectedAt",
            "probe collection timestamp must equal its interval end",
        )
    status_value = _require_string(
        payload["status"], "probe.status", choices=("passed", "failed")
    )
    passed = status_value == "passed"
    transport = _require_string(payload["transport"], "probe.transport", choices=TRANSPORTS)
    command_key = _require_string(
        payload["commandKey"], "probe.commandKey", exact=transport
    )
    if payload["commandVector"] != candidate["commands"][command_key]:
        raise ValidationError(
            "COMMAND_VECTOR",
            "probe.commandVector",
            "probe command differs from the frozen command vector",
        )
    _require_digest(
        payload["commandDigest"],
        "probe.commandDigest",
        exact=candidate["commandDigests"][command_key],
    )
    process_location = _require_string(
        payload["processLocation"],
        "probe.processLocation",
        choices=("trusted-host", "fake-fixture"),
    )
    if evidence_kind == "real" and process_location != "trusted-host":
        raise ValidationError(
            "PROCESS_LOCATION",
            "probe.processLocation",
            "real G1 Rust probe must run in the trusted host collector boundary",
        )
    if evidence_kind == "fixture" and process_location != "fake-fixture":
        raise ValidationError(
            "FIXTURE_PROCESS_LOCATION",
            "probe.processLocation",
            "fixture probe must identify itself as a fake fixture",
        )
    _require_id(payload["collectionSessionId"], "probe.collectionSessionId")
    _require_digest(payload["appServerInstanceDigest"], "probe.appServerInstanceDigest")
    _require_digest(payload["probeExecutableDigest"], "probe.probeExecutableDigest")
    _require_int(payload["probeExecutableSize"], "probe.probeExecutableSize", minimum=1)
    _require_digest(payload["probeBuildDigest"], "probe.probeBuildDigest")
    _require_string(payload["runtimeVersion"], "probe.runtimeVersion", exact="0.147.0")
    _require_digest(
        payload["runtimeAssetDigest"],
        "probe.runtimeAssetDigest",
        exact=environment_asset["digest"],
    )
    _require_digest(
        payload["runtimeBinaryDigest"],
        "probe.runtimeBinaryDigest",
        exact=environment_asset["binaryDigest"],
    )
    _require_int(
        payload["runtimeBinarySize"],
        "probe.runtimeBinarySize",
        exact=environment_asset["binarySize"],
    )
    schema = candidate["generatedSchema"]
    _require_digest(
        payload["generatedSchemaDigest"],
        "probe.generatedSchemaDigest",
        exact=schema["digest"],
    )
    _require_int(
        payload["generatedSchemaFileCount"],
        "probe.generatedSchemaFileCount",
        exact=schema["fileCount"],
    )
    _require_int(
        payload["generatedSchemaBytes"],
        "probe.generatedSchemaBytes",
        exact=schema["totalBytes"],
    )
    _validate_handshake(payload["handshake"], passed=passed)
    if payload["stderr"] is not None:
        _validate_stream_summary(payload["stderr"], "probe.stderr")
    if passed and transport == "stdio" and payload["stderr"] is None:
        raise ValidationError("MISSING_STDERR_SUMMARY", "probe.stderr", "stdio probe needs stderr identity")
    # Direct WebSocket probes have no child stderr. Raw-tunnel probes carry the
    # connector's bounded stderr identity in the same DTO, so it is optional
    # for this transport and is constrained by the owning cell evidence below.
    _validate_redaction(payload["redaction"], "probe.redaction")
    _require_bool(payload["rawProtocolPersisted"], "probe.rawProtocolPersisted", exact=False)
    _require_bool(payload["secretValuePersisted"], "probe.secretValuePersisted", exact=False)
    failure_code = payload["failureCode"]
    if passed:
        if failure_code is not None:
            raise ValidationError(
                "STATUS_CONTRADICTION", "probe.failureCode", "passed probe cannot carry a failure code"
            )
    else:
        _require_id(failure_code, "probe.failureCode")
        if payload["handshake"] is not None:
            raise ValidationError(
                "STATUS_CONTRADICTION", "probe.handshake", "failed Rust probe must omit handshake"
            )
    return ValidatedProbe(
        path=path,
        payload=payload,
        probe_digest=sha256_bytes(canonical_bytes(payload)),
        evidence_kind=evidence_kind,
        canonical_payload=canonical_bytes(payload),
    )


def _safe_walk_json(
    root: Path, excluded_roots: Sequence[Path] = ()
) -> tuple[list[Path], list[ValidationError]]:
    if not root.exists():
        return [], []
    errors: list[ValidationError] = []
    found: list[Path] = []
    excluded = tuple(item.absolute() for item in excluded_roots)
    if any(_inside(root, item) for item in excluded):
        return [], []
    try:
        _reject_link_chain(root, "discoveryRoot")
    except ValidationError as exc:
        return [], [exc]

    def visit(directory: Path) -> None:
        if any(_inside(directory, item) for item in excluded):
            return
        try:
            entries = sorted(os.scandir(directory), key=lambda entry: entry.name)
        except OSError:
            errors.append(
                ValidationError("DISCOVERY_UNAVAILABLE", "discoveryRoot", "cannot enumerate evidence")
            )
            return
        for entry in entries:
            child = Path(entry.path)
            if entry.is_symlink() or _is_link_or_reparse(child):
                errors.append(
                    ValidationError(
                        "SYMLINK_OR_REPARSE_POINT",
                        "discoveryRoot",
                        "link encountered while discovering evidence",
                    )
                )
                continue
            try:
                if entry.is_dir(follow_symlinks=False):
                    visit(child)
                elif entry.is_file(follow_symlinks=False) and child.suffix.lower() == ".json":
                    found.append(child)
            except OSError:
                errors.append(
                    ValidationError(
                        "DISCOVERY_UNAVAILABLE", "discoveryRoot", "cannot inspect evidence entry"
                    )
                )

    visit(root)
    return found, errors


def discover_evidence_paths(
    production_root: Path,
    fixture_roots: Sequence[Path],
    explicit: Sequence[Path],
    diagnostic_roots: Sequence[Path] = (),
) -> tuple[list[Path], list[Path], list[ValidationError]]:
    candidates: list[Path] = []
    errors: list[ValidationError] = []
    for root in (production_root, *fixture_roots):
        if root != production_root and not (root / FIXTURE_MARKER).exists():
            continue
        found, walk_errors = _safe_walk_json(root, diagnostic_roots)
        candidates.extend(found)
        errors.extend(walk_errors)
    candidates.extend(explicit)
    unique: dict[str, Path] = {}
    for candidate in candidates:
        try:
            if any(_inside(candidate, root) for root in diagnostic_roots):
                if candidate in explicit:
                    raise ValidationError(
                        "DIAGNOSTIC_EVIDENCE",
                        "probeDiscovery",
                        "diagnostic evidence is excluded from release aggregation",
                    )
                continue
            _require_regular_without_links(candidate, "probeDiscovery")
            if candidate.suffix.lower() != ".json":
                raise ValidationError(
                    "PROBE_EXTENSION", "probeDiscovery", "probe path must end with .json"
                )
            key = os.path.normcase(str(candidate.absolute()))
            unique[key] = candidate
        except ValidationError as exc:
            errors.append(exc)

    probes: list[Path] = []
    cell_evidence: list[Path] = []
    for candidate in sorted(unique.values(), key=lambda item: str(item)):
        try:
            value = load_json(candidate, location="probeDiscovery")
            _scan_secret_keys(value, "probeDiscovery")
            _scan_secret_bytes(canonical_bytes(value), "probeDiscovery")
        except ValidationError as exc:
            errors.append(exc)
            continue
        schema_value = value.get("schema") if isinstance(value, dict) else None
        if schema_value in LEGACY_REAL_EVIDENCE_SCHEMAS and _inside(candidate, production_root):
            errors.append(
                ValidationError(
                    "LEGACY_EVIDENCE_SCHEMA",
                    "probeDiscovery",
                    "v1 real-evidence schemas are not accepted by the v2 verifier",
                )
            )
        elif isinstance(value, dict) and schema_value == PROBE_SCHEMA:
            probes.append(candidate)
        elif isinstance(value, dict) and schema_value == DIAGNOSTIC_PROBE_SCHEMA:
            if candidate in explicit:
                errors.append(
                    ValidationError(
                        "DIAGNOSTIC_EVIDENCE",
                        "probeDiscovery",
                        "diagnostic probes can never be promoted to real evidence",
                    )
                )
        elif isinstance(value, dict) and schema_value == CELL_EVIDENCE_SCHEMA:
            if candidate in explicit:
                errors.append(
                    ValidationError(
                        "PROBE_SCHEMA",
                        "probeDiscovery",
                        "--probe accepts only low-level Rust probe JSON",
                    )
                )
            else:
                cell_evidence.append(candidate)
        elif candidate in explicit:
            errors.append(
                ValidationError(
                    "PROBE_SCHEMA", "probeDiscovery", "explicit JSON is not a WP-001 probe"
                )
            )
    return probes, cell_evidence, errors


def discover_local_capabilities() -> Discovery:
    """Return a hermetic marker without inspecting or executing the host."""

    return Discovery(
        host={
            "os": "not-probed",
            "architecture": "not-probed",
            "version": "not-probed",
            "invocation": "not-probed",
        },
        runtimes={},
    )


def _cell_discovery_status(cell: Mapping[str, Any], discovery: Discovery) -> tuple[str, str]:
    del cell, discovery
    return "unavailable", "required owner-signed real evidence has not been collected"


def _status_precedence(statuses: Iterable[str]) -> str:
    values = set(statuses)
    if "failed" in values:
        return "failed"
    if "blocked" in values:
        return "blocked"
    if "unavailable" in values:
        return "unavailable"
    return "passed"


def cross_validate_references(
    evidence: Sequence[ValidatedCellEvidence],
    probes: Sequence[ValidatedProbe],
) -> list[ValidationError]:
    errors: list[ValidationError] = []
    probe_by_id: dict[str, ValidatedProbe] = {}
    for probe in probes:
        if probe.probe_id in probe_by_id:
            errors.append(
                ValidationError(
                    "DUPLICATE_PROBE_ID",
                    "probe.probeId",
                    "probe identifier appears in more than one record",
                )
            )
        else:
            probe_by_id[probe.probe_id] = probe

    referenced: set[str] = set()
    for record in evidence:
        app_server = record.payload["appServer"]
        expected_schema = app_server["generatedSchemaDigest"] if app_server else None
        expected_instance = app_server["instanceIdentityDigest"] if app_server else None
        expected_runtime = record.payload["pair"]["environmentAsset"]["digest"]
        for reference in record.payload["probeReferences"]:
            probe_id = reference["probeId"]
            probe = probe_by_id.get(probe_id)
            if probe is None:
                errors.append(
                    ValidationError(
                        "PROBE_REFERENCE_MISSING",
                        "cellEvidence.probeReferences",
                        "referenced low-level probe was not discovered",
                    )
                )
                continue
            referenced.add(probe_id)
            if (
                reference["probeDigest"] != probe.probe_digest
                or reference["transport"] != probe.transport
                or record.cell_id != probe.cell_id
                or record.evidence_kind != probe.evidence_kind
            ):
                errors.append(
                    ValidationError(
                        "PROBE_REFERENCE_MISMATCH",
                        "cellEvidence.probeReferences",
                        "referenced probe identity, cell, transport, or trust kind differs",
                    )
                )
                continue
            if record.status == "passed" and probe.status != "passed":
                errors.append(
                    ValidationError(
                        "PROBE_NOT_PASSED",
                        "cellEvidence.probeReferences",
                        "passed cell evidence references a failed low-level probe",
                    )
                )
            if record.status in {"blocked", "unavailable"} and probe.status == "failed":
                errors.append(
                    ValidationError(
                        "STATUS_CONTRADICTION",
                        "cellEvidence.probeReferences",
                        "a failed probe cannot be masked as blocked or unavailable",
                    )
                )
            if (
                record.evidence_kind == "real"
                and record.status == "passed"
                and record.transport == "websocket"
                and reference["transport"] == "websocket"
                and probe.payload["stderr"] is None
            ):
                errors.append(
                    ValidationError(
                        "RAW_TUNNEL_PROBE_REQUIRED",
                        "cellEvidence.probeReferences",
                        "passed real WebSocket evidence must reference a raw-tunnel probe",
                    )
                )
            if (
                probe.payload["runtimeAssetDigest"] != expected_runtime
                or (expected_schema is not None and probe.payload["generatedSchemaDigest"] != expected_schema)
                or probe.payload["collectionSessionId"]
                != record.payload["collectionSessionId"]
                or (
                    expected_instance is not None
                    and probe.payload["appServerInstanceDigest"] != expected_instance
                )
                or probe.payload["probeExecutableDigest"]
                != record.payload["probeImplementation"]["executableDigest"]
                or probe.payload["probeExecutableSize"]
                != record.payload["probeImplementation"]["executableSize"]
                or probe.payload["probeBuildDigest"]
                != record.payload["probeImplementation"]["buildDigest"]
                or probe.payload["sourceRevision"]
                != record.payload["matrixFacts"]["sourceRevision"]
            ):
                errors.append(
                    ValidationError(
                        "PROBE_ARTIFACT_MISMATCH",
                        "cellEvidence.probeReferences",
                        "probe runtime or generated-schema identity differs from cell evidence",
                    )
                )
            else:
                try:
                    _require_interval_within(
                        probe.payload["timeline"],
                        record.payload["matrixFacts"]["timeline"],
                        "cellEvidence.probeReferences",
                    )
                except ValidationError as exc:
                    errors.append(exc)
    for probe in probes:
        if probe.probe_id not in referenced:
            errors.append(
                ValidationError(
                    "UNREFERENCED_PROBE",
                    "probe.probeId",
                    "every discovered low-level probe must be owned by cell evidence",
                )
            )
    return errors


def _runtime_placement_primary(record: ValidatedCellEvidence) -> Mapping[str, Any]:
    paths = record.payload["runtimePlacement"]["evidence"]
    if not isinstance(paths, list) or len(paths) != 1:
        raise ValidationError(
            "RECEIPT_CARDINALITY",
            "cellEvidence.runtimePlacement.evidence",
            "validated runtime placement must have one receipt",
        )
    artifact = next(
        (
            item
            for item in record.evidence_artifacts
            if item.relative_path == paths[0] and item.parsed_json is not None
        ),
        None,
    )
    if artifact is None:
        raise ValidationError(
            "RECEIPT_MISSING",
            "cellEvidence.runtimePlacement.evidence",
            "validated runtime placement receipt is unavailable",
        )
    return artifact.parsed_json["primaryEnvironment"]


def aggregate_cells(
    candidate: Mapping[str, Any],
    evidence: Sequence[ValidatedCellEvidence],
    probes: Sequence[ValidatedProbe],
    discovery: Discovery,
) -> list[dict[str, Any]]:
    by_cell: dict[str, list[ValidatedCellEvidence]] = {
        cell_id: [] for cell_id in REQUIRED_CELL_IDS
    }
    probe_by_id = {probe.probe_id: probe for probe in probes}
    for record in evidence:
        by_cell[record.cell_id].append(record)

    complete_gate_records: list[ValidatedCellEvidence] = []
    gate_complete = True
    for cell_id in REQUIRED_CELL_IDS:
        real_records = [
            record
            for record in by_cell[cell_id]
            if record.evidence_kind == "real" and record.status == "passed"
        ]
        for transport in sorted(TRANSPORTS):
            matches = [record for record in real_records if record.transport == transport]
            if len(matches) != 1:
                gate_complete = False
            else:
                complete_gate_records.append(matches[0])
    gate_source_mismatch = False
    gate_build_mismatch = False
    if gate_complete:
        gate_source_mismatch = len(
            {record.payload["matrixFacts"]["sourceRevision"] for record in complete_gate_records}
        ) != 1
        gate_build_mismatch = (
            len(
                {
                    (
                        record.payload["probeImplementation"]["name"],
                        record.payload["probeImplementation"]["version"],
                        record.payload["probeImplementation"]["buildDigest"],
                    )
                    for record in complete_gate_records
                }
            )
            != 1
            or len(
                {
                    (
                        record.payload["collector"]["name"],
                        record.payload["collector"]["version"],
                        record.payload["collector"]["buildDigest"],
                    )
                    for record in complete_gate_records
                }
            )
            != 1
        )

    results: list[dict[str, Any]] = []
    expected_scenarios = set(candidate["corpus"]["recordIds"])
    for cell in candidate["requiredCells"]:
        cell_id = cell["cellId"]
        cell_evidence = by_cell[cell_id]
        fixtures = [record for record in cell_evidence if record.evidence_kind == "fixture"]
        real = [record for record in cell_evidence if record.evidence_kind == "real"]
        transport_map: dict[str, list[ValidatedCellEvidence]] = {
            transport: [record for record in real if record.transport == transport]
            for transport in sorted(TRANSPORTS)
        }
        findings: list[dict[str, str]] = []
        status_value: str
        if any(len(items) > 1 for items in transport_map.values()):
            status_value = "failed"
            findings.append(
                {
                    "code": "DUPLICATE_TRANSPORT_PROBE",
                    "status": "failed",
                    "message": "a required cell has more than one real evidence record for a transport",
                }
            )
        elif any(len(items) == 0 for items in transport_map.values()):
            status_value, message = _cell_discovery_status(cell, discovery)
            findings.append(
                {
                    "code": "REQUIRED_REAL_EVIDENCE_MISSING",
                    "status": status_value,
                    "message": message,
                }
            )
        else:
            selected = [transport_map[name][0] for name in sorted(TRANSPORTS)]
            status_value = _status_precedence(record.status for record in selected)
            if status_value == "passed":
                all_ids: list[str] = []
                for record in selected:
                    all_ids.extend(item["id"] for item in record.payload["scenarioResults"])
                if len(all_ids) != len(set(all_ids)):
                    status_value = "failed"
                    findings.append(
                        {
                            "code": "DUPLICATE_CORPUS_RESULT",
                            "status": "failed",
                            "message": "a corpus record appears in more than one transport probe",
                        }
                    )
                elif set(all_ids) != expected_scenarios:
                    status_value = "failed"
                    findings.append(
                        {
                            "code": "INCOMPLETE_CORPUS",
                            "status": "failed",
                            "message": "the two transport probes do not cover the exact 35-record corpus",
                        }
                    )
                else:
                    thread_digests = {
                        record.payload["transport"]["threadIdentityDigest"] for record in selected
                    }
                    schema_digests = {
                        record.payload["appServer"]["generatedSchemaDigest"] for record in selected
                    }
                    instance_digests = {
                        record.payload["appServer"]["instanceIdentityDigest"]
                        for record in selected
                    }
                    collection_sessions = {
                        record.payload["collectionSessionId"] for record in selected
                    }
                    source_revisions = {
                        record.payload["matrixFacts"]["sourceRevision"] for record in selected
                    }
                    plan_fingerprints = {
                        record.payload["matrixFacts"]["resolvedPlanFingerprint"]
                        for record in selected
                    }
                    public_content_fingerprints = {
                        record.payload["matrixFacts"]["publicContentManifestFingerprint"]
                        for record in selected
                    }
                    environment_images = {
                        sha256_bytes(canonical_bytes(record.payload["matrixFacts"]["environmentImage"]))
                        for record in selected
                    }
                    backend_facts = {
                        sha256_bytes(canonical_bytes(record.payload["matrixFacts"]["runtime"]))
                        for record in selected
                    }
                    enforcement_facts = {
                        sha256_bytes(canonical_bytes(record.payload["matrixFacts"]["enforcement"]))
                        for record in selected
                    }
                    placement_facts = {
                        sha256_bytes(canonical_bytes(_runtime_placement_primary(record)))
                        for record in selected
                    }
                    probe_builds = {
                        (
                            record.payload["probeImplementation"]["name"],
                            record.payload["probeImplementation"]["version"],
                            record.payload["probeImplementation"]["executableDigest"],
                            record.payload["probeImplementation"]["buildDigest"],
                        )
                        for record in selected
                    }
                    collector_builds = {
                        (
                            record.payload["collector"]["name"],
                            record.payload["collector"]["version"],
                            record.payload["collector"]["executableDigest"],
                            record.payload["collector"]["buildDigest"],
                        )
                        for record in selected
                    }
                    if (
                        len(thread_digests) != 1
                        or len(schema_digests) != 1
                        or len(instance_digests) != 1
                        or len(collection_sessions) != 1
                        or len(source_revisions) != 1
                        or len(plan_fingerprints) != 1
                        or len(public_content_fingerprints) != 1
                        or len(environment_images) != 1
                        or len(backend_facts) != 1
                        or len(enforcement_facts) != 1
                        or len(placement_facts) != 1
                        or len(probe_builds) != 1
                        or len(collector_builds) != 1
                    ):
                        status_value = "failed"
                        findings.append(
                            {
                                "code": "CONTINUITY_MISMATCH",
                                "status": "failed",
                                "message": "transport evidence does not preserve its full plan, runtime, enforcement, placement, build, session, app-server, thread, and schema identity",
                            }
                        )
                    elif gate_source_mismatch or gate_build_mismatch:
                        status_value = "failed"
                        findings.append(
                            {
                                "code": "GATE_IMPLEMENTATION_IDENTITY_MISMATCH",
                                "status": "failed",
                                "message": "the five-cell gate does not use one source revision and expected probe/collector build identities",
                            }
                        )
            if status_value != "passed" and not findings:
                findings.append(
                    {
                        "code": "TRANSPORT_PROBE_NOT_PASSED",
                        "status": status_value,
                        "message": "at least one required real transport probe did not pass",
                    }
                )

        results.append(
            {
                "cellId": cell_id,
                "status": status_value,
                "fixtureEvidenceCount": len(fixtures),
                "realEvidence": [
                    {
                        "transport": record.transport,
                        "status": record.status,
                        "cellEvidenceDigest": record.cell_evidence_digest,
                        "evidencePackageDigest": record.evidence_package_digest,
                        "attestationDigest": record.attestation_digest,
                        "snapshotDigest": record.snapshot_digest,
                        "probes": [
                            {
                                "probeId": reference["probeId"],
                                "probeDigest": probe_by_id[reference["probeId"]].probe_digest,
                                "status": probe_by_id[reference["probeId"]].status,
                            }
                            for reference in record.payload["probeReferences"]
                            if reference["probeId"] in probe_by_id
                        ],
                    }
                    for record in sorted(
                        real,
                        key=lambda item: (item.transport, item.cell_evidence_digest),
                    )
                ],
                "findings": findings,
            }
        )
    return results


def build_reports(
    candidate: Mapping[str, Any],
    candidate_digest: str,
    evidence: Sequence[ValidatedCellEvidence],
    probes: Sequence[ValidatedProbe],
    discovery: Discovery,
    validation_errors: Sequence[ValidationError],
) -> tuple[Mapping[str, Any], Mapping[str, Any]]:
    cell_results = aggregate_cells(candidate, evidence, probes, discovery)
    statuses = [cell["status"] for cell in cell_results]
    if validation_errors:
        overall = "failed"
    elif all(status == "passed" for status in statuses):
        overall = "passed"
    elif "failed" in statuses:
        overall = "failed"
    else:
        overall = "blocked"

    package_payload: Mapping[str, Any] = {
        "schema": PACKAGE_REPORT_SCHEMA,
        "matrix": "G1",
        "status": overall,
        "candidateDigest": candidate_digest,
        "release": candidate["release"]["version"],
        "corpusKey": {
            "id": candidate["corpus"]["id"],
            "version": candidate["corpus"]["version"],
            "digest": candidate["corpus"]["digest"],
        },
        "interfaceFingerprints": candidate["interfaces"],
        "hostDiscovery": {
            "host": discovery.host,
            "runtimes": discovery.runtimes,
        },
        "cells": cell_results,
        "validationFindings": [error.safe_finding() for error in validation_errors],
        "upstreamSupport": candidate["upstreamSupport"],
        "ownerDispositionRequired": True,
    }
    package_digest = sha256_bytes(canonical_bytes(package_payload))
    gate_payload: Mapping[str, Any] = {
        "schema": G1_CANDIDATE_SCHEMA,
        "gate": "G1",
        "status": overall,
        "candidateDigest": candidate_digest,
        "packageReportDigest": package_digest,
        "eligibleForOwnerReview": overall == "passed",
        "accepted": False,
        "ownerDispositionRequired": True,
        "requiredCells": [
            {"cellId": cell["cellId"], "status": cell["status"]} for cell in cell_results
        ],
        "upstreamRisk": {
            "appServerMaturity": candidate["upstreamSupport"]["appServerMaturity"],
            "websocketSupport": candidate["upstreamSupport"]["websocketSupport"],
            "releaseImmutable": candidate["release"]["immutable"],
            "tagSignature": candidate["release"]["tagSignature"],
        },
    }
    return package_payload, gate_payload


def _read_only_mode(path: Path) -> int:
    return 0o555 if path.is_dir() else 0o444


def _is_read_only(path: Path) -> bool:
    info = path.lstat()
    if info.st_mode & (stat.S_IWUSR | stat.S_IWGRP | stat.S_IWOTH):
        return False
    if os.name == "nt":
        attributes = getattr(info, "st_file_attributes", 0)
        read_only = getattr(stat, "FILE_ATTRIBUTE_READONLY", 0)
        if read_only and not attributes & read_only:
            return False
    return True


def _seal_read_only(path: Path, location: str) -> None:
    """Make an existing path read-only without changing its identity."""

    _reject_link_chain(path, location)
    before = path.lstat()
    try:
        os.chmod(path, _read_only_mode(path))
    except OSError as exc:
        raise ValidationError(
            "IMMUTABLE_OUTPUT_PERMISSIONS",
            location,
            "content-addressed output could not be made read-only",
        ) from exc
    after = path.lstat()
    if not _same_file_identity(before, after) or not _is_read_only(path):
        raise ValidationError(
            "IMMUTABLE_OUTPUT_PERMISSIONS",
            location,
            "content-addressed output is not read-only after publication",
        )
    _reject_link_chain(path, location)


def _write_immutable_bytes(destination: Path, content: bytes) -> None:
    """Create one immutable-by-convention file and verify its final bytes."""

    destination.parent.mkdir(parents=True, exist_ok=True)
    _reject_link_chain(destination.parent, "evidenceCas")
    if destination.exists():
        existing = _read_regular_snapshot(
            destination,
            location="evidenceCas",
            maximum=max(len(content), 1),
        )
        if existing != content:
            raise ValidationError(
                "IMMUTABLE_OUTPUT_CONFLICT",
                "evidenceCas",
                "existing content-addressed evidence differs",
            )
        _seal_read_only(destination, "evidenceCas")
        return
    temporary = destination.parent / (
        f".{destination.name}.{os.getpid()}.{uuid.uuid4().hex}.tmp"
    )
    try:
        with temporary.open("xb") as target:
            target.write(content)
            target.flush()
            os.fsync(target.fileno())
        try:
            os.link(temporary, destination)
        except FileExistsError:
            pass
        except OSError:
            try:
                with destination.open("xb") as target:
                    target.write(content)
                    target.flush()
                    os.fsync(target.fileno())
            except FileExistsError:
                pass
    finally:
        try:
            temporary.unlink()
        except FileNotFoundError:
            pass
    final = _read_regular_snapshot(
        destination,
        location="evidenceCas",
        maximum=max(len(content), 1),
    )
    if final != content:
        raise ValidationError(
            "IMMUTABLE_OUTPUT_CONFLICT",
            "evidenceCas",
            "published content-addressed evidence differs",
        )
    _seal_read_only(destination, "evidenceCas")


def snapshot_real_evidence(
    root: Path,
    record: ValidatedCellEvidence,
    probes: Mapping[str, ValidatedProbe],
) -> ValidatedCellEvidence:
    """Copy a fully verified real bundle into a complete content-addressed snapshot."""

    if record.evidence_kind != "real":
        return record
    if (
        record.attestation_payload is None
        or record.attestation_digest is None
        or record.attestation_bytes is None
        or record.signature_bytes is None
    ):
        raise ValidationError(
            "ATTESTATION_REQUIRED", "evidenceCas", "real evidence lacks its signed attestation"
        )
    referenced_probes: list[ValidatedProbe] = []
    for reference in record.payload["probeReferences"]:
        probe = probes.get(str(reference["probeId"]))
        if probe is None:
            raise ValidationError(
                "PROBE_REFERENCE_MISSING", "evidenceCas", "snapshot probe is unavailable"
            )
        referenced_probes.append(probe)
    signature_digest = sha256_bytes(record.signature_bytes)
    snapshot_manifest: Mapping[str, Any] = {
        "schema": SNAPSHOT_SCHEMA,
        "candidateDigest": record.payload["candidateDigest"],
        "cellId": record.cell_id,
        "transport": record.transport,
        "cellEvidenceDigest": record.cell_evidence_digest,
        "evidencePackageDigest": record.evidence_package_digest,
        "attestationDigest": record.attestation_digest,
        "signatureDigest": signature_digest,
        "files": [
            {
                "path": artifact.relative_path,
                "digest": artifact.digest,
                "size": artifact.size,
                "mediaType": artifact.media_type,
            }
            for artifact in sorted(
                record.evidence_artifacts, key=lambda item: item.relative_path
            )
        ],
        "probes": [
            {"probeId": probe.probe_id, "probeDigest": probe.probe_digest}
            for probe in sorted(referenced_probes, key=lambda item: item.probe_id)
        ],
    }
    snapshot_digest = sha256_bytes(canonical_bytes(snapshot_manifest))
    directory = root / "sha256" / snapshot_digest.removeprefix("sha256:")
    _reject_link_chain(root, "evidenceCas")
    directory.mkdir(parents=True, exist_ok=True)
    _reject_link_chain(directory, "evidenceCas")
    _write_immutable_bytes(
        directory / "manifest.json", canonical_bytes(snapshot_manifest) + b"\n"
    )
    _write_immutable_bytes(
        directory / "cell-evidence.json", canonical_bytes(record.payload) + b"\n"
    )
    for artifact in record.evidence_artifacts:
        destination = directory / "files" / Path(*PurePosixPath(artifact.relative_path).parts)
        _write_immutable_bytes(destination, artifact.content)
    for probe in referenced_probes:
        _write_immutable_bytes(
            directory
            / "probes"
            / f"{probe.probe_digest.removeprefix('sha256:')}.json",
            probe.canonical_payload + b"\n",
        )
    _write_immutable_bytes(
        directory / "attestation.json", record.attestation_bytes + b"\n"
    )
    _write_immutable_bytes(directory / "attestation.sig", record.signature_bytes)
    child_directories = sorted(
        (item for item in directory.rglob("*") if item.is_dir()),
        key=lambda item: len(item.parts),
        reverse=True,
    )
    for child in child_directories:
        _seal_read_only(child, "evidenceCas")
    _seal_read_only(directory, "evidenceCas")
    return dataclasses.replace(
        record,
        snapshot_digest=snapshot_digest,
        snapshot_path=directory.as_posix(),
    )


def _write_content_addressed(root: Path, name: str, payload: Mapping[str, Any]) -> tuple[Path, str]:
    _reject_link_chain(root, "output")
    payload_digest = sha256_bytes(canonical_bytes(payload))
    digest_hex = payload_digest.removeprefix("sha256:")
    directory = root / "sha256" / digest_hex
    directory.mkdir(parents=True, exist_ok=True)
    _reject_link_chain(directory, "output")
    envelope = {
        "schema": OUTPUT_ENVELOPE_SCHEMA,
        "contentDigest": payload_digest,
        "payload": payload,
    }
    encoded = json.dumps(
        envelope,
        sort_keys=True,
        indent=2,
        ensure_ascii=False,
        allow_nan=False,
    ).encode("utf-8") + b"\n"
    _scan_secret_bytes(encoded, "output")
    destination = directory / name
    _write_immutable_bytes(destination, encoded)
    _seal_read_only(directory, "output")
    return destination, payload_digest


def _parse_args(argv: Sequence[str] | None) -> argparse.Namespace:
    script = Path(__file__).absolute()
    repo_root = script.parents[2]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--matrix", default="G1", choices=("G1",))
    parser.add_argument("--candidate", type=Path, default=script.with_name("candidate.json"))
    parser.add_argument(
        "--probe",
        action="append",
        default=[],
        type=Path,
        help="Pre-collected spacesuit.wp001.probe/v2 JSON. Repeatable.",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=script.parent / "out" / "package",
        help="Root for immutable content-addressed WP-001 package reports.",
    )
    parser.add_argument(
        "--gate-output",
        type=Path,
        default=script.parent / "out" / "g1",
        help="Root for immutable content-addressed G1 candidate reports.",
    )
    parser.set_defaults(
        production_root=repo_root / "tests" / "evidence" / "remote",
        fixture_roots=(script.parent / "fixtures",),
        diagnostic_roots=(
            repo_root / "tests" / "evidence" / "remote" / "diagnostics",
            script.parent / "diagnostics",
        ),
    )
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    args = _parse_args(argv)
    try:
        candidate, candidate_digest = _load_candidate(args.candidate)
    except ValidationError as exc:
        print(
            json.dumps(
                {"schema": "spacesuit.wp001.result/v1", "status": "failed", "finding": exc.safe_finding()},
                sort_keys=True,
            )
        )
        return 1

    probe_paths, cell_evidence_paths, errors = discover_evidence_paths(
        args.production_root,
        args.fixture_roots,
        tuple(args.probe),
        tuple(args.diagnostic_roots),
    )
    validated_probes: list[ValidatedProbe] = []
    for path in probe_paths:
        try:
            validated_probes.append(
                validate_probe(path, candidate, candidate_digest, args.production_root)
            )
        except ValidationError as exc:
            errors.append(exc)
    validated_evidence: list[ValidatedCellEvidence] = []
    for path in cell_evidence_paths:
        try:
            validated_evidence.append(
                validate_cell_evidence(path, candidate, candidate_digest, args.production_root)
            )
        except ValidationError as exc:
            errors.append(exc)
    errors.extend(cross_validate_references(validated_evidence, validated_probes))

    if not errors:
        probes_by_id = {probe.probe_id: probe for probe in validated_probes}
        snapshotted: list[ValidatedCellEvidence] = []
        try:
            for record in validated_evidence:
                snapshotted.append(
                    snapshot_real_evidence(
                        args.output / "evidence-cas", record, probes_by_id
                    )
                )
            validated_evidence = snapshotted
        except ValidationError as exc:
            errors.append(exc)

    discovery = discover_local_capabilities()
    package_payload, gate_payload = build_reports(
        candidate,
        candidate_digest,
        validated_evidence,
        validated_probes,
        discovery,
        errors,
    )
    try:
        _package_path, package_digest = _write_content_addressed(
            args.output, "package.json", package_payload
        )
        _gate_path, gate_digest = _write_content_addressed(
            args.gate_output, "candidate.json", gate_payload
        )
    except ValidationError as exc:
        print(
            json.dumps(
                {"schema": "spacesuit.wp001.result/v1", "status": "failed", "finding": exc.safe_finding()},
                sort_keys=True,
            )
        )
        return 1

    status_value = str(package_payload["status"])
    print(
        json.dumps(
            {
                "schema": "spacesuit.wp001.result/v1",
                "status": status_value,
                "candidateDigest": candidate_digest,
                "packageReportDigest": package_digest,
                "g1CandidateDigest": gate_digest,
                "requiredCells": [
                    {"cellId": cell["cellId"], "status": cell["status"]}
                    for cell in package_payload["cells"]
                ],
            },
            sort_keys=True,
        )
    )
    if status_value == "passed":
        return 0
    if status_value == "failed":
        return 1
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
