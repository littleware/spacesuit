# syntax=docker/dockerfile:1.7

FROM rust:1.94-bookworm AS build

RUN CARGO_BUILD_JOBS=2 cargo install cargo-about --version 0.9.2 --locked --features cli

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY schemas ./schemas
COPY LICENSE ./
COPY release/about.toml release/third-party-notices.hbs ./release/
RUN install -d -m 0755 /notices/spacesuit \
    && cargo about generate --workspace --all-features --locked --fail \
        --config release/about.toml --output-file /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
        release/third-party-notices.hbs \
    && test -s /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
    && ! grep -Fq '<copyright holders>' /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
    && cp LICENSE /notices/spacesuit/LICENSE \
    && cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" /notices/spacesuit/RUST_LIBRARY_LICENSES.html \
    && chmod 0444 /notices/spacesuit/*
RUN cargo build --locked --release --package spacesuit-radio --bin spacesuit-radio-hub

FROM cgr.dev/chainguard/wolfi-base@sha256:1d95114038f76513a9ace6fca107d5582b08c65981f81f61cb56bf7fd2ef216d AS runtime

RUN apk upgrade --no-cache \
    && apk add --no-cache ca-certificates openssh-client openssh-keygen tini \
    && addgroup -g 10001 spacesuit \
    && adduser -D -H -u 10001 -G spacesuit -h /nonexistent -s /sbin/nologin spacesuit \
    && mkdir -p /var/lib/spacesuit/state /var/lib/spacesuit/secrets \
    && chown -R 10001:10001 /var/lib/spacesuit \
    && chmod 0700 /var/lib/spacesuit/state /var/lib/spacesuit/secrets

COPY --from=build /src/target/release/spacesuit-radio-hub /usr/local/bin/spacesuit-radio-hub
COPY --from=build /notices/ /usr/share/licenses/

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Radio Hub"

USER 10001:10001
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/spacesuit-radio-hub"]
CMD ["run", "--state-root", "/var/lib/spacesuit/state", "--secrets-root", "/var/lib/spacesuit/secrets"]

FROM build AS os-notice-builder

COPY --from=runtime /lib/apk/db/installed /os/installed
COPY release/os-notice-sources.json /os/config.json
ARG TARGETARCH

# Only attribution data leaves this stage. Sources are read, never built.
RUN <<'SH'
set -eu
apt-get update
apt-get install -y --no-install-recommends bzip2 ca-certificates curl jq unzip xz-utils
awk 'BEGIN {RS=""; FS="\n"} {p=""; o=""; v=""; for (i=1; i<=NF; i++) {if ($i ~ /^P:/) p=substr($i,3); if ($i ~ /^o:/) o=substr($i,3); if ($i ~ /^V:/) v=substr($i,3)} print (o == "" ? p : o) "\t" v "\t" p}' /os/installed \
    | LC_ALL=C sort -u | jq -Rn '[inputs | split("\t") | {origin: .[0], version: .[1], name: .[2]}]' > /os/packages.json
jq -e --slurpfile packages /os/packages.json '.inputs as $known |
    ($packages[0] | length) > 0 and
    all($packages[0][]; . as $p | any($known[]; .origin == $p.origin and .version == $p.version and (.packages | index($p.name)) != null))' /os/config.json \
    || { echo 'Review OS notice inputs for the installed package versions before distributing this image.' >&2; exit 1; }
install -d -m 0755 /notices/os
jq --slurpfile packages /os/packages.json '
    ($packages[0] | map(.origin)) as $origins |
    .inputs |= map(select(.origin as $o | $origins | index($o))) |
    .archives |= map(select(any(.origins[]; . as $o | $origins | index($o)))) |
    .files |= map(select(any(.origins[]; . as $o | $origins | index($o)))) |
    if ($origins | index("gh")) == null then del(.githubCli) else . end
    ' /os/config.json > /os/selected.json
jq -c '.archives[]' /os/selected.json | while IFS= read -r entry; do
    origin="$(printf '%s' "$entry" | jq -er '.origins[0]')"
    curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 --max-time 180 "$(printf '%s' "$entry" | jq -er '.url')" -o /os/archive
    printf '%s  /os/archive\n' "$(printf '%s' "$entry" | jq -er '.sha256')" | sha256sum --check --strict
    printf '%s' "$entry" | jq -c '.files[]' | while IFS= read -r file; do
        member="$(printf '%s' "$file" | jq -er '.member')"
        destination="/notices/os/$origin/$(printf '%s' "$member" | cut -d/ -f2-)"
        install -d -m 0755 "$(dirname "$destination")"
        if test "$(printf '%s' "$entry" | jq -er '.format')" = zip; then
            unzip -p /os/archive "$member" > /os/notice
        else
            tar -xOf /os/archive -- "$member" > /os/notice
        fi
        if printf '%s' "$file" | jq -e 'has("lines")' > /dev/null; then
            destination="$destination.NOTICE"
            head -n "$(printf '%s' "$file" | jq -er '.lines')" /os/notice > "$destination"
        else
            cp /os/notice "$destination"
        fi
        printf '%s  %s\n' "$(printf '%s' "$file" | jq -er '.sha256')" "$destination" | sha256sum --check --strict
    done
    rm /os/archive
done
jq -c '.files[]' /os/selected.json | while IFS= read -r entry; do
    destination="/notices/os/$(printf '%s' "$entry" | jq -er '.path')"
    install -d -m 0755 "$(dirname "$destination")"
    curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 --max-time 180 "$(printf '%s' "$entry" | jq -er '.url')" -o "$destination"
    printf '%s  %s\n' "$(printf '%s' "$entry" | jq -er '.sha256')" "$destination" | sha256sum --check --strict
done

cp /os/selected.json /notices/os/SOURCE.json
printf '%s\n' \
    'Original OS source-package notice supersets. SOURCE.json records reviewed versions, original notice hashes, public sources and package recipes.' \
    'The recipes are .melange.yaml in the public APK control archive. Supplier license declarations are retained when a generated package has no separate notice file.' \
    'Hashes apply to the original uncompressed notice bytes. Files ending in .NOTICE contain the explicitly selected source header only.' \
    'For files ending in .gz, use gzip -cd file.gz to read the notice with the existing development-image tools.' \
    'Public source/attestation distribution must accompany the final release; source availability here is not a publication attestation.' \
    > /notices/os/README.txt
find /notices/os -type d -exec chmod 0755 '{}' +
find /notices/os -type f -exec chmod 0444 '{}' +
test "$(find /notices -type f -printf '%s\n' | awk '{sum += $1} END {print sum}')" -lt 5242880
rm -rf /os /var/lib/apt/lists/*
SH

FROM runtime
COPY --from=os-notice-builder /notices/os/ /usr/share/licenses/os/
