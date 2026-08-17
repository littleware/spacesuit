#!/usr/bin/env python3
"""Detached SSH attestation verification for the WP-001 evidence verifier.

Only a fixed, platform-owned ``ssh-keygen`` executable may be launched.  The
caller supplies already-canonicalized, domain-separated bytes and a pinned
owner identity.  No private key material is used by this module.
"""

from __future__ import annotations

import base64
import ctypes
import hashlib
import os
import stat
import struct
import subprocess
import tempfile
from pathlib import Path, PureWindowsPath
from typing import Mapping


ATTESTATION_NAMESPACE = "spacesuit.wp001.g1.v2"
MAX_SIGNATURE_BYTES = 64 * 1024
MAX_TOOL_OUTPUT_BYTES = 64 * 1024
SSHSIG_HEADER = b"-----BEGIN SSH SIGNATURE-----"
SSHSIG_FOOTER = b"-----END SSH SIGNATURE-----"
SSHSIG_LINE_WIDTH = 70


class AttestationError(Exception):
    """A stable attestation verification failure."""


def ssh_public_key_fingerprint(public_key: str) -> str:
    """Return the OpenSSH SHA-256 fingerprint for one Ed25519 public key."""

    fields = public_key.strip().split()
    if len(fields) != 2 or fields[0] != "ssh-ed25519":
        raise AttestationError("owner public key must be one canonical ssh-ed25519 key")
    try:
        blob = base64.b64decode(fields[1], validate=True)
    except (ValueError, base64.binascii.Error) as exc:
        raise AttestationError("owner public key is not valid base64") from exc
    if len(blob) < 4:
        raise AttestationError("owner public key blob is truncated")
    algorithm_size = struct.unpack(">I", blob[:4])[0]
    algorithm_end = 4 + algorithm_size
    if algorithm_end > len(blob) or blob[4:algorithm_end] != b"ssh-ed25519":
        raise AttestationError("owner public key blob is not Ed25519")
    encoded = base64.b64encode(hashlib.sha256(blob).digest()).decode("ascii").rstrip("=")
    return "SHA256:" + encoded


def canonical_sshsig(signature: bytes) -> bytes:
    """Validate and return one exact LF-only OpenSSH armored signature."""

    if not isinstance(signature, bytes) or not signature:
        raise AttestationError("detached signature must be nonempty bytes")
    if len(signature) > MAX_SIGNATURE_BYTES:
        raise AttestationError("detached signature size is outside the accepted bound")
    try:
        signature.decode("ascii")
    except UnicodeError as exc:
        raise AttestationError("detached signature armor must be ASCII") from exc
    if b"\r" in signature or not signature.endswith(b"\n"):
        raise AttestationError("detached signature must use canonical LF line endings")
    lines = signature.split(b"\n")
    if (
        len(lines) < 4
        or lines[0] != SSHSIG_HEADER
        or lines[-2] != SSHSIG_FOOTER
        or lines[-1] != b""
    ):
        raise AttestationError("detached signature has noncanonical armor boundaries")
    body_lines = lines[1:-2]
    if not body_lines or any(not line for line in body_lines):
        raise AttestationError("detached signature has an empty armor body")
    if any(len(line) != SSHSIG_LINE_WIDTH for line in body_lines[:-1]):
        raise AttestationError("detached signature armor wrapping is noncanonical")
    if not 1 <= len(body_lines[-1]) <= SSHSIG_LINE_WIDTH:
        raise AttestationError("detached signature armor wrapping is noncanonical")
    encoded = b"".join(body_lines)
    try:
        decoded = base64.b64decode(encoded, validate=True)
    except (ValueError, base64.binascii.Error) as exc:
        raise AttestationError("detached signature armor is not canonical base64") from exc
    if not decoded.startswith(b"SSHSIG"):
        raise AttestationError("detached signature does not contain one SSHSIG payload")
    if len(decoded) < 10 or struct.unpack(">I", decoded[6:10])[0] != 1:
        raise AttestationError("detached signature has an unsupported SSHSIG envelope")
    offset = 10
    fields: list[bytes] = []
    for _ in range(5):
        if offset + 4 > len(decoded):
            raise AttestationError("detached signature SSHSIG envelope is truncated")
        field_size = struct.unpack(">I", decoded[offset : offset + 4])[0]
        offset += 4
        if field_size > len(decoded) - offset:
            raise AttestationError("detached signature SSHSIG envelope is truncated")
        fields.append(decoded[offset : offset + field_size])
        offset += field_size
    if offset != len(decoded):
        raise AttestationError("detached signature contains extra SSHSIG payload bytes")
    public_key, namespace, reserved, hash_algorithm, ssh_signature = fields
    if not public_key or not namespace or reserved or not hash_algorithm or not ssh_signature:
        raise AttestationError("detached signature SSHSIG fields are noncanonical")
    canonical_body = base64.b64encode(decoded)
    canonical_lines = [
        canonical_body[index : index + SSHSIG_LINE_WIDTH]
        for index in range(0, len(canonical_body), SSHSIG_LINE_WIDTH)
    ]
    canonical = b"\n".join([SSHSIG_HEADER, *canonical_lines, SSHSIG_FOOTER, b""])
    if canonical != signature:
        raise AttestationError("detached signature armor is not in its unique canonical form")
    return canonical


def _windows_system_directories() -> tuple[str, ...]:
    """Return the actual Windows system and Windows directories via Win32."""

    if os.name != "nt":
        return ()
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

    def read(function_name: str) -> str:
        function = getattr(kernel32, function_name)
        function.argtypes = [ctypes.c_wchar_p, ctypes.c_uint]
        function.restype = ctypes.c_uint
        size = 32768
        buffer = ctypes.create_unicode_buffer(size)
        length = function(buffer, size)
        if length == 0 or length >= size:
            raise AttestationError("Windows system directory discovery failed")
        return buffer.value

    return read("GetSystemDirectoryW"), read("GetWindowsDirectoryW")


