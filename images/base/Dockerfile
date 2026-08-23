FROM rust:1.94.0-slim-bookworm@sha256:a86cada82e36ebd7a9bffed7548792c55a952fdb20718eea9278a936bcb76e62 AS supervisor-builder

COPY admission-supervisor.rs /src/admission-supervisor.rs

RUN rustc --edition=2024 -C opt-level=s -C strip=symbols -C panic=abort \
        /src/admission-supervisor.rs \
        -o /spacesuit-admission-supervisor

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

COPY --from=supervisor-builder --chmod=0555 /spacesuit-admission-supervisor /usr/local/bin/spacesuit-admission-supervisor

WORKDIR /workspace
USER developer

ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["/usr/local/bin/spacesuit-admission-supervisor"]
