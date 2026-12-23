"""Plan a Spacesuit version and its public notes from one immutable checkout."""
from dataclasses import dataclass
from html import unescape
import re
import tomllib

import publish
import stage

SOURCE = "littleware/spacesuit"
URL = "https://github.com/" + SOURCE
VERSION = r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}"
FIRST_CODEX = "tags/rust-v0.179.0"


@dataclass(frozen=True)
class Plan:
    base: str
    previous: str
    current: str
    version: str
    notes: str


def numbers(version):
    if not re.fullmatch(VERSION, version):
        raise ValueError("Expected a stable X.Y.Z version")
    return tuple(map(int, version.split(".")))


def select(current, previous, request, changes):
    now = numbers(current)
    last = numbers(previous) if previous else None
    if last and now < last:
        raise ValueError("Workspace version is behind the last stable release")
    if request == "auto":
        if not last or now > last:
            return current
        request = ("major" if any(kind == "Migration Notes" for kind, _ in changes)
                   else "minor" if any(kind == "New Features" for kind, _ in changes) else "patch")
    if request in ("major", "minor", "patch"):
        major, minor, patch = last or now
        version = {"major": f"{major + 1}.0.0", "minor": f"{major}.{minor + 1}.0",
                   "patch": f"{major}.{minor}.{patch + 1}"}[request]
    else:
        version = request.removeprefix("v")
    if numbers(version) < now or (last and numbers(version) <= last):
        raise ValueError("Refusing to reuse or roll back a release version")
    return version


def git(*args):
    return publish.command("git", *args).decode("utf-8")


def changes_since(previous, base):
    tag = "v" + previous
    start = git("rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}").strip()
    stage.check_source(SOURCE, tag, start)
    git("merge-base", "--is-ancestor", start, base)
    history = git("log", "--first-parent", "--reverse", "-z", "--format=%s%n%b", start + ".." + base)
    changes = []
    for message in filter(None, history.split("\0")):
        subject, _, body = message.partition("\n")
        if re.fullmatch(r"Prepare Spacesuit v" + VERSION + r"(?: \(#[0-9]+\))?", subject):
            continue
        prefix = re.match(r"([a-z]+)(?:\([^)]+\))?(!)?:\s+", subject)
        title = subject[prefix.end():] if prefix else subject
        kind = prefix[1] if prefix else ""
        if ((prefix and prefix[2]) or re.match(r"breaking changes?\b", title, re.I)
                or re.search(r"^BREAKING[ -]CHANGE: ", body, re.M)):
            section = "Migration Notes"
        elif kind == "feat" or (not kind and re.match(r"(add|introduce|support|enable)\b", title, re.I)):
            section = "New Features"
        elif kind == "fix" or re.match(r"(fix|correct|prevent|resolve|restore)\b", title, re.I):
            section = "Fixes"
        else:
            section = "Highlights"
        changes.append((section, title))
    if not changes:
        raise ValueError("No changes since the last stable release")
    return changes


def automatic_text(changes, base):
    if not changes:
        readme = git("show", base + ":README.md")
        introduction = next((p for p in readme.split("\n\n") if p.startswith("Spacesuit ")), "")
        if not introduction:
            raise ValueError("The first release needs a public product introduction")
        text = re.sub(r"\]\((?!https?://|#)", f"]({URL}/blob/{base}/", " ".join(introduction.splitlines()))
        sentences = re.split(r"(?<=\.) +(?=[A-Z])", text)
        return "### Highlights\n\n" + "\n".join("- " + sentence for sentence in sentences)
    sections = []
    for heading in ("Highlights", "New Features", "Fixes", "Migration Notes"):
        bullets = []
        for section, title in changes:
            if section != heading:
                continue
            # Do not embed active Markdown, mentions or URLs from commit subjects.
            clean = re.sub(r"(?:https?://|@)\S+", "", title)
            clean = re.sub(r"[^\w .,/+#():-]", "", clean.replace("\u2014", "-")).strip()
            if clean and clean not in bullets:
                bullets.append(clean)
        if bullets:
            sections.append("### " + heading + "\n\n" + "\n".join("- " + s for s in bullets))
    if not sections:
        raise ValueError("Provide meaningful release highlights for these changes")
    return "\n\n".join(sections)


def check_notes(text, version):
    numbers(version)
    header, _, content = text.partition("\n\n")
    name = "v" + re.escape(version)
    if (not re.fullmatch(r"## (?:Spacesuit " + name + r"|What's Changed \(v" + VERSION
                         + " to " + name + r"\))", header)
            or not content.strip() or len(text.encode()) > 24000
            or any(ord(c) < 32 and c != "\n" for c in text)
            or "\u2014" in unescape(text) or "<" in text or ">" in text):
        raise ValueError("Expected concise plain Markdown notes for the selected version")
    return text


def workspace_version(base):
    return tomllib.loads(git("show", base + ":Cargo.toml"))["workspace"]["package"]["version"]


def plan(base, request="auto", body=""):
    current = workspace_version(base)
    releases = stage.api(f"repos/{SOURCE}/releases?per_page=100", paginate=True)
    stable = [r["tag_name"][1:] for r in releases if not r["draft"] and not r["prerelease"]
              and re.fullmatch("v" + VERSION, r["tag_name"])]
    previous = max(stable, key=numbers, default="")
    changes = changes_since(previous, base) if previous else []
    version = select(current, previous, request, changes)
    if any(r["tag_name"] == "v" + version for r in releases):
        raise ValueError("Release already exists. Resume the original candidate.")
    if publish.api(f"repos/{SOURCE}/git/ref/tags/v{version}", missing=True):
        raise ValueError("The requested tag already exists")
    heading = (f"What's Changed (v{previous} to v{version})" if previous else f"Spacesuit v{version}")
    text = body.strip() if body else automatic_text(changes, base)
    sections = re.split(r"^### ", text, flags=re.M)
    if len(sections) < 2 or sections[0]:
        raise ValueError("Use Markdown sections for release notes")
    for section in sections[1:]:
        title, _, content = section.partition("\n")
        if not title.strip() or not content.strip() or re.search(r"^#", content, re.M):
            raise ValueError("Give each release section a title and a description")
    link = (f"[Full changelog]({URL}/compare/v{previous}...{base})" if previous else
            f"[Your first project]({URL}/blob/{base}/docs/getting-started/first-project.md)")
    notes = check_notes(f"## {heading}\n\n{text}\n\n{link}", version)
    return Plan(base, previous, current, version, notes)
