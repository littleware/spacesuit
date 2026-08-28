# syntax=docker/dockerfile:1.7

ARG SPACESUIT_IMAGE=ghcr.io/littleware/spacesuit:latest

# Rust is copied from its official toolchain image so the final environment
# remains the same Debian 13 Spacesuit runtime used in every operating mode.
FROM rust:1.94.1-bookworm@sha256:6ae102bdbf528294bc79ad6e1fae682f6f7c2a6e6621506ba959f9685b308a55 AS rust-toolchain

FROM ${SPACESUIT_IMAGE}

USER root
SHELL ["/bin/bash", "-o", "pipefail", "-c"]

COPY --from=rust-toolchain /usr/local/cargo /usr/local/cargo
COPY --from=rust-toolchain /usr/local/rustup /usr/local/rustup

ENV PATH="/usr/local/cargo/bin:/home/developer/.cargo/bin:${PATH}"
ENV RUSTUP_HOME=/usr/local/rustup
ENV CARGO_HOME=/home/developer/.cargo

COPY --chmod=0444 spacesuit-path.sh /etc/profile.d/spacesuit-path.sh

RUN export DEBIAN_FRONTEND=noninteractive \
    && apt-get update \
    && apt-get install --yes --no-install-recommends \
        build-essential \
        gh \
        git-lfs \
        gnupg \
        libdbus-1-dev \
        libssl-dev \
        pkg-config \
        python3 \
        python3-venv \
        ripgrep \
    && install -d -m 0755 /etc/apt/keyrings \
    && curl --fail --silent --show-error --location \
        https://download.docker.com/linux/debian/gpg \
        --output /etc/apt/keyrings/docker.asc \
    && chmod a+r /etc/apt/keyrings/docker.asc \
    && echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/debian trixie stable" \
        > /etc/apt/sources.list.d/docker.list \
    && apt-get update \
    && apt-get install --yes --no-install-recommends \
        docker-buildx-plugin \
        docker-ce-cli \
        docker-compose-plugin \
    && rm -rf /var/lib/apt/lists/* \
    && rustup component add clippy rustfmt \
    && git lfs install --system \
    && git config --system credential.https://github.com.helper '!/usr/bin/gh auth git-credential' \
    && git config --system safe.directory /workspace \
    && install -d -o developer -g developer -m 0755 /home/developer/.cargo

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit development environment"

WORKDIR /workspace
USER developer
