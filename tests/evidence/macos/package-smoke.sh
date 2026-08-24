#!/usr/bin/env bash
set -euo pipefail

fail() {
  printf 'macOS package smoke failed: %s\n' "$1" >&2
  exit 1
}

[[ $(uname -s) == Darwin ]] || fail 'a native Mac is required'
script_directory=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
repository=$(cd "$script_directory/../../.." && pwd -P)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/spacesuit-macos-package.XXXXXX")
mount_point="$scratch/mount"
mounted=false
dirty_probe="$repository/.spacesuit-macos-package-dirty-probe.$$"
cleanup() {
  if [[ $mounted == true ]]; then
    hdiutil detach -quiet "$mount_point" || true
  fi
  rm -f "$dirty_probe"
  rm -rf "$scratch"
}
trap cleanup EXIT

manifest="$scratch/image-compatibility-manifest.json"
cat >"$manifest" <<'JSON'
{"contractVersion":"spacesuit.image-compatibility/v1","imageReference":"ghcr.io/example/spacesuit","imageDigest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","platforms":["linux/amd64","linux/arm64"],"verificationEvidenceDigest":"sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","authenticityBinding":"signed-installed-binary"}
JSON

if bash "$repository/packaging/macos/package.sh" \
  --output-directory "$scratch/rejected" \
  --image-compatibility-manifest "$manifest" \
  --codex-version 0.149.0 >/dev/null 2>&1; then
  fail 'packaging without release trust or explicit precheck mode was accepted'
fi
[[ ! -e $scratch/rejected ]] || fail 'rejected packaging mutated the output path'

touch "$dirty_probe"
if bash "$repository/packaging/macos/package.sh" \
  --output-directory "$scratch/rejected-dirty" \
  --image-compatibility-manifest "$manifest" \
  --codex-version 0.149.0 \
  --unsigned-precheck >/dev/null 2>&1; then
  fail 'packaging from a dirty source tree was accepted'
fi
rm -f "$dirty_probe"
[[ ! -e $scratch/rejected-dirty ]] || fail 'dirty-source rejection mutated the output path'

package_json=$(bash "$repository/packaging/macos/package.sh" \
  --output-directory "$scratch/dist" \
  --image-compatibility-manifest "$manifest" \
  --codex-version 0.149.0 \
  --unsigned-precheck)

read_json() {
  printf '%s' "$package_json" | python3 -c "import json,sys; print(json.load(sys.stdin)[$1])"
}
name=$(read_json '"name"')
package_root=$(read_json '"packageRoot"')
dmg=$(read_json '"dmg"')
trust=$(read_json '"distributionTrust"')
[[ $trust == unsigned-precheck && $name == *-unsigned-precheck ]] ||
  fail 'the precheck artifact is not unmistakably marked unsigned'

python3 - "$package_root/release-manifest.json" "$(git -C "$repository" rev-parse HEAD)" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as stream:
    manifest = json.load(stream)
if manifest["sourceRevision"] != sys.argv[2]:
    raise SystemExit("the package source revision does not match the clean checkout")
PY

(cd "$(dirname "$dmg")" && shasum -a 256 -c "$(basename "$dmg").sha256")
hdiutil verify -quiet "$dmg"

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

mkdir "$mount_point"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount_point" "$dmg"
mounted=true
mounted_root="$mount_point"
[[ -f $mounted_root/release-manifest.json ]] || fail 'the DMG omitted its release manifest'

install_root="$scratch/installed/Spacesuit"
"$mounted_root/spacesuit-setup" install --root "$install_root"
"$install_root/bin/spacesuit" --version >/dev/null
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

printf 'macOS unsigned package precheck passed for %s\n' "$expected_architecture"
