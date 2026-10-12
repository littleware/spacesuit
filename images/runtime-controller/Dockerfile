# syntax=docker/dockerfile:1.7

FROM rust:1.94-bookworm AS build

RUN CARGO_BUILD_JOBS=2 cargo install cargo-about --version 0.9.2 --locked --features cli

# Preserve the original Docker CLI vendor attributions and matching Go license.
ADD --checksum=sha256:0a7c608908e850d4393678cd5eb1031d04d3ad070031832a9823fee42d1c0dbf https://codeload.github.com/docker/cli/tar.gz/4a63305d74332de5ceba7fcbccbc3cbb7412f5ba /tmp/docker-cli-source.tar.gz
ADD --checksum=sha256:911f8f5782931320f5b8d1160a76365b83aea6447ee6c04fa6d5591467db9dad https://raw.githubusercontent.com/golang/go/go1.26.8/LICENSE /notices/docker-cli/go/LICENSE
RUN install -d -m 0755 /tmp/docker-cli-source \
    && tar -xzf /tmp/docker-cli-source.tar.gz -C /tmp/docker-cli-source --strip-components=1 \
    && cd /tmp/docker-cli-source \
    && find . -type f \( -iname 'LICENSE*' -o -iname 'NOTICE*' -o -iname 'COPYING*' -o -iname 'COPYRIGHT*' \) \
        -exec cp --parents '{}' /notices/docker-cli/ \; \
    && cp vendor.mod vendor.sum vendor/modules.txt /notices/docker-cli/ \
    && printf '%s\n' \
        'Docker CLI 29.8.1; commit 4a63305d74332de5ceba7fcbccbc3cbb7412f5ba; Go 1.26.8.' \
        'Source: https://github.com/docker/cli/tree/4a63305d74332de5ceba7fcbccbc3cbb7412f5ba' \
        'Go source: https://github.com/golang/go/tree/go1.26.8' \
        'Original source/vendor notices are preserved. vendor.mod, vendor.sum and modules.txt describe a vendor superset; not every module is linked into the CLI.' \
        > /notices/docker-cli/SOURCE.txt \
    && find /notices/docker-cli -type d -exec chmod 0755 '{}' + \
    && find /notices/docker-cli -type f -exec chmod 0444 '{}' + \
    && rm -rf /tmp/docker-cli-source /tmp/docker-cli-source.tar.gz

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY schemas ./schemas
COPY images/system ./images/system
COPY LICENSE ./
COPY release/about.toml release/third-party-notices.hbs ./release/
RUN install -d -m 0755 /notices/spacesuit \
    && cargo about generate --workspace --all-features --locked --fail \
        --config release/about.toml --output-file /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
        release/third-party-notices.hbs \
    && test -s /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
    && if grep -Fq '<copyright holders>' /notices/spacesuit/THIRD_PARTY_NOTICES.txt; then \
        awk '/^Used by:/ {owners=$0} /<copyright holders>/ {print owners; print "Review the original license attribution for these dependencies."}' /notices/spacesuit/THIRD_PARTY_NOTICES.txt; exit 1; fi \
    && cp LICENSE /notices/spacesuit/LICENSE \
    && cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" /notices/spacesuit/RUST_LIBRARY_LICENSES.html \
    && chmod 0444 /notices/spacesuit/*
RUN --mount=type=cache,id=spacesuit-runtime-controller-target,target=/src/target,sharing=locked \
    CARGO_BUILD_JOBS=4 cargo build --locked --release --package spacesuit-runtime --package spacesuit-provider-docker --bin spacesuit-runtime-controller --bin spacesuit-codex-image-builder \
    && install -D target/release/spacesuit-runtime-controller /build-output/spacesuit-runtime-controller \
    && install -D target/release/spacesuit-codex-image-builder /build-output/spacesuit-codex-image-builder
RUN install -d -m 0700 /state

FROM docker.io/library/docker:29.8.1-cli@sha256:018edbc908e08fcc9dbf029c812c34251e9b4719e6f71ca0e5eae2a987d014ca AS docker-cli

