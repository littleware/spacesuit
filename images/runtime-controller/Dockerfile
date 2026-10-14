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
    && ! grep -Fq '<copyright holders>' /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
    && cp LICENSE /notices/spacesuit/LICENSE \
    && cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" /notices/spacesuit/RUST_LIBRARY_LICENSES.html \
    && chmod 0444 /notices/spacesuit/*
RUN cargo build --locked --release --package spacesuit-provider-docker --bin spacesuit-runtime-controller --bin spacesuit-codex-image-builder
RUN install -d -m 0700 /state

FROM docker.io/library/docker:29.8.1-cli@sha256:018edbc908e08fcc9dbf029c812c34251e9b4719e6f71ca0e5eae2a987d014ca AS docker-cli

FROM cgr.dev/chainguard/glibc-dynamic@sha256:94ec8c23c45c7aad22b6ab400dc7e1b46dd36f4c71d6c7a3976c8ad4e36ca266 AS runtime-base

USER 0:0

COPY --from=docker-cli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=build /notices/ /usr/share/licenses/

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"

FROM runtime-base AS codex-image-builder
COPY --from=build /src/target/release/spacesuit-codex-image-builder /usr/local/bin/spacesuit-codex-image-builder
LABEL org.opencontainers.image.title="Spacesuit Codex Image Builder"
ENTRYPOINT ["/usr/local/bin/spacesuit-codex-image-builder"]

FROM runtime-base AS runtime
COPY --from=build --chmod=0700 /state /var/lib/spacesuit/runtime-controller
COPY --from=build /src/target/release/spacesuit-runtime-controller /usr/local/bin/spacesuit-runtime-controller
LABEL org.opencontainers.image.title="Spacesuit Runtime Controller"

ENTRYPOINT ["/usr/local/bin/spacesuit-runtime-controller"]
CMD ["serve"]
