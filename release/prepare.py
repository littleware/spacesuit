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
FIRST_SECTIONS = ("Why Spacesuit?", "Supported platforms", "Install on macOS",
                  "Install on Windows", "Your first project", "Learn more")
UPDATE_SECTIONS = ("Highlights", "New Features", "Fixes", "Breaking Changes", "Migration Notes")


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
        request = ("major" if any(kind == "Breaking Changes" for kind, _ in changes)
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
            section = "Breaking Changes"
        elif kind == "migration" or re.match(r"migrate\b", title, re.I):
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


def introduction(base):
    """Use the public opening and the first sentence of each README benefit."""
    readme = git("show", base + ":README.md")
    tagline = re.search(r"<h1\b[^>]*>([^<]+)</h1>", readme)
    lead = next((p for p in readme.split("\n\n") if p.startswith("Spacesuit ")), "")
    features = readme.partition("## What Spacesuit does\n")[2].partition("\n## ")[0]
    bullets = []
    for item in features.split("\n- ")[1:]:
        label, sep, description = " ".join(item.split()).partition("** ")
        if sep and label.startswith("**") and description:
            bullets.append(f"- {label}** " + description.split(". ", 1)[0].rstrip(".") + ".")
    if not lead or not bullets:
        raise ValueError("Supply a public introduction and benefits for the first release")
    opening = " ".join(lead.split()).split(". ", 1)[0].rstrip(".") + "."
    if tagline:
        opening = f"**{tagline[1]}**\n\n" + opening
    text = (opening + " This open-source CLI creates a Linux environment for each project "
            "so you can build and test code without installing every toolchain on your computer."
            "\n\nStart a fix in the Codex CLI, review the diff in VS Code and answer your "
            "agent's next question in Slack from your phone."
            "\n\n### Why Spacesuit?\n\n" + "\n".join(bullets))
    return re.sub(r"\]\((?!https?://|#)", f"]({URL}/blob/{base}/", text)


def first_release(base, version, body):
    """Keep installation and first use intact even when the agent edits the opening."""
    docs = f"{URL}/blob/{base}/docs"
    return f"""## Spacesuit v{version}

{body or introduction(base)}

### Supported platforms

| Host | Local runtime | Direct download |
| --- | --- | --- |
| macOS on Apple Silicon | OrbStack or Docker Desktop | `spacesuit-{version}-macos-arm64.dmg` |
| macOS on Intel | OrbStack or Docker Desktop | `spacesuit-{version}-macos-x86_64.dmg` |
| Windows 10 x64 | Docker Desktop | `spacesuit-{version}-windows-x86_64.zip` |

For local Docker, keep your computer on and connected while your agent works.
If you have a [Kubernetes cluster]({docs}/concepts/kubernetes.md) with Linux ARM64 or AMD64 nodes,
you can run the environment there so work continues while your computer is off.

### Install on macOS

Start OrbStack or Docker Desktop. For the stable release, use Homebrew on either Mac architecture.

```sh
brew tap littleware/spacesuit
brew install littleware/spacesuit/spacesuit
```

For a standalone install, download the DMG for your Mac and verify its checksum and signature.
Open it and run `./spacesuit-setup install` from the mounted volume.
Add `~/Library/Application Support/Spacesuit/bin` to your `PATH`. [macOS guide]({docs}/getting-started/macos.md)

### Install on Windows

Start Docker Desktop in Linux container mode. Download the Windows ZIP from the release assets,
verify its checksum, extract it and verify the installer signature.
Open PowerShell in the extracted folder and run the installer.

```powershell
.\\spacesuit-setup.exe install
```

Open a new terminal to use the updated user `PATH`. [Windows guide]({docs}/getting-started/windows.md)

### Your first project

This example uses local Docker. Install Git and the official Codex CLI, then sign in to Codex.
From a Git project with an `origin` remote, run these commands.

```sh
spacesuit doctor inspect
spacesuit init
spacesuit policy
```

Spacesuit creates a separate workspace from the remote. Local uncommitted changes stay in your checkout.
Review `.devcontainer/spacesuit.yaml` before launch. The starter configuration grants broad access to the host container engine.

Run `spacesuit launch --connect` to open Codex in the new environment.

### Learn more

[Your first project]({docs}/getting-started/first-project.md) · [How Spacesuit works]({docs}/concepts/how-it-works.md) · [Slack collaboration]({docs}/guides/radio-and-slack.md) · [Configuration]({docs}/reference/configuration.md) · [Documentation]({docs}/README.md)

[spacesuit.dev](https://spacesuit.dev) · [Apache License 2.0]({URL}/blob/{base}/LICENSE)"""


def update_text(changes, base):
    sections = []
    for heading in UPDATE_SECTIONS:
        bullets = []
        for section, title in changes:
            if section != heading:
                continue
            # Do not embed active Markdown, mentions or URLs from commit subjects.
            clean = re.sub(r"(?:https?://|@)\S+", "", title)
            clean = re.sub(r"[^\w .,/+#():-]", "", clean.replace("\u2014", "-")).strip()
            if clean and clean not in bullets:
                bullets.append(clean)
        if heading == "Migration Notes" and not bullets and any(k == "Breaking Changes" for k, _ in changes):
            bullets.append("Review the breaking changes before upgrading. Use the same installation "
                           f"channel and follow the [update and rollback guide]({URL}/blob/{base}/docs/operations/update-and-rollback.md).")
        if bullets:
            sections.append("### " + heading + "\n\n" + "\n".join("- " + s for s in bullets))
    if not sections:
        raise ValueError("Provide meaningful release highlights for these changes")
    return "\n\n".join(sections)


def check_notes(text, version):
    numbers(version)
    header, _, content = text.partition("\n\n")
    first = header == f"## Spacesuit v{version}"
    update = re.fullmatch(rf"## What's Changed \(v({VERSION}) to v{re.escape(version)}\)", header)
    if (not (first or update)
            or not content.strip() or len(text.encode()) > 24000
            or any(ord(c) < 32 and c != "\n" for c in text)
            or "\u2014" in unescape(text) or "<" in text or ">" in text):
        raise ValueError("Expected concise plain Markdown notes for the selected version")
    if update:
        content, _, link = content.rpartition("\n\n")
        prefix = f"[Full changelog]({URL}/compare/v{update[1]}..."
        if not re.fullmatch(re.escape(prefix) + r"[0-9a-f]{40}\)", link):
            raise ValueError("An update needs its full changelog")
    opening, *sections = re.split(r"^### ", content, flags=re.M)
    if not sections or re.search(r"^#", opening, re.M) or bool(opening.strip()) != first:
        raise ValueError("Use an introduction only for the first release, followed by Markdown sections")
    titles = []
    for section in sections:
        title, _, paragraph = section.partition("\n")
        if not paragraph.strip() or re.search(r"^#", paragraph, re.M):
            raise ValueError("Give each release section a title and a description")
        titles.append(title)
    expected = FIRST_SECTIONS if first else tuple(title for title in UPDATE_SECTIONS if title in titles)
    if tuple(titles) != expected:
        raise ValueError("Use the release guide's section names and order without duplicates")
    if "Breaking Changes" in titles and "Migration Notes" not in titles:
        raise ValueError("Provide migration steps for breaking changes")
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
    if previous:
        sections = body.strip() or update_text(changes, base)
        if any(k == "Breaking Changes" for k, _ in changes) and "### Breaking Changes" not in sections.splitlines():
            raise ValueError("Include the breaking changes in the selected range")
        notes = (f"## What's Changed (v{previous} to v{version})\n\n{sections}\n\n"
                 f"[Full changelog]({URL}/compare/v{previous}...{base})")
    else:
        notes = first_release(base, version, body.strip())
    return Plan(base, previous, current, version, check_notes(notes, version))
