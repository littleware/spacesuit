"""Freeze the Linux package hashes and the matching upstream lock before a build."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib


def resolve(requested, fetch):
    tag_pattern = r"rust-v[0-9]+\.[0-9]+\.[0-9]+(?:[+-][0-9A-Za-z.-]+)?"
    if requested != "latest" and not re.fullmatch("tags/" + tag_pattern, requested):
        raise ValueError("invalid Codex release selector")
    release = json.loads(fetch(f"releases/{requested}"))
    tag = release["tag_name"]
    if not re.fullmatch(tag_pattern, tag) or requested not in ("latest", f"tags/{tag}"):
        raise ValueError("unexpected Codex release")
    commit = json.loads(fetch(f"commits/{tag}"))["sha"]
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("invalid upstream commit")
    outputs = {"release": f"tags/{tag}", "commit": commit}
    for arch, target in (("amd64", "x86_64"), ("arm64", "aarch64")):
        name = f"codex-package-{target}-unknown-linux-musl.tar.gz"
        asset, = [a for a in release["assets"] if a["name"] == name]
        url = f"https://github.com/openai/codex/releases/download/{tag}/{name}"
        if asset["browser_download_url"] != url or not re.fullmatch(r"sha256:[0-9a-f]{64}", asset["digest"]):
            raise ValueError("invalid Codex package identity")
        outputs[arch] = asset["digest"]
    lock = fetch(f"contents/codex-rs/Cargo.lock?ref={commit}", raw=True)
    packages = tomllib.loads(lock.decode("utf-8"))["package"]
    if not any(p["name"] == "codex-cli" for p in packages) or not any("checksum" in p for p in packages):
        raise ValueError("incomplete upstream lockfile")
    outputs["lock"] = hashlib.sha256(lock).hexdigest()
    return outputs, lock


def github(endpoint, raw=False):
    args = ["gh", "api", f"repos/openai/codex/{endpoint}"]
    if raw:
        args.extend(["-H", "Accept: application/vnd.github.raw+json"])
    return subprocess.check_output(args, timeout=60)


if __name__ == "__main__":
    values, data = resolve(sys.argv[1], github)
    with Path(sys.argv[2]).open("xb") as stream:
        stream.write(data)
    for key, value in values.items():
        print(f"{key}={value}")
