"""Build the fixed Linux payload for a native release package (WP-022).

Runs only during release assembly. Outputs are disposable Cargo caches and one
data-only JSON bundle; it installs no host executable or persistent service.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tomllib


BUNDLE_LIMIT = 16 * 1024 * 1024
TARGETS = [("x86-64", "amd64", 62), ("aarch64", "arm64", 183)]
# Pin each Linux manifest so a single Docker daemon can pull both builders.
RUST_BUILDER_DIGESTS = {
    "amd64": "sha256:f591aca0861d3f65e216266d3fbc12a79985c6dce9f07c36ce18fe6f32eb8bfa",
    "arm64": "sha256:a0112df77ceac6c8b3d3d9717aa1cd7da88ff8c6ca26a2eec979fe208bf10cfa",
}
ARTIFACTS = {
    "spacesuit-collaboration-worker": (0o500, BUNDLE_LIMIT),
    "spacesuit-collaborate": (0o555, 2 * 1024 * 1024),
    "SKILL.md": (0o444, 32 * 1024),
}


def closed_object(value, keys):
    if not isinstance(value, dict) or set(value) != set(keys):
        raise ValueError("unexpected bundle fields")


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate bundle field")
        result[key] = value
    return result


def verify_elf(data, machine):
    if (len(data) < 64 or data[:6] != b"\x7fELF\x02\x01"
            or struct.unpack_from("<H", data, 18)[0] != machine):
        raise ValueError("payload is not the selected Linux ELF architecture")
    phoff = struct.unpack_from("<Q", data, 32)[0]
    phsize, phcount = struct.unpack_from("<HH", data, 54)
    if phoff < 64 or phsize < 56 or phcount == 0 or phoff + phsize * phcount > len(data):
        raise ValueError("invalid ELF program headers")
    if any(struct.unpack_from("<I", data, phoff + i * phsize)[0] == 3 for i in range(phcount)):
        raise ValueError("payload requires a dynamic loader")


def verify_bundle(bundle, version):
    closed_object(bundle, ["manifest", "files"])
    manifest = bundle["manifest"]
    closed_object(manifest, ["version", "release_version", "targets"])
    if type(manifest["version"]) is not int or manifest["version"] != 1 or manifest["release_version"] != version:
        raise ValueError("incompatible bundle version")
    targets, files = manifest["targets"], bundle["files"]
    if not isinstance(targets, list) or len(targets) != 2 or not isinstance(files, list) or len(files) != 6:
        raise ValueError("expected exactly two targets and six files")
    expected, seen_targets = {}, set()
    machines = {architecture: machine for architecture, _, machine in TARGETS}
    for target in targets:
        closed_object(target, ["architecture", "artifacts"])
        architecture, artifacts = target["architecture"], target["artifacts"]
        if not isinstance(architecture, str) or architecture not in machines or architecture in seen_targets:
            raise ValueError("unknown or duplicate architecture")
        seen_targets.add(architecture)
        if not isinstance(artifacts, list) or len(artifacts) != len(ARTIFACTS):
            raise ValueError("expected exactly three artifacts")
        for artifact in artifacts:
            closed_object(artifact, ["name", "sha256", "bytes", "mode"])
            name = artifact["name"]
            if not isinstance(name, str) or name not in ARTIFACTS or (architecture, name) in expected:
                raise ValueError("unknown or duplicate artifact")
            mode, maximum = ARTIFACTS[name]
            if (type(artifact["mode"]) is not int or artifact["mode"] != mode
                    or type(artifact["bytes"]) is not int or not 0 < artifact["bytes"] <= maximum):
                raise ValueError("invalid artifact mode or size")
            expected[architecture, name] = artifact
    for file in files:
        closed_object(file, ["architecture", "name", "data"])
        if not isinstance(file["architecture"], str) or not isinstance(file["name"], str):
            raise ValueError("invalid file identity")
        artifact = expected.pop((file["architecture"], file["name"]), None)
        if artifact is None:
            raise ValueError("unexpected or duplicate file")
        data = file["data"]
        if not isinstance(data, str) or len(data) != 4 * ((artifact["bytes"] + 2) // 3):
            raise ValueError("invalid encoded file size")
        data = base64.b64decode(data, validate=True)
        if (base64.b64encode(data).decode("ascii") != file["data"]
                or len(data) != artifact["bytes"] or hashlib.sha256(data).hexdigest() != artifact["sha256"]):
            raise ValueError("artifact integrity mismatch")
        if file["name"] != "SKILL.md":
            verify_elf(data, machines[file["architecture"]])


def build_target(repository, platform):
    """Build one fixed target; CI calls this on the matching native runner."""
    if platform not in {entry[1] for entry in TARGETS}:
        raise ValueError("unknown build platform")
    with (repository / "rust-toolchain.toml").open("rb") as stream:
        toolchain = tomllib.load(stream)["toolchain"]["channel"]
    cache = repository / "target" / "collaboration"
    registry, build = cache / "registry", cache / platform
    registry.mkdir(parents=True, exist_ok=True)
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
        "--env", "CARGO_PROFILE_RELEASE_OPT_LEVEL=s",
        "--env", "CARGO_PROFILE_RELEASE_LTO=thin",
        "--env", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1",
        f"rust:{toolchain}-alpine@{RUST_BUILDER_DIGESTS[platform]}",
        "cargo", "build", "--locked", "--release",
        "--package", "spacesuit-collaboration", "--bins",
    ], check=True)


def source_binding(repository, encoded):
    """The producer passes this value separately from the untrusted payload."""
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repository).strip()
    if len(revision) not in (40, 64) or any(c not in b"0123456789abcdef" for c in revision):
        raise ValueError("invalid collaboration source revision")
    return hashlib.sha256(revision + b"\0" + encoded).hexdigest()


def require_binding(repository, encoded):
    expected = os.environ.get("SPACESUIT_COLLABORATION_BINDING")
    if not expected or expected != source_binding(repository, encoded):
        raise ValueError("expected the trusted bundle binding for this revision")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path)
    input_mode = parser.add_mutually_exclusive_group()
    input_mode.add_argument("--source-bundle", type=Path, help="Verify and use a bundle built from the same release revision")
    input_mode.add_argument("--assemble-only", action="store_true",
                            help="Verify and package both fixed targets already built from this revision in target/collaboration")
    args = parser.parse_args()
    repository = Path(__file__).resolve().parents[2]
    def source_fingerprint():
        inputs = [repository / name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "packaging/collaboration/SKILL.md"]]
        for crate in ["spacesuit-collaboration", "spacesuit-collaboration-protocol",
                      "spacesuit-radio", "spacesuit-core", "spacesuit-agent-session"]:
            inputs += [p for p in (repository / "crates" / crate).rglob("*") if p.is_file()]
        return hashlib.sha256(b"".join(str(p.relative_to(repository)).encode() + p.read_bytes() for p in sorted(inputs))).digest()
    original_source = source_fingerprint()
    output = args.output.resolve()
    if output.exists():
        parser.error("the output bundle already exists")
    with (repository / "Cargo.toml").open("rb") as stream:
        version = tomllib.load(stream)["workspace"]["package"]["version"]
    if args.source_bundle:
        with args.source_bundle.open("rb") as stream:
            encoded = stream.read(BUNDLE_LIMIT + 1)
        if len(encoded) > BUNDLE_LIMIT:
            raise ValueError("payload bundle exceeds 16 MiB")
        require_binding(repository, encoded)
        bundle = json.loads(encoded, object_pairs_hook=unique_object)
        verify_bundle(bundle, version)
        write_bundle(bundle, output)
        return
    cache = repository / "target" / "collaboration"
    targets, files = [], []
    for architecture, platform, machine in TARGETS:
        if not args.assemble_only:
            build_target(repository, platform)
        build = cache / platform
        artifacts = []
        for name, (mode, maximum) in ARTIFACTS.items():
            source = (repository / "packaging" / "collaboration" / name
                      if name == "SKILL.md" else build / "release" / name)
            data = source.read_bytes()
            if not 0 < len(data) <= maximum:
                raise ValueError(f"{architecture}/{name} exceeds its artifact budget")
            if name != "SKILL.md":
                verify_elf(data, machine)
            artifacts.append({"name": name, "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data), "mode": mode})
            files.append({"architecture": architecture, "name": name, "data": base64.b64encode(data).decode("ascii")})
        targets.append({"architecture": architecture, "artifacts": artifacts})
    bundle = {"manifest": {"version": 1, "release_version": version, "targets": targets}, "files": files}
    if source_fingerprint() != original_source:
        raise ValueError("collaboration source changed during release assembly")
    verify_bundle(bundle, version)
    write_bundle(bundle, output)
    binding = source_binding(repository, output.read_bytes())
    print(f"SPACESUIT_COLLABORATION_BINDING={binding}")
    if job_output := os.environ.get("GITHUB_OUTPUT"):
        with open(job_output, "a", encoding="utf-8") as stream:
            print(f"binding={binding}", file=stream)


def write_bundle(bundle, output):
    encoded = json.dumps(bundle, separators=(",", ":")).encode("utf-8")
    if len(encoded) > BUNDLE_LIMIT:
        raise ValueError("payload bundle exceeds 16 MiB")
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("xb") as stream:
        stream.write(encoded)
    print(json.dumps({"bundleBytes": len(encoded), "targets": bundle["manifest"]["targets"]}))


if __name__ == "__main__":
    main()
