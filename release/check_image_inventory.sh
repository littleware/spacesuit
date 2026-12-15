#!/usr/bin/env bash
# Verify the final layer, after the last package installation, as the runtime user.
set -euo pipefail
base=${1:?base image}
hub=${2:?Radio Hub image}
controller=${3:?Controller image}
engine=${4:?network engine image}

for image in "$base" "$hub" "$engine"; do
    docker run --rm --network none --read-only --cap-drop ALL --entrypoint /bin/sh "$image" -ec '
        test "$(id -u)" != 0
        test -s /usr/share/licenses/os/SOURCE.json
        test -r /usr/share/licenses/os/SOURCE.json
        test -s /usr/share/licenses/os/installed.apk.txt
        cmp /lib/apk/db/installed /usr/share/licenses/os/installed.apk.txt
    '
done

# The Controller has no shell. Read both files from one stopped container,
# without giving it a host socket, mounting credentials or running its code.
work=$(mktemp -d)
container=
cleanup() {
    if [[ -n $container ]]; then docker rm "$container" >/dev/null; fi
    rm -r "$work"
}
trap cleanup EXIT
container=$(docker create --network none --read-only --cap-drop ALL "$controller")
docker cp "$container:/lib/apk/db/installed" "$work/installed"
docker cp "$container:/usr/share/licenses/os/installed.apk.txt" "$work/notice"
docker cp "$container:/usr/share/licenses/os/SOURCE.json" "$work/source"
test -s "$work/installed"
cmp "$work/installed" "$work/notice"
cmp release/os-package-sources.json "$work/source"
docker cp "$container:/usr/local/bin/docker" "$work/docker"
docker rm "$container" >/dev/null
container=$(docker create --network none --read-only --cap-drop ALL "$base")
docker cp -L "$container:/usr/bin/gh" "$work/gh"

# The OS package inventory does not cover the Go standard library or modules.
for binary in "$work/docker" "$work/gh"; do
    govulncheck -mode=binary "$binary"
done
