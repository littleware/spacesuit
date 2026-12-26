"""TC-SEC-PLATFORM-009: publish a frozen, unsigned PRIVATE rehearsal.

Uses existing native manifests, SHA256SUMS, OCI archives and the tap publisher.
Public/signed publication is deliberately unavailable until owner qualification.
"""

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import tarfile
import tempfile
import time
from urllib.parse import quote
import zipfile

import stage


TAP = "spacesuitdev/homebrew-spacesuit"
COMPONENTS = {"spacesuit-base": "spacesuit", "spacesuit-radio-hub": "spacesuit-radio-hub",
              "spacesuit-runtime-controller": "spacesuit-runtime-controller",
              "spacesuit-network-engine": "spacesuit-network-engine"}
MAC_JOBS = {"test-bot (macos-15)", "test-bot (macos-15-intel)"}


def command(*args, data=None, env=None):
    result = subprocess.run(args, input=data, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, env=env, check=False)
    if result.returncode:
        raise ValueError(f"{args[0]} operation failed; inspect its permissions and inputs")
    return result.stdout


def api(endpoint, *, body=None, method=None, tap=False, missing=False):
    args = ["gh", "api", "--hostname", "github.com", endpoint]
    if endpoint.endswith("/dispatches") and method == "POST":
        args += ["-H", "X-GitHub-Api-Version: 2026-03-10"]
    if method:
        args += ["--method", method]
    if body is not None:
        args += ["--input", "-"]
    environment = dict(os.environ)
    if tap and environment.get("HOMEBREW_TAP_TOKEN"):
        environment["GH_TOKEN"] = environment["HOMEBREW_TAP_TOKEN"]
    result = subprocess.run(args, input=None if body is None else json.dumps(body).encode(),
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            env=environment, check=False)
    if result.returncode:
        if missing and b"(HTTP 404)" in result.stderr:
            return None
        raise ValueError(f"GitHub request failed for {endpoint}; check access (no missing-read fallback)")
    return json.loads(result.stdout) if result.stdout else None


def private_repo(repository, *, tap=False):
    value = api(f"repos/{repository}", tap=tap)
    if value.get("private") is not True or value.get("visibility") != "private":
        raise ValueError("Private rehearsal requires a private repository")


def checksum_list(data):
    expected = {}
    for line in data.decode("ascii").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([A-Za-z0-9][A-Za-z0-9._+-]*)", line)
        if not match or match[2] == "SHA256SUMS" or match[2].casefold() in {
                name.casefold() for name in expected}:
            raise ValueError("Invalid or ambiguous checksum list")
        expected[match[2]] = "sha256:" + match[1]
    if not expected:
        raise ValueError("Empty checksum list")
    return expected


def download_assets(repository, staging_tag, revision, checksum, directory):
    stage.check_source(repository, staging_tag, revision)
    record = stage.release_record(repository, staging_tag)
    assets = stage.api(f"repos/{repository}/releases/{record['id']}/assets?per_page=100", paginate=True)
    names = [a["name"] for a in assets]
    if len(names) != len(set(names)) or names.count("SHA256SUMS") != 1:
        raise ValueError("Staging release has ambiguous assets")
    sums = next(a for a in assets if a["name"] == "SHA256SUMS")
    data = stage.gh("api", f"repos/{repository}/releases/assets/{sums['id']}",
                    "-H", "Accept: application/octet-stream")
    if hashlib.sha256(data).hexdigest() != checksum:
        raise ValueError("Staging checksum-list digest differs from reviewed input")
    expected = checksum_list(data)
    if set(names) != set(expected) | {"SHA256SUMS"}:
        raise ValueError("Staging release asset set differs from checksum list")
    for asset in assets:
        wanted = "sha256:" + checksum if asset["name"] == "SHA256SUMS" else expected[asset["name"]]
        if asset.get("state") != "uploaded" or asset.get("digest") != wanted:
            raise ValueError("Staging asset metadata differs from reviewed input")
    (directory / "SHA256SUMS").write_bytes(data)
    for asset in assets:
        if asset["name"] == "SHA256SUMS":
            continue
        path = directory / asset["name"]
        with path.open("xb") as output:
            stage.gh("api", f"repos/{repository}/releases/assets/{asset['id']}",
                     "-H", "Accept: application/octet-stream", output=output)
        if path.stat().st_size != asset["size"] or stage.digest(path) != expected[path.name]:
            raise ValueError("Downloaded staging bytes differ from reviewed input")
    return expected


