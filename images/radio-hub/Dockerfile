# syntax=docker/dockerfile:1.7

FROM rust:1.100.1-alpine@sha256:2f8c15e04967a212aa08ed42123f793030e0db65b3d5da840b54cc48ef4bd51b AS build

ADD --checksum=sha256:f2309e4e7cd6fbb25c4c8d68e69c728936dec58a0cb7940dcb382d5be32aa52b https://static.crates.io/crates/cargo-about/cargo-about-0.9.3.crate /tmp/cargo-about.crate
COPY release/cargo-about/Cargo.lock /tmp/cargo-about/Cargo.lock
RUN tar xzf /tmp/cargo-about.crate --strip-components=1 -C /tmp/cargo-about --exclude=cargo-about-0.9.3/Cargo.lock \
    && CARGO_BUILD_JOBS=4 cargo install --path /tmp/cargo-about --locked --features cli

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
RUN chmod 0755 /usr/share/licenses/os && install -m 0444 /lib/apk/db/installed /usr/share/licenses/os/installed.apk.txt

LABEL org.opencontainers.image.source="https://github.com/spacesuitdev/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Radio Hub"

USER 10001:10001
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/spacesuit-radio-hub"]
CMD ["run", "--state-root", "/var/lib/spacesuit/state", "--secrets-root", "/var/lib/spacesuit/secrets"]
