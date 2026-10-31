#!/usr/bin/env bash
set -euo pipefail

fail() {
  printf 'macOS package smoke failed: %s\n' "$1" >&2
  exit 1
}

homebrew=false
artifact_directory=
signing_identity=
notary_profile=
expected_team=
input_package=
expected_manifest=
expected_revision=
while (($#)); do
  case "$1" in
    --homebrew) homebrew=true; shift ;;
    --artifact-directory)
      (($# >= 2)) || fail 'missing artifact directory'
      artifact_directory=$2
      [[ $artifact_directory == /* && ! -e $artifact_directory ]] || fail 'artifact directory must be absolute and absent'
      shift 2 ;;
    --signing-identity|--notary-profile|--expected-team|--package|--manifest|--revision)
      (($# >= 2)) || fail 'missing package verification argument'
      case "$1" in
        --signing-identity) signing_identity=$2 ;;
        --notary-profile) notary_profile=$2 ;;
        --expected-team) expected_team=$2 ;;
        --package) input_package=$2 ;;
        --manifest) expected_manifest=$2 ;;
        --revision) expected_revision=$2 ;;
      esac
      shift 2 ;;
    *) fail 'unknown package smoke argument' ;;
  esac
done

[[ $(uname -s) == Darwin ]] || fail 'a native Mac is required'
script_directory=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
repository=$(cd "$script_directory/../../.." && pwd -P)
if [[ -n $input_package ]]; then
  [[ $input_package == /* && -f $input_package && -f $expected_manifest && -n $expected_revision && -n $expected_team ]] ||
    fail 'downloaded-package checks require an absolute DMG, manifest, revision and expected Apple team'
  [[ -z $signing_identity && -z $notary_profile ]] || fail 'downloaded-package checks do not rebuild or sign'
else
  expected_revision=$(git -C "$repository" rev-parse HEAD)
fi
scratch=$(mktemp -d "${TMPDIR:-/tmp}/spacesuit-macos-package.XXXXXX")
mount_point="$scratch/mount"
mounted=false
dirty_probe="$repository/.spacesuit-macos-package-dirty-probe.$$"
cleanup() {
  local status=$? attempt
  if [[ $mounted == true ]]; then
    for attempt in 1 2 3; do
      if hdiutil detach -quiet "$mount_point"; then
        mounted=false
        break
      fi
      if [[ $attempt -lt 3 ]]; then sleep 1; fi
    done
  fi
  if ! rm -f "$dirty_probe"; then
    [[ $status -ne 0 ]] || status=1
  fi
  if [[ $mounted == true ]]; then
    printf 'macOS package cleanup: DMG is still mounted; retained %s\n' "$scratch" >&2
    [[ $status -ne 0 ]] || status=1
  elif ! rm -rf "$scratch"; then
    [[ $status -ne 0 ]] || status=1
  fi
  exit "$status"
}
trap cleanup EXIT

if [[ -z $input_package ]]; then
if bash "$repository/packaging/macos/package.sh" \
  --output-directory "$scratch/rejected" >/dev/null 2>&1; then
  fail 'packaging without release trust or explicit precheck mode was accepted'
fi
[[ ! -e $scratch/rejected ]] || fail 'rejected packaging mutated the output path'

touch "$dirty_probe"
if bash "$repository/packaging/macos/package.sh" \
  --output-directory "$scratch/rejected-dirty" \
  --unsigned-precheck >/dev/null 2>&1; then
  fail 'packaging from a dirty source tree was accepted'
fi
rm -f "$dirty_probe"
[[ ! -e $scratch/rejected-dirty ]] || fail 'dirty-source rejection mutated the output path'

package_arguments=(--unsigned-precheck)
if [[ -n $signing_identity || -n $notary_profile ]]; then
  [[ -n $signing_identity && -n $notary_profile && -n $expected_team ]] || fail 'signed builds require identity, notary profile and expected Apple team'
  package_arguments=(--signing-identity "$signing_identity" --notary-profile "$notary_profile")
fi
package_json=$(bash "$repository/packaging/macos/package.sh" \
  --output-directory "$scratch/dist" "${package_arguments[@]}")

read_json() {
  printf '%s' "$package_json" | python3 -c "import json,sys; print(json.load(sys.stdin)[$1])"
}
name=$(read_json '"name"')
dmg=$(read_json '"dmg"')
else
  dmg=$input_package
  name=$(basename "$dmg" .dmg)
fi

(cd "$(dirname "$dmg")" && shasum -a 256 -c "$(basename "$dmg").sha256")
hdiutil verify -quiet "$dmg"
mkdir "$mount_point"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount_point" "$dmg"
mounted=true
package_root=$mount_point
[[ -f $package_root/release-manifest.json ]] || fail 'the DMG omitted its release manifest'
if [[ -n $expected_manifest ]]; then
  cmp -s "$expected_manifest" "$package_root/release-manifest.json" || fail 'the downloaded DMG and manifest differ'
fi
trust=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["distributionTrust"])' "$package_root/release-manifest.json")
if [[ -n $input_package || -n $signing_identity ]]; then
  [[ $trust == developer-id-notarized ]] || fail 'signed package verification requires Developer ID and notarization'
  for executable in "$dmg" "$package_root/spacesuit-setup" "$package_root/payload/spacesuit"; do
    codesign --verify --strict --verbose=2 "$executable"
    team=$(codesign --display --verbose=4 "$executable" 2>&1 | sed -n 's/^TeamIdentifier=//p')
    [[ $team == "$expected_team" ]] || fail 'the package was signed by a different Apple team'
  done
  xcrun stapler validate "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
else
  [[ $trust == unsigned-precheck && $name == *-unsigned-precheck ]] || fail 'the precheck artifact is not unmistakably marked unsigned'
fi

python3 - "$package_root/release-manifest.json" "$expected_revision" <<'PY'
import json
import hashlib
from pathlib import Path
import sys

with open(sys.argv[1], encoding="utf-8") as stream:
    manifest = json.load(stream)
if manifest["schema"] != "spacesuit.release-package/v2" or manifest["sourceRevision"] != sys.argv[2]:
    raise SystemExit("the package source revision does not match the clean checkout")
files = {entry["path"]: entry["sha256"] for entry in manifest["files"]}
root = Path(sys.argv[1]).parent
expected = {"LICENSE", "THIRD_PARTY_NOTICES.txt", "RUST_LIBRARY_LICENSES.html", "spacesuit-setup",
            "payload/spacesuit", "payload/spacesuit.bash", "payload/_spacesuit", "payload/collaboration.bundle.json"}
if set(files) != expected or len(files) != len(manifest["files"]):
    raise SystemExit("the package inventory differs")
for path, digest in files.items():
    if (root / path).is_symlink() or hashlib.sha256((root / path).read_bytes()).hexdigest() != digest:
        raise SystemExit("the package file is missing or its digest differs")
PY

case $(uname -m) in
  arm64) expected_architecture=arm64 ;;
  x86_64) expected_architecture=x86_64 ;;
  *) fail 'unexpected native architecture' ;;
esac
[[ $(lipo -archs "$package_root/payload/spacesuit") == "$expected_architecture" ]] ||
  fail 'spacesuit was not built for the native architecture'
[[ $(lipo -archs "$package_root/spacesuit-setup") == "$expected_architecture" ]] ||
  fail 'spacesuit-setup was not built for the native architecture'
bash -n "$package_root/payload/spacesuit.bash"
zsh -n "$package_root/payload/_spacesuit"

tampered_root="$scratch/tampered-package"
cp -R "$package_root" "$tampered_root"
printf '\ntampered\n' >>"$tampered_root/payload/spacesuit"
if "$tampered_root/spacesuit-setup" install --root "$scratch/tampered-install" \
  >/dev/null 2>&1; then
  fail 'the package-bound setup accepted a substituted payload'
fi
[[ ! -e $scratch/tampered-install/bin/spacesuit ]] ||
  fail 'rejected substituted payload installed an executable'
[[ ! -e $scratch/tampered-install/install-manifest.json ]] ||
  fail 'rejected substituted payload created an ownership manifest'

mounted_root="$mount_point"
[[ -f $mounted_root/release-manifest.json ]] || fail 'the DMG omitted its release manifest'

install_root="$scratch/installed/Spacesuit"
"$mounted_root/spacesuit-setup" install --root "$install_root"
"$install_root/bin/spacesuit" --version --format json >"$scratch/installed-version.json"
python3 - "$package_root/release-manifest.json" "$scratch/installed-version.json" <<'PY'
import json, platform, sys
manifest = json.load(open(sys.argv[1]))
identity = json.load(open(sys.argv[2]))["product"]
architecture = {"arm64": "arm64", "x86_64": "amd64"}[platform.machine()]
target = {"arm64": "aarch64-apple-darwin", "amd64": "x86_64-apple-darwin"}[architecture]
if (identity["sourceRevision"] != manifest["sourceRevision"] or identity["productVersion"] != manifest["productVersion"]
        or identity["targetOs"] != "macos" or identity["targetArchitecture"] != architecture or manifest["target"] != target):
    raise SystemExit("installed command does not match the frozen native package")
PY
"$install_root/bin/spacesuit" completion bash >"$scratch/generated.bash"
"$install_root/bin/spacesuit" completion zsh >"$scratch/generated.zsh"
cmp -s "$scratch/generated.bash" "$install_root/completions/spacesuit.bash" ||
  fail 'installed Bash completion diverged from the installed CLI'
cmp -s "$scratch/generated.zsh" "$install_root/completions/_spacesuit" ||
  fail 'installed Zsh completion diverged from the installed CLI'
[[ $(stat -f '%Lp' "$install_root/bin/spacesuit") == 755 ]] ||
  fail 'the installed binary mode is not 0755'
[[ $(stat -f '%Lp' "$install_root/completions/spacesuit.bash") == 644 ]] ||
  fail 'the installed completion mode is not 0644'

printf 'foreign\n' >"$install_root/foreign.txt"
"$mounted_root/spacesuit-setup" install --root "$install_root"
printf '\n# modified\n' >>"$install_root/completions/spacesuit.bash"
if "$mounted_root/spacesuit-setup" uninstall --root "$install_root" >/dev/null 2>&1; then
  fail 'uninstall accepted a modified owned file'
fi
[[ -f $install_root/foreign.txt ]] || fail 'failed uninstall removed a foreign file'
cp "$mounted_root/payload/spacesuit.bash" "$install_root/completions/spacesuit.bash"
chmod 0644 "$install_root/completions/spacesuit.bash"
"$mounted_root/spacesuit-setup" uninstall --root "$install_root"
[[ -f $install_root/foreign.txt ]] || fail 'uninstall removed a foreign file'
[[ ! -e $install_root/bin/spacesuit ]] || fail 'uninstall retained an owned executable'
[[ ! -e $install_root/install-manifest.json ]] || fail 'uninstall retained its ownership manifest'

if [[ $homebrew == true ]]; then
  bash "$repository/release/homebrew/smoke.sh" "$dmg" "$package_root/release-manifest.json"
fi

if [[ -n $artifact_directory ]]; then
  mkdir "$artifact_directory"
  cp "$dmg" "$dmg.sha256" "$artifact_directory/"
  cp "$package_root/release-manifest.json" "$artifact_directory/$name.manifest.json"
fi

printf 'macOS package assertions passed for %s (%s)\n' "$expected_architecture" "$trust"