def native_packages(directory, revision, expected, *, signed=False):
    windows = list(directory.glob("spacesuit-*-windows-x86_64.zip"))
    if len(windows) != 1:
        raise ValueError("Exactly one Windows package is required")
    with zipfile.ZipFile(windows[0]) as archive:
        manifest = json.loads(archive.read("release-manifest.json"))
        validate_manifest(manifest, revision, "x86_64-pc-windows-msvc")
        if signed and manifest.get("distributionTrust") != "authenticode":
            raise ValueError("Public publication requires an Authenticode Windows package")
        files = {f["path"]: f["sha256"] for f in manifest["files"]}
        if (len(files) != len(manifest["files"])
                or set(archive.namelist()) != set(files) | {"release-manifest.json"}
                or len(archive.namelist()) != len(set(archive.namelist()))):
            raise ValueError("Windows payload differs from its manifest")
        for name, digest in files.items():
            if hashlib.sha256(archive.read(name)).hexdigest() != digest:
                raise ValueError("Windows payload digest mismatch")
        if signed and files.get("payload/collaboration.bundle.json") != hashlib.sha256(
                (directory / "collaboration.bundle.json").read_bytes()).hexdigest():
            raise ValueError("Homebrew and Windows collaboration payloads differ")
    version = manifest["productVersion"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Invalid product version")
    required = {windows[0].name, windows[0].name + ".sha256", "spacesuit-source.tar.gz", "release-notes.md"}
    required.update({"release.json", "dependencies.cdx.json", "release-provenance.sigstore.jsonl", "collaboration.bundle.json"}
                    if signed else {"spacesuit-images-linux-amd64.tar.gz"})
    archives = [windows[0].name]
    for architecture, target in (("arm64", "aarch64-apple-darwin"), ("x86_64", "x86_64-apple-darwin")):
        name = f"spacesuit-{version}-macos-{architecture}" + ("" if signed else "-unsigned-precheck")
        package = json.loads((directory / (name + ".manifest.json")).read_text())
        validate_manifest(package, revision, target)
        trust = "developer-id-notarized" if signed else "unsigned-precheck"
        if package["productVersion"] != version or package.get("distributionTrust") != trust:
            raise ValueError("Mac package identity or distribution trust differs")
        if signed and next((item["sha256"] for item in package["files"]
                            if item["path"] == "payload/collaboration.bundle.json"), None) != files["payload/collaboration.bundle.json"]:
            raise ValueError("Native collaboration payloads differ")
        required.update({name + ".dmg", name + ".dmg.sha256", name + ".manifest.json"})
        archives.append(name + ".dmg")
    if set(expected) != required or windows[0].name != f"spacesuit-{version}-windows-x86_64.zip":
        raise ValueError("Unexpected or missing release artifact")
    for name in archives:
        if checksum_list((directory / (name + ".sha256")).read_bytes()) != {name: expected[name]}:
            raise ValueError("Package checksum sidecar differs")
    return version


def validate_manifest(manifest, revision, target):
    if (manifest.get("schema") != "spacesuit.release-package/v2"
            or manifest.get("sourceRevision") != revision or manifest.get("target") != target):
        raise ValueError("Native package source or target mismatch")
    paths = {item["path"] for item in manifest["files"]}
    if not {"LICENSE", "THIRD_PARTY_NOTICES.txt", "RUST_LIBRARY_LICENSES.html"} <= paths:
        raise ValueError("Native package is missing notices")


def image_archive(path):
    images = {}
    with tarfile.open(path, "r:gz") as archive:
        members = archive.getmembers()
        if len({m.name for m in members}) != len(members) or any(
                not (m.isfile() or m.isdir()) or PurePosixPath(m.name).is_absolute()
                or ".." in PurePosixPath(m.name).parts for m in members):
            raise ValueError("Invalid image archive members")

        def blob(digest):
            if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
                raise ValueError("Invalid OCI digest")
            data = archive.extractfile("blobs/sha256/" + digest[7:]).read()
            if "sha256:" + hashlib.sha256(data).hexdigest() != digest:
                raise ValueError("OCI blob digest mismatch")
            return json.loads(data)

        docker_manifests = json.load(archive.extractfile("manifest.json"))
        if len(docker_manifests) != len(COMPONENTS):
            raise ValueError(f"Docker archive must contain exactly {len(COMPONENTS)} images")
        index = json.load(archive.extractfile("index.json"))
        for descriptor in index["manifests"]:
            reference = descriptor.get("annotations", {}).get("io.containerd.image.name", "")
            match = re.fullmatch(r"docker.io/library/([a-z0-9-]+):[A-Za-z0-9_.-]+", reference)
            if not match or match[1] not in COMPONENTS or match[1] in images:
                raise ValueError("Unexpected or repeated image component")
            manifest = blob(descriptor["digest"])
            platforms = [m for m in manifest["manifests"] if m.get("platform", {}).get("os") == "linux"]
            if len(platforms) != 1 or platforms[0]["platform"]["architecture"] != "amd64":
                raise ValueError("Rehearsal requires exactly one Linux AMD64 image per component")
            config_digest = blob(platforms[0]["digest"])["config"]["digest"]
            config = blob(config_digest)
            if config.get("os") != "linux" or config.get("architecture") != "amd64":
                raise ValueError("Image configuration architecture mismatch")
            saved = [m for m in docker_manifests if m.get("RepoTags") == [reference.removeprefix("docker.io/library/")]]
            if len(saved) != 1 or saved[0].get("Config") != "blobs/sha256/" + config_digest[7:]:
                raise ValueError("Docker and OCI image identities differ")
            images[match[1]] = {"source": reference, "digest": descriptor["digest"]}
    if set(images) != set(COMPONENTS):
        raise ValueError("All release image components are required")
    return images


def formula(ref, repository=TAP):
    item = api(f"repos/{repository}/contents/Formula/spacesuit.rb?ref={quote(ref, safe='')}", tap=True)
    return base64.b64decode(item["content"], validate=False)


def verify_tap(run_id, head, revision, *, repository=TAP, public=False):
    if public:
        metadata = api(f"repos/{repository}", tap=True)
        if metadata.get("private") is not False or metadata.get("visibility") != "public":
            raise ValueError("Public publication requires a public Homebrew tap")
        workflow_path = f"repos/{repository}/contents/.github/workflows/tests.yml"
        if api(workflow_path + f"?ref={head}", tap=True)["sha"] != api(workflow_path + "?ref=main", tap=True)["sha"]:
            raise ValueError("The tested Homebrew workflow differs from the reviewed main workflow")
    else:
        private_repo(repository, tap=True)
    run = api(f"repos/{repository}/actions/runs/{run_id}", tap=True)
    title = "Homebrew public" if public else "Homebrew published"
    if (run.get("head_sha") != head or run.get("path") != ".github/workflows/tests.yml"
            or run.get("event") != "workflow_dispatch" or run.get("display_title") != title
            or run.get("status") != "completed" or run.get("conclusion") != "success"):
        raise ValueError("Homebrew published-bottle qualification is not successful at the reviewed head")
    jobs = api(f"repos/{repository}/actions/runs/{run_id}/jobs?per_page=100", tap=True)["jobs"]
    native = [job for job in jobs if job["name"] in MAC_JOBS]
    if len(native) != 2 or {job["name"] for job in native} != MAC_JOBS or any(j["conclusion"] != "success" for j in native):
        raise ValueError("Both native Homebrew installation checks must pass")
    tested = formula(head, repository)
    if tested != formula("main", repository) or f'revision: "{revision}"'.encode() not in tested:
        raise ValueError("Homebrew formula on main differs from tested source or metadata")
    if any(len(re.findall(rb"\b" + platform + rb":\s*\"[0-9a-f]{64}\"", tested)) != 1
           for platform in (b"arm64_sequoia", b"sequoia")):
        raise ValueError("Homebrew bottle metadata is incomplete")
    return {"run": run_id, "head": head}


def publish_tap(pr, head, revision, execute):
    private_repo(TAP, tap=True)
    branch = f"codex/bottles-{pr}-{head[:12]}"
    # A completed, already-merged tap publication is reusable on a retry.
    runs = api(f"repos/{TAP}/actions/workflows/tests.yml/runs?branch={branch}&event=workflow_dispatch&per_page=100", tap=True)["workflow_runs"]
    for run in runs:
        if run.get("display_title") == "Homebrew published" and run.get("conclusion") == "success":
            return verify_tap(run["id"], run["head_sha"], revision)
    if not execute:
        raise ValueError("Homebrew publication is pending; checking will not dispatch it")
    title = f"Publish bottles #{pr} @ {head}"
    publishers = api(f"repos/{TAP}/actions/workflows/publish.yml/runs?event=workflow_dispatch&per_page=100", tap=True)["workflow_runs"]
    active = [r for r in publishers if r.get("display_title") == title and r["status"] != "completed"]
    previous = {r["id"] for r in publishers if r not in active}
    if len(active) > 1:
        raise ValueError("Ambiguous active Homebrew publication")
    if not active:
        api(f"repos/{TAP}/actions/workflows/publish.yml/dispatches", method="POST", tap=True,
            body={"ref": "main", "inputs": {"pull_request": str(pr), "head_sha": head}})
    for _ in range(80):
        runs = api(f"repos/{TAP}/actions/workflows/publish.yml/runs?event=workflow_dispatch&per_page=100", tap=True)["workflow_runs"]
        matches = [r for r in runs if r.get("display_title") == title and r["id"] not in previous]
        if matches and matches[0]["status"] == "completed":
            if matches[0]["conclusion"] != "success":
                raise ValueError("Homebrew publisher failed; its existing PR remains available for inspection")
            return publish_tap(pr, head, revision, False)
        time.sleep(15)
    raise ValueError("Homebrew publication is still pending; retry after it completes")


def package_versions(repository, component, *, visibility="private", owner_kind="User"):
    owner = repository.split("/")[0]
    namespace = {"User": "users", "Organization": "orgs"}[owner_kind]
    endpoint = f"{namespace}/{owner}/packages/container/{COMPONENTS[component]}"
    package = api(endpoint, missing=True)
    if package is None:
        return []
    linked = (package.get("repository") or {}).get("full_name")
    if (package.get("visibility") != visibility
            or (package.get("owner") or {}).get("login", "").lower() != owner.lower()
            or package.get("name") != COMPONENTS[component]
            or package.get("package_type") != "container"
            or linked is not None and linked.lower() != repository.lower()):
        raise ValueError(f"Image destination {COMPONENTS[component]} has incompatible ownership "
                         f"or visibility (visibility={package.get('visibility')}, repository={linked})")
    versions = []
    for page in range(1, 101):
        batch = api(f"{endpoint}/versions?per_page=100&page={page}")
        versions.extend(batch)
        if len(batch) < 100:
            return versions
    raise ValueError("Image version listing exceeded its bound")


def image_state(repository, tag, images, **destination):
    missing = []
    for component, image in images.items():
        matches = [v for v in package_versions(repository, component, **destination)
                   if tag in v.get("metadata", {}).get("container", {}).get("tags", [])]
        if len(matches) > 1 or matches and matches[0]["name"] != image["digest"]:
            raise ValueError("Existing image tag has conflicting content")
        if not matches:
            missing.append(component)
    return missing


def publish_images(repository, tag, images, archive):
    missing = image_state(repository, tag, images)
    if missing:
        command("docker", "load", "--input", str(archive))
    for component in missing:
        image = images[component]
        identity = command("docker", "image", "inspect", image["source"], "--format", "{{.Id}}").decode().strip()
        if identity != image["digest"]:
            raise ValueError("Loaded image digest differs; Docker needs the containerd image store")
        target = f"ghcr.io/{repository.split('/')[0]}/{COMPONENTS[component]}:{tag}"
        command("docker", "tag", image["source"], target)
        # Recheck immediately before writing; never intentionally replace content.
        if component in image_state(repository, tag, {component: image}):
            command("docker", "push", target)
    if image_state(repository, tag, images):
        raise ValueError("Private registry publication is incomplete")
    for component, image in images.items():
        target = f"ghcr.io/{repository.split('/')[0]}/{COMPONENTS[component]}@{image['digest']}"
        raw = command("docker", "buildx", "imagetools", "inspect", "--raw", target)
        # buildx appends a newline when printing a manifest.
        if "sha256:" + hashlib.sha256(raw.rstrip(b"\n")).hexdigest() != image["digest"]:
            raise ValueError("Downloaded registry manifest differs from the frozen image")
        command("docker", "pull", target)


def publish(args, directory):
    if (not re.fullmatch(r"[A-Za-z0-9_.-]+/spacesuit", args.repository)
            or not re.fullmatch(r"[0-9a-f]{40}", args.revision)
            or not re.fullmatch(r"[0-9a-f]{64}", args.checksums_sha256)
            or not re.fullmatch(r"[0-9a-f]{40}", args.tap_head)
            or not re.fullmatch(r"private-precheck-[A-Za-z0-9._-]+", args.tag)
            or ".." in args.tag
            or args.tap_run < 0 or args.tap_pr < 0
            or bool(args.tap_run) == bool(args.tap_pr)):
        raise ValueError("Invalid frozen publication inputs")
    private_repo(args.repository)
    stage.check_source(args.repository, args.tag, args.revision)
    expected = download_assets(args.repository, args.staging_tag, args.revision,
                               args.checksums_sha256, directory)
    version = native_packages(directory, args.revision, expected)
    images = image_archive(directory / "spacesuit-images-linux-amd64.tar.gz")
    pending_images = image_state(args.repository, args.tag, images)
    records = stage.api(f"repos/{args.repository}/releases?per_page=100", paginate=True)
    matches = [r for r in records if r.get("tag_name") == args.tag]
    if len(matches) > 1:
        raise ValueError("Ambiguous destination release")
    body = (directory / "release-notes.md").read_text(encoding="utf-8")
    body += f"\n\nFrozen inputs: SHA256SUMS `{args.checksums_sha256}`.\n"
    name = f"Spacesuit {version} — private unsigned rehearsal"
    record = matches[0] if matches else None
    if record:
        if record.get("prerelease") is not True or record.get("body") != body or record.get("name") != name:
            raise ValueError("Existing release metadata differs from the frozen rehearsal")
        stage.verify_assets(args.repository, record, stage.local_assets(directory))
    # All source/artifact/destination checks precede optional tap mutation.
    tap = (verify_tap(args.tap_run, args.tap_head, args.revision) if args.tap_run
           else publish_tap(args.tap_pr, args.tap_head, args.revision, args.execute))
    if not args.execute:
        return {"status": "checked", "version": version, "tap": tap,
                "pendingImages": pending_images, "releasePublished": bool(record and not record["draft"])}
    private_repo(args.repository)
    if record is None:
        record = api(f"repos/{args.repository}/releases", method="POST", body={
            "tag_name": args.tag, "target_commitish": args.revision,
            "name": name, "body": body, "draft": True, "prerelease": True, "make_latest": "false"})
    result = stage.stage(args.repository, args.tag, args.revision, directory, upload=True)
    publish_images(args.repository, args.tag, images, directory / "spacesuit-images-linux-amd64.tar.gz")
    verify_tap(tap["run"], tap["head"], args.revision)
    private_repo(args.repository)
    stage.check_source(args.repository, args.tag, args.revision)
    if result["draft"]:
        api(f"repos/{args.repository}/releases/{result['releaseId']}", method="PATCH",
            body={"draft": False, "prerelease": True, "make_latest": "false"})
    final = stage.stage(args.repository, args.tag, args.revision, directory)
    if final["draft"]:
        raise ValueError("Private release remains unpublished")
    return {"status": "published-private-unsigned", "releaseId": final["releaseId"],
            "assets": final["verifiedAssets"], "tap": tap,
            "images": {key: value["digest"] for key, value in images.items()}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("repository", "staging-tag", "tag", "revision", "checksums-sha256", "tap-head"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--tap-run", type=int, default=0)
    parser.add_argument("--tap-pr", type=int, default=0)
    parser.add_argument("--execute", action="store_true")
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="spacesuit-publish-") as scratch:
            result = publish(args, Path(scratch))
    except (OSError, ValueError, KeyError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(1, f"Private publication failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
