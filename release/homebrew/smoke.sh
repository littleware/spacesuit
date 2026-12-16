#!/usr/bin/env bash
set -euo pipefail

# Implements TC-ACC-PLATFORM-001 with a local DMG or the actual published tap.
live=false
if [[ $# == 3 && $1 == --tap ]]; then
  live=true
  tap_revision=$2
  source_revision=$3
  [[ $tap_revision =~ ^[0-9a-f]{40}$ && $source_revision =~ ^[0-9a-f]{40}$ ]]
elif [[ $# != 2 ]]; then
  echo 'Expected DMG and manifest, or --tap TAP_COMMIT SOURCE_COMMIT.' >&2
  exit 1
fi
[[ $(uname -s) == Darwin ]]
command -v brew >/dev/null
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ANALYTICS=1 HOMEBREW_NO_INSTALL_CLEANUP=1
if brew list --formula --versions spacesuit >/dev/null 2>&1; then
  echo 'Homebrew precheck requires Spacesuit not to be installed.' >&2
  exit 1
fi

script_directory=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
tap="spacesuit/precheck-$$"
if [[ $live == true ]]; then
  tap=littleware/tap
  if brew tap | grep -Fxq "$tap"; then
    echo 'Tap verification requires the tap not to exist already.' >&2
    exit 1
  fi
fi
scratch=$(mktemp -d "${TMPDIR:-/tmp}/spacesuit-homebrew.XXXXXX")
formula="$tap/spacesuit"
tap_created=false
cache_created=false
mounted=false
cleanup() {
  local status=$? attempt
  if [[ $tap_created == true ]]; then
    if brew list --formula --versions "$formula" >/dev/null 2>&1; then
      brew uninstall --formula "$formula" || status=1
    fi
    brew untap "$tap" || status=1
  fi
  if [[ $cache_created == true ]]; then
    rm -f "$cache" || status=1
    if [[ $live == true ]]; then rm -f "$cache.incomplete" || status=1; fi
  fi
  if [[ $mounted == true ]]; then
    for attempt in 1 2 3; do
      if hdiutil detach -quiet "$package_root"; then mounted=false; break; fi
      if [[ $attempt -lt 3 ]]; then sleep 1; fi
    done
  fi
  if [[ $mounted == true ]]; then
    echo "Homebrew cleanup retained the still-mounted package at $scratch" >&2
    status=1
  else
    rm -rf "$scratch" || status=1
  fi
  exit "$status"
}
trap cleanup EXIT

brew list --formula --versions | LC_ALL=C sort >"$scratch/before"
if [[ $live == true ]]; then
  tap_created=true
  brew tap "$tap" https://github.com/littleware/homebrew-spacesuit.git
  tap_root=$(brew --repository "$tap")
  git -C "$tap_root" fetch origin "$tap_revision"
  git -C "$tap_root" checkout --detach "$tap_revision"
  [[ $(git -C "$tap_root" rev-parse HEAD) == "$tap_revision" ]]
  cache=$(brew --cache --formula "$formula")
  [[ ! -e $cache && ! -L $cache && ! -e $cache.incomplete && ! -L $cache.incomplete ]] || { echo 'Expected an empty download cache.' >&2; exit 1; }
  cache_created=true
  brew fetch --formula "$formula"
  shasum -a 256 "$cache"
  hdiutil verify -quiet "$cache"
  package_root="$scratch/mount"
  mkdir "$package_root"
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$package_root" "$cache"
  mounted=true
  product_version=$(python3 - "$package_root" "$source_revision" <<'PY'
import hashlib
import json
from pathlib import Path
import platform
import sys

root = Path(sys.argv[1]).resolve()
manifest = json.loads((root / "release-manifest.json").read_text())
assert manifest["schema"] == "spacesuit.release-package/v2"
assert manifest["distributionTrust"] == "unsigned-precheck"
assert manifest["sourceRevision"] == sys.argv[2]
target = "aarch64" if platform.machine() == "arm64" else "x86_64"
assert manifest["target"] == f"{target}-apple-darwin"
for entry in manifest["files"]:
    path = (root / entry["path"]).resolve()
    assert path.is_relative_to(root)
    assert hashlib.sha256(path.read_bytes()).hexdigest() == entry["sha256"]
print(manifest["productVersion"])
PY
)
  SPACESUIT_FORMULA=$formula SPACESUIT_PRODUCT_VERSION=$product_version brew ruby -e \
    'raise "Test version must sort below public version" unless Formulary.factory(ENV.fetch("SPACESUIT_FORMULA")).version < Version.new(ENV.fetch("SPACESUIT_PRODUCT_VERSION"))'
else
  package_root=$(cd "$(dirname "$2")" && pwd -P)
  python3 - "$1" "$2" "$scratch/release.json" >"$scratch/identity" <<'PY'
import hashlib
import json
from pathlib import Path
import sys

dmg = Path(sys.argv[1])
manifest = json.loads(Path(sys.argv[2]).read_text())
version = manifest["productVersion"]
digest = "sha256:" + hashlib.sha256(dmg.read_bytes()).hexdigest()
assets = []
for asset_id, architecture in enumerate(("arm64", "x86_64"), 1):
    name = f"spacesuit-{version}-macos-{architecture}.dmg"
    assets.append({
        "id": asset_id, "name": name, "size": dmg.stat().st_size, "state": "uploaded",
        "digest": digest,
        "url": f"https://api.github.com/repos/littleware/spacesuit/releases/assets/{asset_id}",
        "browser_download_url": f"https://github.com/littleware/spacesuit/releases/download/v{version}/{name}",
    })
Path(sys.argv[3]).write_text(json.dumps({"tag_name": f"v{version}", "assets": assets}))
print(version)
print(manifest["sourceRevision"])
PY
  version=$(sed -n '1p' "$scratch/identity")
  revision=$(sed -n '2p' "$scratch/identity")
  python3 "$script_directory/render.py" --repository littleware/spacesuit \
    --version "$version" --revision "$revision" --release-json "$scratch/release.json" \
    >"$scratch/spacesuit.rb"

  brew tap-new --no-git "$tap"
  tap_created=true
  tap_root=$(brew --repository "$tap")
  cp "$scratch/spacesuit.rb" "$tap_root/Formula/spacesuit.rb"
  # Trust only our generated fixture, with no persistent Homebrew trust entry.
  export XDG_CONFIG_HOME="$scratch/config"
  brew trust --formula "$formula"
  cache=$(brew --cache --formula "$formula")
  [[ ! -e $cache && ! -L $cache ]] || { echo 'Refusing to replace an existing Homebrew download.' >&2; exit 1; }
  mkdir -p "$(dirname "$cache")"
  cp "$1" "$cache"
  cache_created=true
fi

# The local precheck seeds its cache; --tap must fetch the real published asset.
brew install --formula --build-from-source "$formula"
brew test "$formula"
cmp "$package_root/payload/spacesuit" "$(brew --prefix "$formula")/bin/spacesuit"
brew reinstall --formula --build-from-source "$formula"
brew test "$formula"
prefix=$(brew --prefix "$formula")
cmp "$package_root/payload/spacesuit" "$prefix/bin/spacesuit"
test -f "$prefix/etc/bash_completion.d/spacesuit"
test -f "$prefix/share/zsh/site-functions/_spacesuit"
test -s "$prefix/share/spacesuit/LICENSE"
test -s "$prefix/share/spacesuit/THIRD_PARTY_NOTICES.txt"
test -s "$prefix/share/spacesuit/RUST_LIBRARY_LICENSES.html"
brew uninstall --formula "$formula"
test ! -e "$prefix/bin/spacesuit"
brew list --formula --versions | LC_ALL=C sort >"$scratch/after"
cmp "$scratch/before" "$scratch/after"
printf 'Homebrew install, reinstall, identity and owned removal passed for %s\n' "$(uname -m)"
