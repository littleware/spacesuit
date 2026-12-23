"""TC-SEC-PLATFORM-009: verify release bytes; optionally fill an existing draft.

This checks transfer integrity, not package trust or release qualification.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile
from urllib.parse import quote


def gh(*arguments, output=None):
    result = subprocess.run(["gh", *arguments], stdout=output or subprocess.PIPE,
                            stderr=subprocess.PIPE, check=False)
    if result.returncode:
        # Do not echo raw server responses, credentials or signed download URLs.
        raise ValueError("GitHub operation failed; no overwrite or deletion was attempted")
    return result.stdout


def api(endpoint, paginate=False):
    arguments = ["api", "--hostname", "github.com", endpoint]
    if paginate:
        arguments += ["--paginate", "--slurp"]
    value = json.loads(gh(*arguments))
    if paginate and (not isinstance(value, list) or any(not isinstance(page, list) for page in value)):
        raise ValueError("Invalid GitHub listing")
    if not paginate and not isinstance(value, dict):
        raise ValueError("Invalid GitHub metadata")
    return [asset for page in value for asset in page] if paginate else value


def digest(path):
    with path.open("rb") as stream:
        return "sha256:" + hashlib.file_digest(stream, "sha256").hexdigest()


def local_assets(directory):
    if directory.is_symlink() or not directory.is_dir():
        raise ValueError("Asset input must be a real directory")
    assets = {}
    for path in sorted(directory.iterdir()):
        if (path.is_symlink() or not path.is_file()
                or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._+-]*", path.name)
                or path.stat().st_size == 0):
            raise ValueError("Asset input must contain only named, nonempty regular files")
        assets[path.name] = {"path": path.resolve(), "size": path.stat().st_size,
                             "digest": digest(path)}
    if not assets or len({name.casefold() for name in assets}) != len(assets):
        raise ValueError("Asset input is empty or has ambiguous filenames")
    return assets


def check_source(repository, tag, revision):
    ref = api(f"repos/{repository}/git/ref/tags/{quote(tag, safe='')}")
    if ref.get("ref") != f"refs/tags/{tag}":
        raise ValueError("Release tag is missing or ambiguous")
    obj = ref.get("object", {})
    visited = set()
    while obj.get("type") == "tag":
        sha = obj.get("sha", "")
        if not re.fullmatch(r"[0-9a-f]{40}", sha) or sha in visited:
            raise ValueError("Invalid annotated release tag")
        visited.add(sha)
        obj = api(f"repos/{repository}/git/tags/{sha}").get("object", {})
    if obj.get("type") != "commit" or obj.get("sha") != revision:
        raise ValueError("Release tag does not identify the frozen source")


def release_record(repository, tag):
    # The by-tag endpoint only promises published releases. The authenticated
    # release listing includes drafts and lets us reject ambiguous matches.
    releases = api(f"repos/{repository}/releases?per_page=100", paginate=True)
    matches = [item for item in releases if isinstance(item, dict) and item.get("tag_name") == tag]
    if len(matches) != 1:
        raise ValueError("Release is missing, inaccessible or ambiguous")
    release = matches[0]
    if (release.get("tag_name") != tag or type(release.get("id")) is not int
            or release["id"] <= 0 or type(release.get("draft")) is not bool):
        raise ValueError("Invalid release identity")
    return release


def verify_assets(repository, release, expected):
    remote = api(f"repos/{repository}/releases/{release['id']}/assets?per_page=100",
                 paginate=True)
    seen_names, seen_ids = set(), set()
    for asset in remote:
        if not isinstance(asset, dict):
            raise ValueError("Invalid release asset metadata")
        name = asset.get("name")
        asset_id = asset.get("id")
        if (not isinstance(name, str) or name not in expected or name in seen_names
                or type(asset_id) is not int or asset_id <= 0 or asset_id in seen_ids):
            raise ValueError("Release has unexpected or ambiguous assets")
        seen_names.add(name)
        seen_ids.add(asset_id)
        wanted = expected[name]
        if (asset.get("state") != "uploaded" or type(asset.get("size")) is not int
                or asset["size"] != wanted["size"] or asset.get("digest") != wanted["digest"]):
            raise ValueError(f"Existing asset metadata differs: {name}")
    # Validate the entire metadata set before downloading or attempting writes.
    for asset in remote:
        with tempfile.TemporaryFile() as downloaded:
            gh("api", "--hostname", "github.com",
               f"repos/{repository}/releases/assets/{asset['id']}",
               "-H", "Accept: application/octet-stream", output=downloaded)
            size = downloaded.tell()
            downloaded.seek(0)
            actual = "sha256:" + hashlib.file_digest(downloaded, "sha256").hexdigest()
        wanted = expected[asset["name"]]
        if size != wanted["size"] or actual != wanted["digest"]:
            raise ValueError(f"Downloaded asset bytes differ: {asset['name']}")
    missing = sorted(set(expected) - seen_names)
    if missing and not release["draft"]:
        raise ValueError("An already-published release has an incomplete asset set")
    return missing


def stage(repository, tag, revision, directory, upload=False, *, untagged_draft=None):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]*/[A-Za-z0-9][A-Za-z0-9_.-]*", repository):
        raise ValueError("Invalid repository")
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._+-]*", tag) or ".." in tag:
        raise ValueError("Invalid release tag")
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("A full frozen source revision is required")
    expected = local_assets(directory)

    def current_record():
        if untagged_draft is None:
            check_source(repository, tag, revision)
        current = release_record(repository, tag)
        if untagged_draft is not None and (
                not current["draft"] or current["id"] != untagged_draft
                or current.get("target_commitish") != revision):
            raise ValueError("Draft identity or frozen source changed")
        return current

    release = current_record()
    missing = verify_assets(repository, release, expected)
    if missing and not upload:
        raise ValueError("Draft is incomplete; checking does not upload missing assets")
    for name in missing:
        current = current_record()
        if current["id"] != release["id"] or not current["draft"]:
            raise ValueError("Release changed before staging")
        path = expected[name]["path"]
        if path.is_symlink() or digest(path) != expected[name]["digest"]:
            raise ValueError("Local asset changed before staging")
        # Pin the release ID; GitHub rejects an existing name. Never use clobber.
        gh("api", "--hostname", "github.com", "--method", "POST",
           f"https://uploads.github.com/repos/{repository}/releases/{release['id']}/assets?name={quote(name, safe='')}",
           "-H", "Content-Type: application/octet-stream", "--input", str(path))
    if missing:
        current = current_record()
        if current["id"] != release["id"] or not current["draft"]:
            raise ValueError("Release changed during staging")
        if verify_assets(repository, current, expected):
            raise ValueError("Staged asset set is incomplete")
    if untagged_draft is None:
        check_source(repository, tag, revision)
    return {"releaseId": release["id"], "verifiedAssets": sorted(expected),
            "uploadedAssets": missing, "draft": release["draft"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--assets", required=True, type=Path)
    parser.add_argument("--upload-missing", action="store_true")
    args = parser.parse_args()
    try:
        result = stage(args.repository, args.tag, args.revision, args.assets, args.upload_missing)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Release asset staging failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
