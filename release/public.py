"""Check one signed release locally. Only the reviewed workflow publishes it.

The signed candidate binds native packages, source, SBOM and all four OCI
indices. This reuses staging's immutable asset checks and never changes access.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import tempfile
from urllib.request import urlopen

import publish
import stage


def frozen_bundle(directory, checksum, revision, candidate):
    assets = stage.local_assets(directory)
    if assets.get("SHA256SUMS", {}).get("digest") != "sha256:" + checksum:
        raise ValueError("Bundle checksum list differs from the reviewed digest")
    expected = publish.checksum_list((directory / "SHA256SUMS").read_bytes())
    if set(assets) != set(expected) | {"SHA256SUMS"} or any(
            assets[name]["digest"] != digest for name, digest in expected.items()):
        raise ValueError("Bundle inventory or bytes differ from the checksum list")
    version = publish.native_packages(directory, revision, expected, signed=True)
    metadata = json.loads((directory / "release.json").read_text())
    if (metadata.get("sourceRevision") != revision or metadata.get("version") != version
            or metadata.get("candidateRun") != candidate
            or type(metadata.get("candidateAttempt")) is not int or metadata["candidateAttempt"] < 1):
        raise ValueError("Release metadata differs from the requested candidate")
    images = metadata.get("images", {})
    if set(images) != set(publish.COMPONENTS) or any(
            not re.fullmatch(r"sha256:[0-9a-f]{64}", digest) for digest in images.values()):
        raise ValueError("All four immutable image indices are required")
    inventory = json.loads((directory / "dependencies.cdx.json").read_text())
    if inventory.get("bomFormat") != "CycloneDX" or not inventory.get("components"):
        raise ValueError("The dependency SBOM is missing or empty")
    return version, metadata, assets


def verify_candidate(repository, revision, metadata):
    run_id, attempt = metadata["candidateRun"], metadata["candidateAttempt"]
    run = publish.api(f"repos/{repository}/actions/runs/{run_id}")
    if (run.get("head_sha") != revision or run.get("head_branch") != "main"
            or run.get("path") != ".github/workflows/release-candidate.yml"
            or run.get("event") != "workflow_dispatch" or run.get("run_attempt") != attempt
            or run.get("status") != "completed" or run.get("conclusion") != "success"):
        raise ValueError("The exact signed candidate attempt must have succeeded on main")
    jobs = publish.api(f"repos/{repository}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100")["jobs"]
    required = {"Signed Windows package", "Signed macOS (macos-15)", "Signed macOS (macos-15-intel)",
                "Assemble and scan every candidate platform", "Freeze signed release bundle"}
    selected = [job for job in jobs if job["name"] in required]
    if len(selected) != len(required) or {job["name"] for job in selected} != required or any(
            job.get("conclusion") != "success" for job in selected):
        raise ValueError("Every signed native, image scan and bundle job must pass")


def verify_provenance(directory, repository, revision, assets):
    for name in assets:
        if name in {"SHA256SUMS", "release-provenance.sigstore.jsonl"}:
            continue
        publish.command("gh", "attestation", "verify", str(directory / name),
                        "--bundle", str(directory / "release-provenance.sigstore.jsonl"),
                        "--repo", repository, "--source-digest", revision,
                        "--source-ref", "refs/heads/main", "--signer-digest", revision,
                        "--signer-workflow", repository + "/.github/workflows/release-candidate.yml",
                        "--deny-self-hosted-runners")


def image_reference(repository, component):
    return f"ghcr.io/{repository.split('/')[0].lower()}/{publish.COMPONENTS[component]}"


def platform_digests(index):
    linux = [m for m in index["manifests"] if m.get("platform", {}).get("os") == "linux"]
    children = {m["platform"].get("architecture"): m.get("digest", "") for m in linux}
    if len(linux) != 2 or set(children) != {"amd64", "arm64"}:
        raise ValueError("Every image requires Linux AMD64 and ARM64")
    if (any(not isinstance(d, str) or not re.fullmatch(r"sha256:[0-9a-f]{64}", d) for d in children.values())
            or len(set(children.values())) != 2):
        raise ValueError("Every image requires two distinct platform digests")
    return children


def verify_images(repository, metadata, owner_kind):
    platforms = {}
    for component, digest in metadata["images"].items():
        versions = publish.package_versions(repository, component, visibility="public", owner_kind=owner_kind)
        if not any(version["name"] == digest for version in versions):
            raise ValueError("The frozen image must exist in a public package")
        reference = image_reference(repository, component) + "@" + digest
        raw = publish.command("docker", "buildx", "imagetools", "inspect", "--raw", reference)
        if "sha256:" + hashlib.sha256(raw.rstrip(b"\n")).hexdigest() != digest:
            raise ValueError("Registry index bytes differ from the frozen image")
        platforms[component] = platform_digests(json.loads(raw))
        # BuildKit's attached inventories and provenance are covered by the
        # signed release.json index digest, including the attestation manifests.
        for field, key in (("SBOM", "SPDX"), ("Provenance", "SLSA")):
            value = json.loads(publish.command("docker", "buildx", "imagetools", "inspect",
                                              reference, "--format", "{{json ." + field + "}}"))
            if set(value) != {"linux/amd64", "linux/arm64"} or any(not item.get(key) for item in value.values()):
                raise ValueError("Every image platform needs SBOM and provenance")
    return platforms


def verify_anonymous_images(repository, images, platforms):
    with tempfile.TemporaryDirectory() as config:
        environment = dict(os.environ, DOCKER_CONFIG=config)
        for component, digest in images.items():
            reference = image_reference(repository, component)
            try:
                raw = publish.command("docker", "manifest", "inspect", reference + "@" + digest, env=environment)
            except ValueError as error:
                raise ValueError(f"Anonymous index lookup failed for {component}") from error
            if platform_digests(json.loads(raw)) != platforms[component]:
                raise ValueError(f"Anonymous platform digests differ from the signed index for {component}")
            # Docker's classic store can associate an index digest with only one local image.
            for architecture, child in platforms[component].items():
                try:
                    publish.command("docker", "pull", "--platform", "linux/" + architecture,
                                    reference + "@" + child, env=environment)
                except ValueError as error:
                    raise ValueError(f"Anonymous pull failed for {component} on linux/{architecture}") from error


def verify_anonymous_assets(repository, tag, assets):
    for name, expected in assets.items():
        url = f"https://github.com/{repository}/releases/download/{tag}/{name}"
        with urlopen(url, timeout=120) as response:
            digest = hashlib.file_digest(response, "sha256").hexdigest()
        if "sha256:" + digest != expected["digest"]:
            raise ValueError("Anonymous release download differs from the frozen asset")


def promote_images(repository, tag, images, owner_kind):
    records = {component: {"digest": digest} for component, digest in images.items()}
    for component in publish.image_state(repository, tag, records, visibility="public", owner_kind=owner_kind):
        reference = image_reference(repository, component)
        publish.command("docker", "buildx", "imagetools", "create", "--tag", reference + ":" + tag,
                        reference + "@" + images[component])
    if publish.image_state(repository, tag, records, visibility="public", owner_kind=owner_kind):
        raise ValueError("Versioned image publication is incomplete")


def publish_release(args, *, prepare=False, approved_release=None):
    if args.execute and (type(approved_release) is not int or approved_release <= 0):
        raise ValueError("Publication requires the approved release draft")
    if prepare and (args.execute or not args.stage_only or approved_release is not None):
        raise ValueError("Draft preparation cannot publish")
    for repository in (args.repository, args.tap_repository):
        if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]*/[A-Za-z0-9][A-Za-z0-9_.-]*", repository):
            raise ValueError("Invalid repository")
    if (not re.fullmatch(r"[0-9a-f]{40}", args.revision)
            or not re.fullmatch(r"[0-9a-f]{64}", args.checksums_sha256)
            or args.candidate_run < 1
            or not args.stage_only and (not re.fullmatch(r"[0-9a-f]{40}", args.tap_head) or args.tap_run < 1)):
        raise ValueError("Full revisions, checksum digest and successful run IDs are required")
    version, metadata, assets = frozen_bundle(args.assets, args.checksums_sha256, args.revision, args.candidate_run)
    tag = "v" + version
    repository = publish.api(f"repos/{args.repository}")
    if repository.get("private") is not False or repository.get("visibility") != "public":
        raise ValueError("Public publication requires an already-public source repository")
    owner_kind = repository["owner"]["type"]
    verify_candidate(args.repository, args.revision, metadata)
    verify_provenance(args.assets, args.repository, args.revision, assets)
    platforms = verify_images(args.repository, metadata, owner_kind)
    if not args.stage_only:
        publish.verify_tap(args.tap_run, args.tap_head, args.revision, repository=args.tap_repository, public=True)
        formula = publish.formula(args.tap_head, args.tap_repository)
        if f'version "{version}"'.encode() not in formula:
            raise ValueError("Homebrew version differs from the signed packages")
        if approved_release is not None:
            payload = (args.assets / "collaboration.bundle.json").read_bytes()
            binding = hashlib.sha256(args.revision.encode() + b"\0" + payload).hexdigest()
            resource = (f'url "https://github.com/{args.repository}/releases/download/{tag}/collaboration.bundle.json"\n'
                        f'    sha256 "{hashlib.sha256(payload).hexdigest()}"')
            if (resource.encode() not in formula or
                    f'ENV["SPACESUIT_COLLABORATION_BINDING"] = "{binding}"'.encode() not in formula):
                raise ValueError("Homebrew payload differs from the approved release")
    records = {key: {"digest": value} for key, value in metadata["images"].items()}
    publish.image_state(args.repository, tag, records, visibility="public", owner_kind=owner_kind)
    ref = publish.api(f"repos/{args.repository}/git/ref/tags/{tag}", missing=True)
    if ref:
        stage.check_source(args.repository, tag, args.revision)
    releases = stage.api(f"repos/{args.repository}/releases?per_page=100", paginate=True)
    matches = [release for release in releases if release.get("tag_name") == tag]
    if len(matches) > 1:
        raise ValueError("Ambiguous release version")
    notes = (args.assets / "release-notes.md").read_text(encoding="utf-8")
    record = matches[0] if matches else None
    if approved_release is not None and (not record or record["id"] != approved_release):
        raise ValueError("The approved release was removed or replaced")
    if approved_release is not None and not args.stage_only and (record["draft"] or not record["prerelease"]):
        raise ValueError("Stable promotion requires the verified public prerelease")
    if record:
        if record.get("body") != notes or record.get("name") != tag:
            raise ValueError("Existing release metadata differs")
        if record["draft"] and record.get("target_commitish") != args.revision:
            raise ValueError("Draft source differs from the frozen commit")
        if not ref and not record["draft"]:
            raise ValueError("Existing release lost its source tag")
        if stage.verify_assets(args.repository, record, assets) and approved_release is not None:
            raise ValueError("The approved release is missing assets")
    # Do not roll the latest aliases backward.
    newer = any(not r.get("draft") and not r.get("prerelease")
                and re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", r.get("tag_name", ""))
                and tuple(map(int, r["tag_name"][1:].split("."))) > tuple(map(int, version.split(".")))
                for r in releases)
    verify_anonymous_images(args.repository, metadata["images"], platforms)
    result = {"status": "checked", "version": version, "sourceRevision": args.revision,
              "candidateRun": args.candidate_run, "tapRun": args.tap_run}
    if prepare or approved_release is not None:
        if newer or (record and not record["draft"] and not record["prerelease"]):
            raise ValueError("A stable release already exists at this or a newer version")
    if prepare and record and not record["draft"]:
        verify_anonymous_assets(args.repository, tag, assets)
        return result | {"status": "resume-prerelease", "releaseId": record["id"]}
    if prepare and not record:
        record = publish.api(f"repos/{args.repository}/releases", method="POST",
                             body={"tag_name": tag, "target_commitish": args.revision,
                                   "name": tag, "body": notes, "draft": True,
                                   "prerelease": True, "make_latest": "false"})
    if prepare:
        stage.stage(args.repository, tag, args.revision, args.assets, upload=True,
                    untagged_draft=record["id"])
        return result | {"status": "draft", "releaseId": record["id"]}
    if not args.execute:
        if record and not record["draft"]:
            verify_anonymous_assets(args.repository, tag, assets)
        return result
    if not ref:
        publish.api(f"repos/{args.repository}/git/refs", method="POST",
                    body={"ref": "refs/tags/" + tag, "sha": args.revision})
    staged = stage.stage(args.repository, tag, args.revision, args.assets)
    if staged["releaseId"] != approved_release:
        raise ValueError("Release changed during approval checks")
    if not args.stage_only:
        promote_images(args.repository, tag, metadata["images"], owner_kind)
    endpoint = f"repos/{args.repository}/releases/{record['id']}"
    if record["draft"]:
        publish.api(endpoint, method="PATCH", body={"draft": False, "prerelease": True, "make_latest": "false"})
    # Public prerelease visibility is needed to test unauthenticated downloads.
    # A failure here leaves an explicit prerelease; identical retries can finish.
    verify_anonymous_assets(args.repository, tag, assets)
    if args.stage_only:
        return result | {"status": "staged-public-prerelease", "latest": False}
    for component, digest in metadata["images"].items():
        reference = image_reference(args.repository, component)
        publish.command("docker", "buildx", "imagetools", "create", "--tag", reference + ":latest", reference + "@" + digest)
        actual = publish.command("docker", "buildx", "imagetools", "inspect", reference + ":latest", "--format", "{{.Manifest.Digest}}")
        if actual.decode().strip() != digest:
            raise ValueError("Final image alias verification failed")
    publish.api(endpoint, method="PATCH", body={"draft": False, "prerelease": False,
                                               "make_latest": "true"})
    return result | {"status": "published-public", "latest": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("repository", "revision", "checksums-sha256"):
        parser.add_argument("--" + argument, required=True)
    parser.add_argument("--tap-repository", default="littleware/homebrew-spacesuit")
    parser.add_argument("--tap-head", default="")
    parser.add_argument("--assets", type=Path, required=True)
    parser.add_argument("--candidate-run", type=int, required=True)
    parser.add_argument("--tap-run", type=int, default=0)
    parser.add_argument("--stage-only", action="store_true", help="Check the candidate without Homebrew results")
    parser.set_defaults(execute=False)
    try:
        result = publish_release(parser.parse_args())
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"Public publication failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
