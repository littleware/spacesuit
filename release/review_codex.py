"""Check the upstream workspace report for the explicit Spacesuit 0.1.0 release pin."""
import hashlib
import json
from pathlib import Path
import sys


# These five values are emitted together by codex_inputs.py.
REVIEWED = {
    "release": "tags/rust-v0.179.0",
    "commit": "def35dcf1e9d26e96d542cbe87d9db15d088cb6b",
    "amd64": "sha256:415bdd1152999b6d54c36986fb8f0b6fcf0ed6dfd1fdeab6f3137273cf1eb3cf",
    "arm64": "sha256:2e03124a73bd05e332fca1d82beccdcdc05890ec3629fba919aa4044bec7d179",
    "lock": "af88d7ec5244c6ccd3f183a347b168540f8d902291fb26b58e24ca347079a18d",
}
WORKSPACE_MATCHES = {
    ("GHSA-3v94-mw7p-v465", "hickory-proto", "0.25.2", "HIGH"),
    ("GHSA-5j98-2g5x-46v6", "hickory-resolver", "0.25.2", "HIGH"),
}


def review(inputs, lock, report):
    if inputs != REVIEWED or hashlib.sha256(lock).hexdigest() != REVIEWED["lock"]:
        raise ValueError("Codex inputs differ from the reviewed release")
    result, = report["Results"]
    if (report["SchemaVersion"] != 2 or result["Target"] != "Cargo.lock"
            or result["Class"] != "lang-pkgs" or result["Type"] != "cargo"):
        raise ValueError("Expected a single Codex Cargo.lock report")
    packages = {(p["Name"], p["Version"]) for p in result["Packages"]}
    if any((name, version) not in packages for _, name, version, _ in WORKSPACE_MATCHES):
        raise ValueError("Incomplete Codex workspace package inventory")
    findings = result.get("Vulnerabilities", [])
    if not isinstance(findings, list):
        raise ValueError("Invalid Codex workspace findings")
    blocked = False
    for item in findings:
        match = (item["VulnerabilityID"], item["PkgName"], item["InstalledVersion"], item["Severity"])
        if match in WORKSPACE_MATCHES:
            print(f"- Reviewed upstream workspace match — {' '.join(match)}")
        else:
            print(f"- Blocked — {' '.join(match)}")
            blocked = True
    if blocked:
        raise ValueError("Unexpected Codex workspace findings block the candidate")


if __name__ == "__main__":
    inputs_file, lock_file, report_file = map(Path, sys.argv[1:])
    inputs = dict(line.split("=", 1) for line in inputs_file.read_text().splitlines())
    print("### Codex 0.179.0 workspace review for Spacesuit 0.1.0")
    print("Binary reachability remains unverified. All artifact checks still apply.\n")
    review(inputs, lock_file.read_bytes(), json.loads(report_file.read_text()))
