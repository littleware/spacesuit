FROM rust:1.94-bookworm AS build

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY schemas ./schemas
RUN cargo build --locked --release --package spacesuit-radio --bin spacesuit-radio-hub

FROM debian:13-slim

RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get upgrade --yes \
    && apt-get install --yes --no-install-recommends ca-certificates openssh-client tini \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 spacesuit \
    && useradd --uid 10001 --gid 10001 --home-dir /nonexistent --no-create-home --shell /usr/sbin/nologin spacesuit \
    && install -d -o spacesuit -g spacesuit -m 0700 \
        /var/lib/spacesuit/state \
        /var/lib/spacesuit/secrets

COPY --from=build /src/target/release/spacesuit-radio-hub /usr/local/bin/spacesuit-radio-hub

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Radio Hub"

USER 10001:10001
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/spacesuit-radio-hub"]
CMD ["run", "--state-root", "/var/lib/spacesuit/state", "--secrets-root", "/var/lib/spacesuit/secrets"]
