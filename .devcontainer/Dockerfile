# syntax=docker/dockerfile:1.7

FROM rust:1.94.1-bookworm@sha256:6ae102bdbf528294bc79ad6e1fae682f6f7c2a6e6621506ba959f9685b308a55 AS rust-toolchain

# Scanned Wolfi candidate; release aliases move only after WP-017 qualification.
FROM ghcr.io/littleware/spacesuit@sha256:175e43fccaf8db69f5f5eb46a1057a5285c3fc7b1686051a054a3dc1ed1f5f5d

ARG TARGETARCH
ARG K3D_VERSION=v5.9.0
ARG KUBECTL_VERSION=v1.36.4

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

RUN case "$TARGETARCH" in \
        amd64) \
            kubectl_sha=8b8f088da2dab964f853b38464033b1be15ede2839eca751482357c45abdd05a; \
            k3d_sha=06d8f25bc3a971c4eb29e0ff08429b180402db0f4dec838c9eac427e296800a0 \
            ;; \
        arm64) \
            kubectl_sha=0ecf44450ee6063bf19dd166a103ee6df4a9034455c2abce626e6eea657d73fb; \
            k3d_sha=03cde5cf23e6e8e67de5a039ecf26e5b85aca82fba3e5d13dadf904cd218a250 \
            ;; \
        *) exit 64 ;; \
    esac \
    && curl --fail --silent --show-error --location \
        "https://dl.k8s.io/release/${KUBECTL_VERSION}/bin/linux/${TARGETARCH}/kubectl" \
        --output /usr/local/bin/kubectl \
    && echo "${kubectl_sha}  /usr/local/bin/kubectl" | sha256sum --check --strict \
    && curl --fail --silent --show-error --location \
        "https://github.com/k3d-io/k3d/releases/download/${K3D_VERSION}/k3d-linux-${TARGETARCH}" \
        --output /usr/local/bin/k3d \
    && echo "${k3d_sha}  /usr/local/bin/k3d" | sha256sum --check --strict \
    && chmod 0755 /usr/local/bin/kubectl /usr/local/bin/k3d

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit project development environment"

WORKDIR /workspace
USER developer
