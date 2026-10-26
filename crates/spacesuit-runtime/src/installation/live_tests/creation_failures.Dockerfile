ARG BASE_IMAGE
FROM ${BASE_IMAGE}
USER root
# K18: shared setup reads the host public key after app-server registration.
# Seed key generation remains the real executable's unchanged operation.
RUN <<'SH'
set -eu
mv /usr/bin/ssh-keygen /usr/bin/ssh-keygen.real
printf '#!/bin/sh\nif [ "${1-}" = -y ]; then exit 73; fi\nexec /usr/bin/ssh-keygen.real "$@"\n' > /usr/bin/ssh-keygen
chmod 0755 /usr/bin/ssh-keygen
SH
USER developer
