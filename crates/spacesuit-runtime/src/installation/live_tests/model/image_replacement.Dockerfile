# syntax=docker/dockerfile:1.7
ARG BASE_IMAGE
FROM ${BASE_IMAGE}
USER root
ENV PATH="/opt/spacesuit/k11-fixture:${PATH}"
RUN <<'SH'
set -eu
mkdir /opt/spacesuit/k11-fixture
printf 'interrupted-replacement\n' > /etc/spacesuit-image-selection
cat > /opt/spacesuit/k11-fixture/cp <<'COPY'
#!/bin/sh
set -eu
if test -f /seed/.replacement/protected; then
    if test ! -f /seed/.wp026-copy-interrupted; then
        /usr/bin/cp "$@"
        printf 'failed\n' > /seed/.wp026-copy-interrupted
        sync -f /seed
        exit 73
    elif test "$(cat /seed/.wp026-copy-interrupted)" = failed; then
        printf 'retried\n' > /seed/.wp026-copy-interrupted
        # Expose the real init restart while the primary is still waiting.
        sleep 5
    fi
fi
exec /usr/bin/cp "$@"
COPY
chmod 0755 /opt/spacesuit/k11-fixture/cp
SH
USER developer
