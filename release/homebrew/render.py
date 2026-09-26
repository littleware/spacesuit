#!/usr/bin/env python3
"""Render the tap formula from verified GitHub release metadata; perform no I/O to GitHub."""

import argparse
import json
from pathlib import Path
import re
import sys


def render(repository, version, revision, release, private=False, unsigned_precheck=False):
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repository):
        raise ValueError("invalid release repository")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.-]+)?", version):
        raise ValueError("invalid package version")
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("a full frozen source revision is required")
    tag = f"homebrew-test-{revision[:12]}" if unsigned_precheck else f"v{version}"
    if not isinstance(release, dict) or release.get("tag_name") != tag:
        raise ValueError("release tag does not match the package version")
    if unsigned_precheck and (not private or release.get("prerelease") is not True
                              or release.get("draft") is not False):
        raise ValueError("unsigned packages require an explicitly private published test prerelease")
    assets = release.get("assets")
    if not isinstance(assets, list) or not all(isinstance(asset, dict) for asset in assets):
        raise ValueError("release assets are missing or invalid")

    values = {
        "REPOSITORY": repository,
        "VERSION": f"{version}-pre.{revision[:12]}" if unsigned_precheck else version,
        "PRODUCT_VERSION": version,
        "REVISION": revision,
        "DOWNLOAD_SUPPORT": 'require_relative "../lib/github_private_repo"\n' if private else "",
        "DOWNLOAD_STRATEGY": ", using: GitHubPrivateRepositoryDownloadStrategy" if private else "",
        "TRUST_CAVEAT": "Unsigned private test build; signing and notarization are deferred. " if unsigned_precheck else "",
    }
    for architecture, prefix in (("arm64", "ARM"), ("x86_64", "INTEL")):
        suffix = "-unsigned-precheck" if unsigned_precheck else ""
        name = f"spacesuit-{version}-macos-{architecture}{suffix}.dmg"
        matches = [asset for asset in assets if asset.get("name") == name]
        if len(matches) != 1:
            raise ValueError(f"expected exactly one uploaded {architecture} release DMG")
        asset = matches[0]
        if (type(asset.get("id")) is not int or asset["id"] <= 0
                or type(asset.get("size")) is not int or asset["size"] <= 0
                or asset.get("state") != "uploaded"):
            raise ValueError(f"invalid {architecture} asset identity or upload state")
        digest = asset.get("digest")
        if not isinstance(digest, str) or not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
            raise ValueError(f"missing {architecture} asset SHA-256")
        api_url = f"https://api.github.com/repos/{repository}/releases/assets/{asset['id']}"
        public_url = f"https://github.com/{repository}/releases/download/{tag}/{name}"
        if asset.get("url") != api_url or asset.get("browser_download_url") != public_url:
            raise ValueError(f"{architecture} asset URL does not match the release identity")
        values[f"{prefix}_URL"] = api_url if private else public_url
        values[f"{prefix}_SHA256"] = digest.removeprefix("sha256:")

    formula = Path(__file__).with_name("spacesuit.rb.in").read_text(encoding="utf-8")
    for key, value in values.items():
        formula = formula.replace(f"@{key}@", value)
    return formula


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--release-json", type=Path, required=True)
    parser.add_argument("--private", action="store_true")
    parser.add_argument("--unsigned-precheck", action="store_true")
    args = parser.parse_args()
    try:
        release = json.loads(args.release_json.read_text(encoding="utf-8"))
        formula = render(args.repository, args.version, args.revision, release, args.private, args.unsigned_precheck)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Homebrew formula could not be rendered: {error}\n")
    sys.stdout.write(formula)


if __name__ == "__main__":
    main()
