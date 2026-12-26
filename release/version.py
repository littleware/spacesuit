"""Prepare only the workspace version and its lock entries through a checked PR."""
import base64
import re
import tomllib

from prepare import SOURCE, git, numbers
import publish


def version_files(plan):
    """Keep dependency resolutions and all bytes outside the version fields unchanged."""
    def source(path):
        return git("show", f"{plan.base}:{path}")

    manifest = source("Cargo.toml")
    lock = source("Cargo.lock")
    workspace = tomllib.loads(manifest)["workspace"]
    packages = tomllib.loads(lock)["package"]
    members = set()
    for path in workspace["members"]:
        package = tomllib.loads(source(path + "/Cargo.toml"))["package"]
        if package["version"] != {"workspace": True}:
            raise ValueError("Each workspace crate must inherit the release version")
        members.add(package["name"])
    local = [p for p in packages if "source" not in p]
    if (len(members) != len(workspace["members"]) or len(local) != len(members)
            or {p["name"] for p in local} != members or "spacesuit-cli" not in members
            or workspace["package"]["version"] != plan.current
            or any(p["version"] != plan.current for p in local)):
        raise ValueError("Workspace and locked package identities differ")
    if plan.current == plan.version:
        return {}
    if numbers(plan.version) <= numbers(plan.current):
        raise ValueError("Release version must increase")
    before = 'version = "' + plan.current + '"'
    after = 'version = "' + plan.version + '"'
    manifest = manifest.replace("[workspace.package]\n" + before, "[workspace.package]\n" + after, 1)
    blocks = lock.split("[[package]]\n")
    for index, record in enumerate(packages, 1):
        if "source" not in record:
            blocks[index] = blocks[index].replace(before, after, 1)
            record["version"] = plan.version
    lock = "[[package]]\n".join(blocks)
    workspace["package"]["version"] = plan.version
    if (tomllib.loads(manifest)["workspace"] != workspace or tomllib.loads(lock)["package"] != packages):
        raise ValueError("Unable to isolate workspace version fields")
    return {"Cargo.toml": manifest, "Cargo.lock": lock}


def verify_commit(sha, base, changes):
    info = publish.api(f"repos/{SOURCE}/commits/{sha}")
    if (info["sha"] != sha or [p["sha"] for p in info["parents"]] != [base]
            or not info["commit"]["verification"]["verified"]
            or {f["filename"] for f in info["files"]} != set(changes)
            or any(f["status"] != "modified" for f in info["files"])):
        raise ValueError("Unexpected or unverified version commit")
    for path, content in changes.items():
        saved = publish.api(f"repos/{SOURCE}/contents/{path}?ref={sha}")
        if base64.b64decode(saved["content"]) != content.encode():
            raise ValueError("Version proposal differs from the planned bytes")
    return info["commit"]["tree"]["sha"]


def merge(plan, changes, check):
    if not changes:
        return plan.base
    branch = "release/v" + plan.version
    title = "Prepare Spacesuit v" + plan.version
    root = "repos/" + SOURCE

    def unchanged():
        if publish.api(root + "/commits/main")["sha"] != plan.base:
            raise ValueError("Source main changed during version preparation")

    unchanged()
    ref = publish.api(root + "/git/ref/heads/" + branch, missing=True)
    if not ref:
        ref = publish.api(root + "/git/refs", method="POST",
                          body={"ref": "refs/heads/" + branch, "sha": plan.base})
    head = ref["object"]["sha"]
    if head == plan.base:
        commit = {"branch": {"repositoryNameWithOwner": SOURCE, "branchName": branch},
                  "expectedHeadOid": head, "message": {"headline": title},
                  "fileChanges": {"additions": [
                      {"path": path, "contents": base64.b64encode(text.encode()).decode()}
                      for path, text in changes.items()]}}
        query = """mutation($input: CreateCommitOnBranchInput!) {
          createCommitOnBranch(input: $input) { commit { oid } } }"""
        created = publish.api("graphql", method="POST", body={"query": query, "variables": {"input": commit}})
        head = created["data"]["createCommitOnBranch"]["commit"]["oid"]
    tree = verify_commit(head, plan.base, changes)
    # Dispatch checks directly. Bot-created pull_request events can require manual approval.
    check(branch, head)
    unchanged()
    pulls = publish.api(root + f"/pulls?state=open&base=main&head={SOURCE.split('/')[0]}:{branch}")
    if not pulls:
        pulls = [publish.api(root + "/pulls", method="POST", body={
            "head": branch, "base": "main", "title": title,
            "body": "Update the workspace and its lock entries for the tested release source."})]
    pr, = pulls
    if (pr["head"]["repo"]["full_name"] != SOURCE or pr["head"]["sha"] != head
            or pr["base"]["sha"] != plan.base or pr["base"]["ref"] != "main" or pr["draft"]):
        raise ValueError("Unexpected version pull request")
    print(pr["html_url"], flush=True)
    unchanged()
    result = publish.api(root + f"/pulls/{pr['number']}/merge", method="PUT",
                         body={"sha": head, "merge_method": "squash",
                               "commit_title": f"{title} (#{pr['number']})"})
    if not result["merged"] or verify_commit(result["sha"], plan.base, changes) != tree:
        raise ValueError("Merged version differs from the tested source")
    return result["sha"]
