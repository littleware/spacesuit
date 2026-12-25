#!/usr/bin/env bash
set -euo pipefail

fail() {
  printf 'PLATFORM_DISTRIBUTION_INVALID: %s\n' "$1" >&2
  exit 2
}

output_argument=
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
notice_tool="$repository/target/notice-tools/bin/cargo-about"
[[ $("$notice_tool" --version 2>/dev/null) == 'cargo-about 0.9.3' ]] ||
  fail 'packaging requires cargo-about 0.9.3; run python3 -B release/cargo-about/build.py'
rust_notices="$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html"
[[ -s $rust_notices ]] || fail 'the selected Rust toolchain is missing its library attributions'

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
bundle_arguments=(--output "$payload/collaboration.bundle.json")
if [[ -n ${SPACESUIT_COLLABORATION_BUNDLE:-} ]]; then
  bundle_arguments+=(--source-bundle "$SPACESUIT_COLLABORATION_BUNDLE")
fi
python3 "$repository/packaging/collaboration/build_bundle.py" "${bundle_arguments[@]}" >&2
chmod 0644 "$payload/collaboration.bundle.json"

"$notice_tool" generate --manifest-path "$repository/Cargo.toml" --workspace --all-features --locked --fail \
  --config "$repository/release/about.toml" --output-file "$root/THIRD_PARTY_NOTICES.txt" \
  "$repository/release/third-party-notices.hbs" || fail 'dependency notice generation failed'
[[ -s $root/THIRD_PARTY_NOTICES.txt ]] || fail 'dependency notices are empty'
if grep -Fq '<copyright holders>' "$root/THIRD_PARTY_NOTICES.txt"; then
  fail 'dependency notices contain unresolved copyright attributions'
fi
cp "$rust_notices" "$root/RUST_LIBRARY_LICENSES.html"
chmod 0644 "$root/THIRD_PARTY_NOTICES.txt" "$root/RUST_LIBRARY_LICENSES.html"

SPACESUIT_SOURCE_REVISION=$revision \
SPACESUIT_BUILD_ID="release-$version-${revision:0:12}" \
  cargo build --manifest-path "$repository/Cargo.toml" --locked --release \
    --package spacesuit-cli --bin spacesuit

binary="$repository/target/release/spacesuit"
[[ -f $binary ]] || fail 'the native release build did not produce spacesuit'
cp "$binary" "$payload/spacesuit"
cp "$repository/LICENSE" "$root/LICENSE"
chmod 0755 "$payload/spacesuit"

"$binary" completion bash >"$payload/spacesuit.bash"
"$binary" completion zsh >"$payload/_spacesuit"
chmod 0644 "$payload/spacesuit.bash" "$payload/_spacesuit" \
  "$root/LICENSE"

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
    ("payload/collaboration.bundle.json", "share/collaboration.bundle.json"),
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
TRUST=$trust \
  python3 <<'PY'
import hashlib
import json
import os

root = os.environ["PACKAGE_ROOT"]
paths = [
    "LICENSE",
    "THIRD_PARTY_NOTICES.txt",
    "RUST_LIBRARY_LICENSES.html",
    "spacesuit-setup",
    "payload/spacesuit",
    "payload/spacesuit.bash",
    "payload/_spacesuit",
    "payload/collaboration.bundle.json",
]
files = []
for relative in paths:
    with open(os.path.join(root, *relative.split("/")), "rb") as stream:
        digest = hashlib.sha256(stream.read()).hexdigest()
    files.append({"path": relative, "sha256": digest})

manifest = {
    "schema": "spacesuit.release-package/v2",
    "productVersion": os.environ["PRODUCT_VERSION"],
    "sourceRevision": os.environ["SOURCE_REVISION"],
    "target": os.environ["TARGET"],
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

# Reserve stdout for the package JSON and keep the submission ID out of the log.
if [[ $unsigned_precheck == false ]]; then
  codesign --force --timestamp --sign "$signing_identity" "$dmg"
  codesign --verify --strict --verbose=2 "$dmg"
  xcrun notarytool submit "$dmg" --keychain-profile "$notary_profile" --wait >/dev/null
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
fi >&2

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
