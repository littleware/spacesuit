FROM ubuntu:24.04@sha256:33ceb71981b602c1a7443a53469e4dba065f7503eab3078a2d7a57a2ab987517

ARG TARGETARCH

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit network setup helper"

RUN test "$TARGETARCH" = "amd64" -o "$TARGETARCH" = "arm64" \
    && export DEBIAN_FRONTEND=noninteractive \
    && apt-get update \
    && apt-get install --yes --no-install-recommends iproute2 nftables \
    && rm -rf /var/lib/apt/lists/*

USER 0
ENTRYPOINT ["/usr/sbin/nft", "--file", "-"]
