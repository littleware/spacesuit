# syntax=docker/dockerfile:1.7

FROM rust:1.100.1-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS rust-toolchain

# Scanned Wolfi candidate; release aliases move only after WP-017 qualification.
FROM ghcr.io/spacesuitdev/spacesuit@sha256:c6c329e95f3f5a0d765642dac2357b7902efaa9081d1cd6fdbeaa2ae4a2a069f

USER root
SHELL ["/bin/bash", "-o", "pipefail", "-c"]

COPY --from=rust-toolchain /usr/local/cargo /usr/local/cargo
COPY --from=rust-toolchain /usr/local/rustup /usr/local/rustup

ENV PATH="/usr/local/cargo/bin:/home/developer/.cargo/bin:${PATH}"
ENV RUSTUP_HOME=/usr/local/rustup
ENV CARGO_HOME=/home/developer/.cargo

RUN apk add --no-cache \
        build-base \
        chromium \
        docker-cli \
        docker-cli-buildx \
        docker-compose \
        k3d=5.9.0-r13 \
        kubectl-1.36=1.36.4-r8 \
        python-3.12 \
        py3.12-jsonschema \
        py3.12-pip \
        py3.12-referencing \
        py3.12-pyyaml \
    && rustup component add clippy rustfmt \
    && printf '%s\n' \
        'export PATH="/usr/local/cargo/bin:/home/developer/.cargo/bin:${PATH}"' \
        > /etc/profile.d/spacesuit-project-path.sh \
    && chmod 0644 /etc/profile.d/spacesuit-project-path.sh \
    && install -d -o developer -g developer -m 0755 /home/developer/.cargo

RUN ln -s /usr/bin/kubectl-1.36 /usr/local/bin/kubectl

LABEL org.opencontainers.image.source="https://github.com/spacesuitdev/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit project development environment"

WORKDIR /workspace
USER developer