FROM cgr.dev/chainguard/wolfi-base@sha256:1d95114038f76513a9ace6fca107d5582b08c65981f81f61cb56bf7fd2ef216d AS network-tools
RUN apk upgrade --no-cache \
    && apk add --no-cache nftables=1.1.7-r0 iproute2=7.2.0-r0 libcap-utils=2.78-r4 \
    && test "$(nft --version)" = 'nftables v1.1.7 (Commodore Bullmoose #8)'

FROM network-tools AS network-runtime
COPY --from=build /build-output/spacesuit-runtime-controller /usr/local/bin/spacesuit-runtime-controller
COPY --from=build /notices/spacesuit/ /usr/share/licenses/spacesuit/
# OCI bounds these capabilities; the non-root fixed executables also need them
# marked in the image. Normal Controller images have no elevated executable.
RUN setcap cap_net_admin,cap_sys_admin+ep /usr/local/bin/spacesuit-runtime-controller \
    && setcap cap_net_admin+ep /usr/bin/nft
USER 1000:1000
LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Namespace Network Engine"
ENTRYPOINT ["/usr/local/bin/spacesuit-runtime-controller"]
CMD ["network-engine", "serve"]

FROM cgr.dev/chainguard/glibc-dynamic@sha256:94ec8c23c45c7aad22b6ab400dc7e1b46dd36f4c71d6c7a3976c8ad4e36ca266 AS runtime-base

USER 0:0

COPY --from=docker-cli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=build /notices/ /usr/share/licenses/

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"

FROM runtime-base AS runtime
COPY --from=build --chmod=0700 /state /var/lib/spacesuit/runtime-controller
COPY --from=build /build-output/spacesuit-runtime-controller /usr/local/bin/spacesuit-runtime-controller
LABEL org.opencontainers.image.title="Spacesuit Runtime Controller"

ENTRYPOINT ["/usr/local/bin/spacesuit-runtime-controller"]
CMD ["serve"]

FROM build AS os-notice-builder

COPY --from=runtime /lib/apk/db/installed /os/installed
COPY --from=network-runtime /lib/apk/db/installed /os/network-installed
COPY release/os-notice-sources.json /os/config.json
ARG TARGETARCH

# Only attribution data leaves this stage. Sources are read, never built.
RUN <<'SH'
set -eu
apt-get update
apt-get install -y --no-install-recommends bzip2 ca-certificates curl jq unzip xz-utils
awk 'BEGIN {RS=""; FS="\n"} {p=""; o=""; v=""; for (i=1; i<=NF; i++) {if ($i ~ /^P:/) p=substr($i,3); if ($i ~ /^o:/) o=substr($i,3); if ($i ~ /^V:/) v=substr($i,3)} print (o == "" ? p : o) "\t" v "\t" p}' /os/installed /os/network-installed \
    | LC_ALL=C sort -u | jq -Rn '[inputs | split("\t") | {origin: .[0], version: .[1], name: .[2]}]' > /os/packages.json
jq -e --slurpfile packages /os/packages.json '.inputs as $known |
    ($packages[0] | length) > 0 and
    all($packages[0][]; . as $p | any($known[]; .origin == $p.origin and .version == $p.version and (.packages | index($p.name)) != null))' /os/config.json \
    || { jq -r --slurpfile packages /os/packages.json '.inputs as $known |
        $packages[0][] | . as $p |
        select(any($known[]; .origin == $p.origin and .version == $p.version and (.packages | index($p.name)) != null) | not) |
        "Unreviewed OS notice input: \(.origin) \(.version) (\(.name))"' /os/config.json >&2
        echo 'Review OS notice inputs for the installed package versions before distributing this image.' >&2; exit 1; }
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

FROM network-runtime AS network-engine
COPY --from=os-notice-builder /notices/os/ /usr/share/licenses/os/

FROM runtime-base AS codex-image-builder
COPY --from=build /build-output/spacesuit-codex-image-builder /usr/local/bin/spacesuit-codex-image-builder
COPY --from=os-notice-builder /notices/os/ /usr/share/licenses/os/
LABEL org.opencontainers.image.title="Spacesuit Codex Image Builder"
ENTRYPOINT ["/usr/local/bin/spacesuit-codex-image-builder"]

FROM runtime
COPY --from=os-notice-builder /notices/os/ /usr/share/licenses/os/
