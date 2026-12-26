# syntax=docker/dockerfile:1.7

FROM cgr.dev/chainguard/glibc-dynamic@sha256:a6de5304f0918018c49bb04bc21f39e6ca8495b5dca2db3a4afe2ae85b466763 AS runtime-base-input

FROM rust:1.100.1-alpine@sha256:2f8c15e04967a212aa08ed42123f793030e0db65b3d5da840b54cc48ef4bd51b AS build

ADD --checksum=sha256:f2309e4e7cd6fbb25c4c8d68e69c728936dec58a0cb7940dcb382d5be32aa52b https://static.crates.io/crates/cargo-about/cargo-about-0.9.3.crate /tmp/cargo-about.crate
COPY release/cargo-about/Cargo.lock /tmp/cargo-about/Cargo.lock
RUN tar xzf /tmp/cargo-about.crate --strip-components=1 -C /tmp/cargo-about --exclude=cargo-about-0.9.3/Cargo.lock \
    && CARGO_BUILD_JOBS=4 cargo install --path /tmp/cargo-about --locked --features cli

COPY --from=runtime-base-input /lib/apk/db/installed /notices/os/installed.apk.txt
COPY release/os-package-sources.json /notices/os/SOURCE.json
RUN chmod 0444 /notices/os/*

# Preserve the original Docker CLI vendor attributions and matching Go license.
ADD --checksum=sha256:2e474a9b07810b0505655b87c5bf405525a1a3ecbc95b56301a83504fdca578d https://codeload.github.com/docker/cli/tar.gz/57d3ebd50e85d419aea23dcbab0d012e0863e930 /tmp/docker-cli-source.tar.gz
ADD --checksum=sha256:911f8f5782931320f5b8d1160a76365b83aea6447ee6c04fa6d5591467db9dad https://raw.githubusercontent.com/golang/go/go1.27.5/LICENSE /notices/docker-cli/go/LICENSE
RUN install -d -m 0755 /tmp/docker-cli-source \
    && tar -xzf /tmp/docker-cli-source.tar.gz -C /tmp/docker-cli-source --strip-components=1 \
    && cd /tmp/docker-cli-source \
    && find . -type f \( -iname 'LICENSE*' -o -iname 'NOTICE*' -o -iname 'COPYING*' -o -iname 'COPYRIGHT*' \) \
        -exec sh -ec 'for file do install -D -m 0444 "$file" "/notices/docker-cli/$file"; done' sh '{}' + \
    && cp vendor.mod vendor.sum vendor/modules.txt /notices/docker-cli/ \
    && printf '%s\n' \
        'Docker CLI 29.10.2; commit 57d3ebd50e85d419aea23dcbab0d012e0863e930; Go 1.27.5.' \
        'Source: https://github.com/docker/cli/tree/57d3ebd50e85d419aea23dcbab0d012e0863e930' \
        'Go source: https://github.com/golang/go/tree/go1.27.5' \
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

FROM docker.io/library/docker:29.10.2-cli@sha256:7033d6e9290fd5ef08d3844decb87257ec87670a62865d5be57f8fa10bbb3a08 AS docker-cli

FROM cgr.dev/chainguard/wolfi-base@sha256:cfff18f50a493b2187d38f35387a4ba2c906ecbc9fc80c3434fdb526837ed063 AS network-tools
RUN apk upgrade --no-cache \
    && apk add --no-cache nftables=1.1.7-r0 iproute2=7.2.0-r0 libcap-utils=2.78-r4 \
    && test "$(nft --version)" = 'nftables v1.1.7 (Commodore Bullmoose #8)'
COPY --chmod=0444 release/os-package-sources.json /usr/share/licenses/os/SOURCE.json
RUN chmod 0755 /usr/share/licenses/os && install -m 0444 /lib/apk/db/installed /usr/share/licenses/os/installed.apk.txt

FROM network-tools AS network-engine
COPY --from=build /build-output/spacesuit-runtime-controller /usr/local/bin/spacesuit-runtime-controller
COPY --from=build /notices/spacesuit/ /usr/share/licenses/spacesuit/
# OCI bounds these capabilities; the non-root fixed executables also need them
# marked in the image. Normal Controller images have no elevated executable.
RUN setcap cap_net_admin,cap_sys_admin+ep /usr/local/bin/spacesuit-runtime-controller \
    && setcap cap_net_admin+ep /usr/bin/nft
USER 1000:1000
LABEL org.opencontainers.image.source="https://github.com/spacesuitdev/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Namespace Network Engine"
ENTRYPOINT ["/usr/local/bin/spacesuit-runtime-controller"]
CMD ["network-engine", "serve"]

FROM runtime-base-input AS runtime-base

USER 0:0

COPY --from=docker-cli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=build /notices/ /usr/share/licenses/

LABEL org.opencontainers.image.source="https://github.com/spacesuitdev/spacesuit"

FROM runtime-base AS codex-image-builder
COPY --from=build /build-output/spacesuit-codex-image-builder /usr/local/bin/spacesuit-codex-image-builder
LABEL org.opencontainers.image.title="Spacesuit Codex Image Builder"
ENTRYPOINT ["/usr/local/bin/spacesuit-codex-image-builder"]

FROM runtime-base AS runtime
COPY --chmod=0400 <<EOF /run/spacesuit-auth-source
EOF
COPY --from=build --chmod=0700 /state /var/lib/spacesuit/runtime-controller
COPY --from=build /build-output/spacesuit-runtime-controller /usr/local/bin/spacesuit-runtime-controller
LABEL org.opencontainers.image.title="Spacesuit Runtime Controller"

ENTRYPOINT ["/usr/local/bin/spacesuit-runtime-controller"]
CMD ["serve"]
