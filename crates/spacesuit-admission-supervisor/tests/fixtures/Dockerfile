ARG SUPERVISOR_BUILD
ARG BASE_IMAGE
FROM ${SUPERVISOR_BUILD} AS fixture-builder
COPY tests/fixtures/preload.rs /src/preload.rs
COPY tests/fixtures/read-canaries.rs /src/read-canaries.rs
RUN rustc --edition=2024 --crate-type=cdylib -C panic=abort -C opt-level=s /src/preload.rs -o /preload.so \
    && rustc --edition=2024 -C panic=abort -C opt-level=s -C target-feature=+crt-static /src/read-canaries.rs -o /read-canaries

FROM ${BASE_IMAGE}
USER root
COPY --from=fixture-builder --chmod=0555 /spacesuit-admission-supervisor /spacesuit/admission-supervisor
COPY --from=fixture-builder --chmod=0555 /preload.so /spacesuit-test/preload.so
COPY --from=fixture-builder --chmod=0555 /read-canaries /spacesuit-test/read-canaries
RUN mkdir -p /spacesuit/ssh /spacesuit-test/path /etc/codex \
    && printf 'features.hooks = true\n' > /etc/codex/requirements.toml \
    && chown 0:0 /etc/codex /etc/codex/requirements.toml \
    && chmod 0755 /etc/codex \
    && chmod 0444 /etc/codex/requirements.toml \
    && printf '#!/bin/sh\necho executed > /tmp/spacesuit-preadmission-code\nexit 1\n' > /spacesuit-test/path/stat \
    && cp /spacesuit-test/path/stat /spacesuit-test/path/sha256sum \
    && chmod 0555 /spacesuit-test/path/stat /spacesuit-test/path/sha256sum \
    && ssh-keygen -q -t ed25519 -N '' -f /spacesuit/ssh/host_key \
    && cp /spacesuit/ssh/host_key.pub /spacesuit/ssh/authorized_keys \
    && chown -R 1000:1000 /spacesuit/ssh \
    && chmod 0500 /spacesuit/ssh \
    && chmod 0400 /spacesuit/ssh/* \
    && printf '#!/bin/sh\necho executed > /tmp/spacesuit-tampered-tini\n' > /usr/bin/tini \
    && printf '#!/bin/sh\necho executed > /tmp/spacesuit-tampered-supervisor\n' > /usr/local/bin/spacesuit-admission-supervisor \
    && printf 'echo executed > /tmp/spacesuit-tampered-profile\n' > /etc/profile
COPY --chmod=0444 tests/fixtures/sshd_config /spacesuit/ssh/sshd_config
RUN printf '/spacesuit-test/preload.so\n' > /etc/ld.so.preload
ENV LD_PRELOAD=/spacesuit-test/preload.so
USER 1000:1000
ENTRYPOINT ["/spacesuit/admission-supervisor"]
CMD ["serve"]
