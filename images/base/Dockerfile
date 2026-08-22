FROM ubuntu:24.04@sha256:33ceb71981b602c1a7443a53469e4dba065f7503eab3078a2d7a57a2ab987517

ARG TARGETARCH

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit base environment"

RUN test "$TARGETARCH" = "amd64" -o "$TARGETARCH" = "arm64" \
    && export DEBIAN_FRONTEND=noninteractive \
    && apt-get update \
    && apt-get install --yes --no-install-recommends \
        bash \
        ca-certificates \
        curl \
        dnsutils \
        git \
        iproute2 \
        iputils-ping \
        jq \
        less \
        locales \
        openssh-client \
        openssh-server \
        procps \
        sudo \
        tini \
    && rm -rf /var/lib/apt/lists/* \
    && groupmod --new-name developer ubuntu \
    && usermod --login developer --home /home/developer --move-home --shell /bin/bash ubuntu \
    && printf '%s\n' 'developer ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/developer \
    && chmod 0440 /etc/sudoers.d/developer \
    && install -d -o developer -g developer /workspace

WORKDIR /workspace
USER developer

# A provider must replace this fail-closed command with the pinned admission
# supervisor. Starting the image directly does not admit project work.
ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["/bin/false"]
