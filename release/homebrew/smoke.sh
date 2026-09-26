#!/usr/bin/env bash
set -euo pipefail

# Implements TC-ACC-PLATFORM-001 with a disposable tap and the actual native DMG.
[[ $# == 2 && $(uname -s) == Darwin ]] || { echo 'Expected DMG and manifest on a native Mac.' >&2; exit 1; }
command -v brew >/dev/null
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ANALYTICS=1 HOMEBREW_NO_INSTALL_CLEANUP=1
if brew list --formula --versions spacesuit >/dev/null 2>&1; then
  echo 'Homebrew precheck requires Spacesuit not to be installed.' >&2
  exit 1
fi

script_directory=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
package_root=$(cd "$(dirname "$2")" && pwd -P)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/spacesuit-homebrew.XXXXXX")
tap="spacesuit/precheck-$$"
formula="$tap/spacesuit"
tap_created=false
cache_created=false
cleanup() {
  local status=$?
  if [[ $tap_created == true ]]; then
    if brew list --formula --versions "$formula" >/dev/null 2>&1; then
      brew uninstall --formula "$formula" || status=1
    fi
    brew untap "$tap" || status=1
  fi
  if [[ $cache_created == true ]]; then rm -f "$cache" || status=1; fi
  rm -rf "$scratch" || status=1
  exit "$status"
}
trap cleanup EXIT

brew list --formula --versions | LC_ALL=C sort >"$scratch/before"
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
cache=$(brew --cache --formula "$formula")
[[ ! -e $cache ]] || { echo 'Refusing to replace an existing Homebrew download.' >&2; exit 1; }
mkdir -p "$(dirname "$cache")"
cp "$1" "$cache"
cache_created=true

# Cache only this runner's native unsigned precheck; nothing is uploaded or published.
brew install --formula --build-from-source "$formula"
brew test "$formula"
cmp "$package_root/payload/spacesuit" "$(brew --prefix "$formula")/bin/spacesuit"
brew reinstall --formula --build-from-source "$formula"
brew test "$formula"
prefix=$(brew --prefix "$formula")
cmp "$package_root/payload/spacesuit" "$prefix/bin/spacesuit"
test -f "$prefix/etc/bash_completion.d/spacesuit"
test -f "$prefix/share/zsh/site-functions/_spacesuit"
test -s "$prefix/share/spacesuit/THIRD_PARTY_NOTICES.txt"
test -s "$prefix/share/spacesuit/RUST_LIBRARY_LICENSES.html"
brew uninstall --formula "$formula"
test ! -e "$prefix/bin/spacesuit"
brew list --formula --versions | LC_ALL=C sort >"$scratch/after"
cmp "$scratch/before" "$scratch/after"
printf 'Homebrew install, reinstall, identity and owned removal passed for %s\n' "$(uname -m)"
