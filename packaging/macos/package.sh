#!/usr/bin/env bash
set -euo pipefail

fail() {
  printf 'PLATFORM_DISTRIBUTION_INVALID: %s\n' "$1" >&2
  exit 2
}

output_argument=
image_manifest_argument=
codex_version=
signing_identity=
notary_profile=
unsigned_precheck=false

while (($#)); do
  case "$1" in
    --output-directory)
      (($# >= 2)) || fail 'missing value for --output-directory'
      output_argument=$2
      shift 2
      ;;
    --image-compatibility-manifest)
      (($# >= 2)) || fail 'missing value for --image-compatibility-manifest'
      image_manifest_argument=$2
      shift 2
      ;;
    --codex-version)
      (($# >= 2)) || fail 'missing value for --codex-version'
      codex_version=$2
      shift 2
      ;;
    --signing-identity)
      (($# >= 2)) || fail 'missing value for --signing-identity'
      signing_identity=$2
      shift 2
      ;;
    --notary-profile)
      (($# >= 2)) || fail 'missing value for --notary-profile'
      notary_profile=$2
      shift 2
      ;;
    --unsigned-precheck)
      unsigned_precheck=true
      shift
      ;;
    *)
      fail "unknown argument: $1"
      ;;
  esac
done

[[ $(uname -s) == Darwin ]] || fail 'macOS packaging requires a native Mac'
[[ -n $output_argument ]] || fail '--output-directory is required'
[[ -n $image_manifest_argument ]] || fail '--image-compatibility-manifest is required'
[[ -n $codex_version ]] || fail '--codex-version is required'
[[ $codex_version =~ ^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]] ||
  fail '--codex-version must be one exact SemVer release'
command -v python3 >/dev/null || fail 'python3 is required only to assemble the release package'
command -v hdiutil >/dev/null || fail 'hdiutil is unavailable'

if [[ $unsigned_precheck == true ]]; then
  [[ -z $signing_identity && -z $notary_profile ]] ||
    fail '--unsigned-precheck cannot be combined with release credentials'
else
  [[ -n $signing_identity && -n $notary_profile ]] ||
    fail 'release packaging requires --signing-identity and --notary-profile'
  command -v codesign >/dev/null || fail 'codesign is unavailable'
  command -v xcrun >/dev/null || fail 'xcrun is unavailable'
  command -v spctl >/dev/null || fail 'spctl is unavailable'
fi

script_directory=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
repository=$(cd "$script_directory/../.." && pwd -P)
[[ -z $(git -C "$repository" status --porcelain --untracked-files=all) ]] ||
  fail 'release packaging requires a clean tracked and untracked source tree'
output=$(python3 - "$output_argument" <<'PY'
import os
import sys
print(os.path.abspath(sys.argv[1]))
PY
)
[[ ! -e $output ]] || fail 'the package output directory must not already exist'

image_manifest_path=$(python3 - "$image_manifest_argument" <<'PY'
import os
import sys
print(os.path.abspath(sys.argv[1]))
PY
)
[[ -f $image_manifest_path && ! -L $image_manifest_path ]] ||
  fail 'the image compatibility manifest must be an existing regular file'

manifest_record=$(python3 - "$image_manifest_path" <<'PY'
import hashlib
import json
import re
import sys

with open(sys.argv[1], "rb") as stream:
    try:
        value = json.loads(stream.read().decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError):
        raise SystemExit("the image compatibility manifest is not valid UTF-8 JSON")

expected = {
    "authenticityBinding",
    "contractVersion",
    "imageDigest",
    "imageReference",
    "platforms",
    "verificationEvidenceDigest",
}
valid = (
    isinstance(value, dict)
    and set(value) == expected
    and value.get("contractVersion") == "spacesuit.image-compatibility/v1"
    and value.get("authenticityBinding") == "signed-installed-binary"
    and isinstance(value.get("imageReference"), str)
    and re.fullmatch(r"\S+", value["imageReference"]) is not None
    and isinstance(value.get("imageDigest"), str)
    and re.fullmatch(r"sha256:[0-9a-f]{64}", value["imageDigest"]) is not None
    and isinstance(value.get("verificationEvidenceDigest"), str)
    and re.fullmatch(r"sha256:[0-9a-f]{64}", value["verificationEvidenceDigest"])
    is not None
    and isinstance(value.get("platforms"), list)
    and sorted(value["platforms"]) == ["linux/amd64", "linux/arm64"]
    and len(value["platforms"]) == 2
)
if not valid:
    raise SystemExit("the image compatibility manifest does not match the closed release contract")

canonical = json.dumps(value, ensure_ascii=False, separators=(",", ":"))
print(canonical)
print(hashlib.sha256(canonical.encode("utf-8")).hexdigest())
PY
) || fail 'the image compatibility manifest is invalid'
manifest_json=${manifest_record%$'\n'*}
image_manifest_digest=${manifest_record##*$'\n'}

version=$(cargo metadata --manifest-path "$repository/Cargo.toml" --no-deps --format-version 1 |
  python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "spacesuit-cli"))')
revision=$(git -C "$repository" rev-parse HEAD)

case $(uname -m) in
  arm64)
    architecture=arm64
    target=aarch64-apple-darwin
    ;;
  x86_64)
    architecture=x86_64
    target=x86_64-apple-darwin
    ;;
  *)
    fail 'only native Apple Silicon and Intel packaging is supported'
    ;;
esac

suffix=
trust=developer-id-notarized
if [[ $unsigned_precheck == true ]]; then
  suffix=-unsigned-precheck
  trust=unsigned-precheck
fi
name="spacesuit-$version-macos-$architecture$suffix"
root="$output/$name"
payload="$root/payload"
mkdir -p "$payload"

SPACESUIT_IMAGE_COMPATIBILITY_MANIFEST=$manifest_json \
SPACESUIT_PINNED_CODEX_VERSION=$codex_version \
SPACESUIT_SOURCE_REVISION=$revision \
SPACESUIT_BUILD_ID="release-$version-${revision:0:12}" \
  cargo build --manifest-path "$repository/Cargo.toml" --locked --release \
    --package spacesuit-cli --bin spacesuit

binary="$repository/target/release/spacesuit"
[[ -f $binary ]] || fail 'the native release build did not produce spacesuit'
cp "$binary" "$payload/spacesuit"
cp "$repository/LICENSE" "$root/LICENSE"
printf '%s' "$manifest_json" >"$root/image-compatibility-manifest.json"
chmod 0755 "$payload/spacesuit"

"$binary" completion bash >"$payload/spacesuit.bash"
"$binary" completion zsh >"$payload/_spacesuit"
chmod 0644 "$payload/spacesuit.bash" "$payload/_spacesuit" \
  "$root/LICENSE" "$root/image-compatibility-manifest.json"

if [[ $unsigned_precheck == false ]]; then
  codesign --force --options runtime --timestamp --sign "$signing_identity" "$payload/spacesuit"
  codesign --verify --strict --verbose=2 "$payload/spacesuit"
fi

payload_binding=$(PACKAGE_ROOT=$root python3 <<'PY'
import hashlib
import json
import os

root = os.environ["PACKAGE_ROOT"]
sources = [
    ("payload/spacesuit", "bin/spacesuit"),
    ("payload/spacesuit.bash", "completions/spacesuit.bash"),
    ("payload/_spacesuit", "completions/_spacesuit"),
]
files = []
for source, target in sources:
    with open(os.path.join(root, *source.split("/")), "rb") as stream:
        files.append({"path": target, "sha256": hashlib.sha256(stream.read()).hexdigest()})
print(json.dumps({
    "schema": "spacesuit.macos-package-payload/v1",
    "files": files,
}, separators=(",", ":")))
PY
)

SPACESUIT_IMAGE_COMPATIBILITY_MANIFEST=$manifest_json \
SPACESUIT_PINNED_CODEX_VERSION=$codex_version \
SPACESUIT_SOURCE_REVISION=$revision \
SPACESUIT_BUILD_ID="release-$version-${revision:0:12}" \
SPACESUIT_MACOS_PACKAGE_BINDING=$payload_binding \
  cargo build --manifest-path "$repository/Cargo.toml" --locked --release \
    --package spacesuit-cli --bin spacesuit-setup

setup="$repository/target/release/spacesuit-setup"
[[ -f $setup ]] || fail 'the native release build did not produce spacesuit-setup'
cp "$setup" "$root/spacesuit-setup"
chmod 0755 "$root/spacesuit-setup"

if [[ $unsigned_precheck == false ]]; then
  codesign --force --options runtime --timestamp --sign "$signing_identity" "$root/spacesuit-setup"
  codesign --verify --strict --verbose=2 "$root/spacesuit-setup"
fi

PACKAGE_ROOT=$root \
PRODUCT_VERSION=$version \
SOURCE_REVISION=$revision \
TARGET=$target \
CODEX_VERSION=$codex_version \
IMAGE_MANIFEST_DIGEST=$image_manifest_digest \
TRUST=$trust \
  python3 <<'PY'
import hashlib
import json
import os

root = os.environ["PACKAGE_ROOT"]
paths = [
    "LICENSE",
    "image-compatibility-manifest.json",
    "spacesuit-setup",
    "payload/spacesuit",
    "payload/spacesuit.bash",
    "payload/_spacesuit",
]
files = []
for relative in paths:
    with open(os.path.join(root, *relative.split("/")), "rb") as stream:
        digest = hashlib.sha256(stream.read()).hexdigest()
    files.append({"path": relative, "sha256": digest})

manifest = {
    "schema": "spacesuit.release-package/v1",
    "productVersion": os.environ["PRODUCT_VERSION"],
    "sourceRevision": os.environ["SOURCE_REVISION"],
    "target": os.environ["TARGET"],
    "codexVersion": os.environ["CODEX_VERSION"],
    "imageCompatibilityManifestDigest": "sha256:" + os.environ["IMAGE_MANIFEST_DIGEST"],
    "distributionTrust": os.environ["TRUST"],
    "firstPartyExecutables": ["spacesuit-setup", "payload/spacesuit"],
    "files": files,
}
with open(os.path.join(root, "release-manifest.json"), "w", encoding="utf-8", newline="\n") as stream:
    json.dump(manifest, stream, indent=2)
    stream.write("\n")
PY
chmod 0644 "$root/release-manifest.json"

dmg="$output/$name.dmg"
hdiutil create -quiet -volname Spacesuit -srcfolder "$root" -format UDZO "$dmg"

if [[ $unsigned_precheck == false ]]; then
  codesign --force --timestamp --sign "$signing_identity" "$dmg"
  codesign --verify --strict --verbose=2 "$dmg"
  xcrun notarytool submit "$dmg" --keychain-profile "$notary_profile" --wait
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
fi

dmg_digest=$(shasum -a 256 "$dmg" | awk '{print $1}')
printf '%s  %s\n' "$dmg_digest" "$(basename "$dmg")" >"$dmg.sha256"

PACKAGE_NAME=$name PACKAGE_ROOT=$root DMG=$dmg DMG_DIGEST=$dmg_digest TRUST=$trust \
  python3 <<'PY'
import json
import os
print(json.dumps({
    "name": os.environ["PACKAGE_NAME"],
    "packageRoot": os.environ["PACKAGE_ROOT"],
    "dmg": os.environ["DMG"],
    "sha256": os.environ["DMG_DIGEST"],
    "distributionTrust": os.environ["TRUST"],
}, separators=(",", ":")))
PY