def windows_ssh_keygen_candidates(
    system_directory: str, windows_directory: str
) -> tuple[PureWindowsPath, ...]:
    """Build trusted OpenSSH paths without assuming a system-drive letter."""

    return (
        PureWindowsPath(system_directory) / "OpenSSH" / "ssh-keygen.exe",
        PureWindowsPath(windows_directory)
        / "System32"
        / "OpenSSH"
        / "ssh-keygen.exe",
    )


def _fixed_executable(path: Path) -> bool:
    try:
        info = path.lstat()
    except OSError:
        return False
    if not path.is_file() or path.is_symlink():
        return False
    attributes = getattr(info, "st_file_attributes", 0)
    reparse = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0)
    return not bool(reparse and attributes & reparse)


def trusted_ssh_keygen() -> Path:
    """Locate ssh-keygen only at a fixed operating-system or Git install path."""

    if os.name == "nt":
        system_directory, windows_directory = _windows_system_directories()
        candidates = tuple(
            Path(str(item))
            for item in windows_ssh_keygen_candidates(
                system_directory, windows_directory
            )
        )
    else:
        candidates = (
            Path("/usr/bin/ssh-keygen"),
            Path("/bin/ssh-keygen"),
            Path("/opt/homebrew/bin/ssh-keygen"),
        )
    for candidate in candidates:
        if _fixed_executable(candidate):
            return candidate
    raise AttestationError("a trusted fixed-path ssh-keygen executable is unavailable")


def _scrubbed_environment(executable: Path, temporary_root: Path) -> dict[str, str]:
    environment = {
        "PATH": str(executable.parent),
        "LANG": "C",
        "LC_ALL": "C",
    }
    if os.name == "nt":
        system_directory, windows_directory = _windows_system_directories()
        system_drive = PureWindowsPath(windows_directory).drive
        environment.update(
            {
                "SYSTEMROOT": windows_directory,
                "WINDIR": windows_directory,
                "SYSTEMDRIVE": system_drive,
                "TEMP": str(temporary_root),
                "TMP": str(temporary_root),
            }
        )
        # Windows OpenSSH requires a small amount of account and installation
        # context even for public-key-only verification.  Copy only this fixed
        # non-secret allowlist, never the caller's complete environment.
        for name in (
            "USERPROFILE",
            "HOMEDRIVE",
            "HOMEPATH",
            "USERNAME",
            "USERDOMAIN",
            "APPDATA",
            "LOCALAPPDATA",
            "PROGRAMDATA",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "PROGRAMW6432",
            "OS",
            "COMSPEC",
            "PATHEXT",
            "PROCESSOR_ARCHITECTURE",
        ):
            if name in os.environ:
                environment[name] = os.environ[name]
    return environment


def verify_detached_signature(
    payload: bytes,
    signature: bytes,
    trust: Mapping[str, str],
) -> None:
    """Verify an SSHSIG signature over canonical payload bytes.

    ``trust`` must contain ``publicKey``, ``fingerprint``, ``principal``, and
    ``namespace``.  All are checked before the external verifier is invoked.
    """

    public_key = trust.get("publicKey", "")
    fingerprint = trust.get("fingerprint", "")
    principal = trust.get("principal", "")
    namespace = trust.get("namespace", "")
    if namespace != ATTESTATION_NAMESPACE:
        raise AttestationError("attestation namespace differs from the frozen domain")
    if not principal or any(char.isspace() for char in principal):
        raise AttestationError("attestation principal is invalid")
    if ssh_public_key_fingerprint(public_key) != fingerprint:
        raise AttestationError("owner public-key fingerprint does not match the pinned key")
    signature_size = len(signature)
    if signature_size <= 0 or signature_size > MAX_SIGNATURE_BYTES:
        raise AttestationError("detached signature size is outside the accepted bound")
    signature = canonical_sshsig(signature)

    executable = trusted_ssh_keygen()
    with tempfile.TemporaryDirectory(prefix="spacesuit-wp001-verify-") as temporary:
        temporary_root = Path(temporary)
        allowed_signers = temporary_root / "allowed_signers"
        signature_path = temporary_root / "attestation.sig"
        stdout_path = temporary_root / "stdout"
        stderr_path = temporary_root / "stderr"
        allowed_signers.write_text(
            f"{principal} {public_key}\n",
            encoding="utf-8",
            newline="\n",
        )
        signature_path.write_bytes(signature)
        try:
            with stdout_path.open("xb") as stdout, stderr_path.open("xb") as stderr:
                result = subprocess.run(
                    [
                        str(executable),
                        "-Y",
                        "verify",
                        "-f",
                        str(allowed_signers),
                        "-I",
                        principal,
                        "-n",
                        namespace,
                        "-s",
                        str(signature_path.absolute()),
                    ],
                    input=payload,
                    stdout=stdout,
                    stderr=stderr,
                    check=False,
                    timeout=10,
                    shell=False,
                    env=_scrubbed_environment(executable, temporary_root),
                    cwd=temporary_root,
                )
        except (OSError, subprocess.TimeoutExpired) as exc:
            raise AttestationError("trusted SSH signature verification could not complete") from exc
        try:
            output_size = stdout_path.stat().st_size + stderr_path.stat().st_size
        except OSError as exc:
            raise AttestationError("SSH verifier output could not be measured") from exc
        if output_size > MAX_TOOL_OUTPUT_BYTES:
            raise AttestationError("SSH verifier output exceeded its fixed bound")
        if result.returncode != 0:
            raise AttestationError("detached owner signature is invalid")
