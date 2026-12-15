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

FROM cgr.dev/chainguard/wolfi-base@sha256:cfff18f50a493b2187d38f35387a4ba2c906ecbc9fc80c3434fdb526837ed063 AS runtime

RUN apk upgrade --no-cache \
    && apk add --no-cache ca-certificates openssh-client openssh-keygen tini \
    && addgroup -g 10001 spacesuit \
    && adduser -D -H -u 10001 -G spacesuit -h /nonexistent -s /sbin/nologin spacesuit \
    && mkdir -p /var/lib/spacesuit/state /var/lib/spacesuit/secrets \
    && chown -R 10001:10001 /var/lib/spacesuit \
    && chmod 0700 /var/lib/spacesuit/state /var/lib/spacesuit/secrets

COPY --from=build /src/target/release/spacesuit-radio-hub /usr/local/bin/spacesuit-radio-hub
COPY --from=build /notices/ /usr/share/licenses/
COPY --chmod=0444 release/os-package-sources.json /usr/share/licenses/os/SOURCE.json
RUN install -m 0444 /lib/apk/db/installed /usr/share/licenses/os/installed.apk.txt

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Radio Hub"

USER 10001:10001
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/spacesuit-radio-hub"]
CMD ["run", "--state-root", "/var/lib/spacesuit/state", "--secrets-root", "/var/lib/spacesuit/secrets"]
