FROM rust:1.94-bookworm AS build

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY schemas ./schemas
RUN cargo build --locked --release --package spacesuit-radio --bin spacesuit-radio-hub

FROM cgr.dev/chainguard/wolfi-base@sha256:1d95114038f76513a9ace6fca107d5582b08c65981f81f61cb56bf7fd2ef216d

RUN apk upgrade --no-cache \
    && apk add --no-cache ca-certificates openssh-client openssh-keygen tini \
    && addgroup -g 10001 spacesuit \
    && adduser -D -H -u 10001 -G spacesuit -h /nonexistent -s /sbin/nologin spacesuit \
    && mkdir -p /var/lib/spacesuit/state /var/lib/spacesuit/secrets \
    && chown -R 10001:10001 /var/lib/spacesuit \
    && chmod 0700 /var/lib/spacesuit/state /var/lib/spacesuit/secrets

COPY --from=build /src/target/release/spacesuit-radio-hub /usr/local/bin/spacesuit-radio-hub

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Radio Hub"

USER 10001:10001
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/spacesuit-radio-hub"]
CMD ["run", "--state-root", "/var/lib/spacesuit/state", "--secrets-root", "/var/lib/spacesuit/secrets"]
