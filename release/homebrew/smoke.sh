#!/usr/bin/env bash
set -euo pipefail

# TC-ACC-PLATFORM-001 uses the dedicated tap's source formula and local bottle.
fail() { printf 'Homebrew precheck failed: %s\n' "$1" >&2; exit 1; }
[[ $# == 2 ]] || fail 'expected TAP_CHECKOUT TAP_REVISION'
[[ $(uname -s) == Darwin ]] || fail 'a native Mac is required'
source_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)
tap_root=$(cd "$1" && pwd -P)
[[ $2 =~ ^([0-9a-f]{40}|[0-9a-f]{64})$ ]] || fail 'expected a full tap commit'
[[ $(git -C "$tap_root" rev-parse HEAD) == "$2" ]] || fail 'tap revision differs from the reviewed commit'
for root in "$source_root" "$tap_root"; do
  changes=$(git -C "$root" status --porcelain --untracked-files=all)
  [[ -z $changes ]] || fail 'use clean checkouts for the source and tap'
done

scratch=$(mktemp -d "${TMPDIR:-/tmp}/spacesuit-homebrew.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
export XDG_CONFIG_HOME="$scratch/config" HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ANALYTICS=1
export HOMEBREW_NO_INSTALL_CLEANUP=1 HOMEBREW_NO_INSTALLED_DEPENDENTS_CHECK=1
cd "$source_root"
inputs=(--output "$scratch/collaboration.bundle.json")
if [[ -n ${SPACESUIT_COLLABORATION_BUNDLE:-} ]]; then
  inputs+=(--source-bundle "$SPACESUIT_COLLABORATION_BUNDLE")
fi
python3 -B packaging/collaboration/build_bundle.py "${inputs[@]}"
revision=$(git rev-parse HEAD)
python3 -B - "$revision" >"$scratch/release.json" <<'PY'
import json
from pathlib import Path
import sys
import tomllib

version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
print(json.dumps({"sourceRevision": sys.argv[1], "version": version}))
PY
(cd "$scratch" && shasum -a 256 collaboration.bundle.json release.json >SHA256SUMS)
checksum=$(shasum -a 256 "$scratch/SHA256SUMS" | cut -d' ' -f1)
printf 'Source %s, tap %s, input checksum %s\n' "$revision" "$2" "$checksum"
bash "$tap_root/.github/scripts/physical-precheck.sh" "$scratch" "$checksum"
