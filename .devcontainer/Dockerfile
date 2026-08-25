FROM rust:1.94.1-bookworm@sha256:6ae102bdbf528294bc79ad6e1fae682f6f7c2a6e6621506ba959f9685b308a55

ARG TARGETARCH
ARG K3D_VERSION=v5.9.0
ARG KUBECTL_VERSION=v1.36.4

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

RUN export DEBIAN_FRONTEND=noninteractive \
    && apt-get update \
    && apt-get install --yes --no-install-recommends \
        bash \
        ca-certificates \
        chromium \
        curl \
        git \
        git-lfs \
        gnupg \
        gh \
        iproute2 \
        jq \
        less \
        libdbus-1-dev \
        libssl-dev \
        locales \
        nftables \
        openssh-client \
        openssh-server \
        pkg-config \
        procps \
        python3 \
        python3-pip \
        python3-venv \
        python3-yaml \
        ripgrep \
        sudo \
        tini \
    && install -d -m 0755 /etc/apt/keyrings \
    && curl --fail --silent --show-error --location \
        https://download.docker.com/linux/debian/gpg \
        --output /etc/apt/keyrings/docker.asc \
    && chmod a+r /etc/apt/keyrings/docker.asc \
    && echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/debian bookworm stable" \
        > /etc/apt/sources.list.d/docker.list \
    && apt-get update \
    && apt-get install --yes --no-install-recommends \
        docker-buildx-plugin \
        docker-ce-cli \
        docker-compose-plugin \
    && rm -rf /var/lib/apt/lists/*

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

RUN rustup component add clippy rustfmt \
    && git lfs install --system \
    && git config --system credential.https://github.com.helper '!/usr/bin/gh auth git-credential' \
    && git config --system safe.directory /workspace \
    && groupadd --gid 1000 developer \
    && useradd --uid 1000 --gid developer --create-home --shell /bin/bash developer \
    && printf '%s\n' 'developer ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/developer \
    && chmod 0440 /etc/sudoers.d/developer \
    && install -d -o developer -g developer /workspace

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit development environment"

WORKDIR /workspace
USER developer
ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["sleep", "infinity"]
