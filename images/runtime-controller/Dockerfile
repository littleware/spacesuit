FROM rust:1.94-bookworm AS build

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY schemas ./schemas
COPY images/system ./images/system
RUN cargo build --locked --release --package spacesuit-provider-docker --bin spacesuit-runtime-controller

FROM docker.io/library/docker@sha256:5fd70e50e710078a3c8c3eaa96c0e788740ee71934f48efce17573a47db7cf4b AS docker-cli

FROM debian:13-slim

RUN install -d -m 0700 /var/lib/spacesuit/runtime-controller

COPY --from=docker-cli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=build /src/target/release/spacesuit-runtime-controller /usr/local/bin/spacesuit-runtime-controller

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Runtime Controller"

ENTRYPOINT ["/usr/local/bin/spacesuit-runtime-controller"]
CMD ["serve"]
