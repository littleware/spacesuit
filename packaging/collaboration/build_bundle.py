"""Build the fixed Linux payload for a native release package (WP-022).

Runs only during release assembly. Outputs are disposable Cargo caches and one
data-only JSON bundle; it installs no host executable or persistent service.
"""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import tomllib


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    repository = Path(__file__).resolve().parents[2]
    def source_fingerprint():
        inputs = [repository / name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "packaging/collaboration/SKILL.md"]]
        for crate in ["spacesuit-collaboration", "spacesuit-collaboration-protocol"]:
            inputs += [p for p in (repository / "crates" / crate).rglob("*") if p.is_file()]
        return hashlib.sha256(b"".join(str(p.relative_to(repository)).encode() + p.read_bytes() for p in sorted(inputs))).digest()
    original_source = source_fingerprint()
    output = args.output.resolve()
    if output.exists():
        parser.error("the output bundle already exists")
    with (repository / "Cargo.toml").open("rb") as stream:
        version = tomllib.load(stream)["workspace"]["package"]["version"]
    with (repository / "rust-toolchain.toml").open("rb") as stream:
        toolchain = tomllib.load(stream)["toolchain"]["channel"]
    cache = repository / "target" / "collaboration"
    registry = cache / "registry"
    registry.mkdir(parents=True, exist_ok=True)
    targets, files = [], []
    for architecture, platform, machine in [("x86-64", "amd64", 62), ("aarch64", "arm64", 183)]:
        build = cache / platform
        build.mkdir(parents=True, exist_ok=True)
        subprocess.run([
            "docker", "run", "--rm", "--label", "spacesuit.build=collaboration",
            "--platform", f"linux/{platform}",
            "--mount", f"type=bind,source={repository},target=/source,readonly",
            "--mount", f"type=bind,source={build},target=/build",
            "--mount", f"type=bind,source={registry},target=/usr/local/cargo/registry",
            "--workdir", "/source", "--env", "CARGO_TARGET_DIR=/build",
            "--env", f"RUSTUP_TOOLCHAIN={toolchain}",
            "--env", "CARGO_PROFILE_RELEASE_STRIP=symbols",
            "--env", "CARGO_PROFILE_RELEASE_LTO=thin",
            "--env", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1",
            f"rust:{toolchain}-alpine", "cargo", "build", "--locked", "--release",
            "--package", "spacesuit-collaboration", "--bins",
        ], check=True)
        artifacts = []
        for name, mode, maximum in [
            ("spacesuit-collaboration-worker", 0o500, 3 * 1024 * 1024),
            ("spacesuit-collaborate", 0o555, 2 * 1024 * 1024),
            ("SKILL.md", 0o444, 32 * 1024),
        ]:
            source = (repository / "packaging" / "collaboration" / name
                      if name == "SKILL.md" else build / "release" / name)
            data = source.read_bytes()
            if not 0 < len(data) <= maximum:
                raise ValueError(f"{architecture}/{name} exceeds its artifact budget")
            if name != "SKILL.md":
                if data[:6] != b"\x7fELF\x02\x01" or struct.unpack_from("<H", data, 18)[0] != machine:
                    raise ValueError("payload is not the selected Linux ELF architecture")
                phoff = struct.unpack_from("<Q", data, 32)[0]
                phsize, phcount = struct.unpack_from("<HH", data, 54)
                if phsize < 56 or phoff + phsize * phcount > len(data):
                    raise ValueError("invalid ELF program headers")
                if any(struct.unpack_from("<I", data, phoff + i * phsize)[0] == 3 for i in range(phcount)):
                    raise ValueError("payload requires a dynamic loader")
            artifacts.append({"name": name, "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data), "mode": mode})
            files.append({"architecture": architecture, "name": name, "data": base64.b64encode(data).decode("ascii")})
        targets.append({"architecture": architecture, "artifacts": artifacts})
    bundle = {"manifest": {"version": 1, "release_version": version, "targets": targets}, "files": files}
    if source_fingerprint() != original_source:
        raise ValueError("collaboration source changed during release assembly")
    encoded = json.dumps(bundle, separators=(",", ":")).encode("utf-8")
    if len(encoded) > 16 * 1024 * 1024:
        raise ValueError("payload bundle exceeds 16 MiB")
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("xb") as stream:
        stream.write(encoded)
    print(json.dumps({"bundleBytes": len(encoded), "targets": targets}))


if __name__ == "__main__":
    main()
