FROM rust:1.94-bookworm AS build

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY schemas ./schemas
COPY images/system ./images/system
RUN cargo build --locked --release --package spacesuit-provider-docker --bin spacesuit-runtime-controller \
    && install -d -m 0700 /state

FROM docker.io/library/docker:29.8.1-cli@sha256:018edbc908e08fcc9dbf029c812c34251e9b4719e6f71ca0e5eae2a987d014ca AS docker-cli

FROM cgr.dev/chainguard/glibc-dynamic@sha256:94ec8c23c45c7aad22b6ab400dc7e1b46dd36f4c71d6c7a3976c8ad4e36ca266

USER 0:0

COPY --from=build --chmod=0700 /state /var/lib/spacesuit/runtime-controller

COPY --from=docker-cli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=build /src/target/release/spacesuit-runtime-controller /usr/local/bin/spacesuit-runtime-controller

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit Runtime Controller"

ENTRYPOINT ["/usr/local/bin/spacesuit-runtime-controller"]
CMD ["serve"]
