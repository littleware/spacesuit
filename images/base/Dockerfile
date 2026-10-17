# syntax=docker/dockerfile:1.7

FROM rust:1.94.0-slim-bookworm@sha256:a86cada82e36ebd7a9bffed7548792c55a952fdb20718eea9278a936bcb76e62 AS helper-builder

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY images/base/context-injector.rs /src/context-injector.rs
COPY images/base/commit-attribution-hook.rs /src/commit-attribution-hook.rs

RUN target="$(rustc -vV | sed -n 's/^host: //p')" \
    && RUSTFLAGS='-C target-feature=+crt-static' CARGO_PROFILE_RELEASE_PANIC=abort \
        CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --locked --release \
        --target "$target" --package spacesuit-admission-supervisor \
    && cp "target/$target/release/spacesuit-admission-supervisor" /spacesuit-admission-supervisor \
    && rustc --edition=2024 -C opt-level=s -C strip=symbols -C panic=abort \
        /src/context-injector.rs \
        -o /spacesuit-context-injector \
    && rustc --edition=2024 -C opt-level=s -C strip=symbols -C panic=abort \
        /src/commit-attribution-hook.rs \
        -o /spacesuit-codex-commit-attribution-hook

FROM rust:1.94.0-slim-bookworm@sha256:a86cada82e36ebd7a9bffed7548792c55a952fdb20718eea9278a936bcb76e62 AS attribution-tools

RUN CARGO_BUILD_JOBS=2 cargo install cargo-about --version 0.9.2 --locked --features cli

FROM attribution-tools AS agent-session-builder

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY LICENSE ./
COPY release/about.toml release/third-party-notices.hbs ./release/

RUN install -d -m 0755 /notices/spacesuit \
    && cargo about generate --workspace --all-features --locked --fail \
        --config release/about.toml --output-file /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
        release/third-party-notices.hbs \
    && test -s /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
    && ! grep -Fq '<copyright holders>' /notices/spacesuit/THIRD_PARTY_NOTICES.txt \
    && cp LICENSE /notices/spacesuit/LICENSE \
    && cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" /notices/spacesuit/RUST_LIBRARY_LICENSES.html \
    && chmod 0444 /notices/spacesuit/*

RUN CARGO_PROFILE_RELEASE_PANIC=abort \
    CARGO_PROFILE_RELEASE_STRIP=symbols \
    cargo build --locked --release --package spacesuit-agent-session

FROM attribution-tools AS upstream-notice-builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl git jq xz-utils \
    && rm -rf /var/lib/apt/lists/*

COPY release/codex-about.toml release/ripgrep-about.toml \
     release/upstream-notices.hbs release/upstream-notice-sources.json /upstream/config/

ARG TARGETARCH

RUN set -eu; \
    config=/upstream/config/upstream-notice-sources.json; \
    notices=/notices/codex/upstream; \
    export RUSTUP_TOOLCHAIN="$(rustup show active-toolchain | cut -d' ' -f1)"; \
    export CARGO_HOME=/upstream/cargo CARGO_NET_GIT_FETCH_WITH_CLI=true RAYON_NUM_THREADS=2; \
    install -d -m 0755 "$notices" /upstream/src; \
    for component in codex ripgrep; do \
        curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 --max-time 180 \
            "$(jq -er --arg component "$component" '.[$component].archive' "$config")" \
            -o /upstream/source.tar.gz; \
        printf '%s  %s\n' "$(jq -er --arg component "$component" '.[$component].sha256' "$config")" \
            /upstream/source.tar.gz | sha256sum --check --strict; \
        tar -xzf /upstream/source.tar.gz -C /upstream/src --no-same-owner; \
    done; \
    cd "/upstream/src/$(jq -er '.codex.sourceRoot' "$config")"; \
    printf '%s  Cargo.lock\n' "$(jq -er '.codex.originalLockSha256' "$config")" | sha256sum --check --strict; \
    cargo update --workspace; \
    printf '%s  Cargo.lock\n' "$(jq -er '.codex.normalizedLockSha256' "$config")" | sha256sum --check --strict; \
    for component in cli code-mode-host voice-host; do \
        cargo about generate --manifest-path "$component/Cargo.toml" --locked --fail \
            --config /upstream/config/codex-about.toml \
            --output-file "$notices/${component}.txt" /upstream/config/upstream-notices.hbs; \
    done; \
    cd "/upstream/src/$(jq -er '.ripgrep.sourceRoot' "$config")"; \
    cargo about generate --manifest-path Cargo.toml --all-features --locked --fail \
        --config /upstream/config/ripgrep-about.toml \
        --output-file "$notices/ripgrep.txt" /upstream/config/upstream-notices.hbs; \
    ! grep -Fq '<copyright holders>' "$notices"/*.txt; \
    jq -c '.files[]' "$config" | while IFS= read -r entry; do \
        destination="$notices/$(printf '%s' "$entry" | jq -er '.path')"; \
        install -d -m 0755 "$(dirname "$destination")"; \
        curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 --max-time 180 \
            "$(printf '%s' "$entry" | jq -er '.url')" -o /upstream/notice; \
        if test "$(printf '%s' "$entry" | jq -r '.encoding // "raw"')" = base64; then \
            base64 --decode /upstream/notice > "$destination"; \
        else cp /upstream/notice "$destination"; fi; \
        printf '%s  %s\n' "$(printf '%s' "$entry" | jq -er '.sha256')" "$destination" \
            | sha256sum --check --strict; \
    done; \
    jq -c --arg arch "$TARGETARCH" '.archives[] | select(.architecture == null or .architecture == $arch)' \
        "$config" | while IFS= read -r entry; do \
        destination="$notices/$(printf '%s' "$entry" | jq -er '.path')"; \
        install -d -m 0755 "$(dirname "$destination")"; \
        curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 --max-time 180 \
            "$(printf '%s' "$entry" | jq -er '.url')" -o /upstream/notice.tar.xz; \
        printf '%s  %s\n' "$(printf '%s' "$entry" | jq -er '.sha256')" /upstream/notice.tar.xz \
            | sha256sum --check --strict; \
        tar -xJOf /upstream/notice.tar.xz "$(printf '%s' "$entry" | jq -er '.member')" > "$destination"; \
        printf '%s  %s\n' "$(printf '%s' "$entry" | jq -er '.noticeSha256')" "$destination" \
            | sha256sum --check --strict; \
    done; \
    find "$notices" -type f -exec gzip -n '{}' +; \
    cp "$config" "$notices/SOURCE.json"; \
    printf '%s\n' 'Use gzip -cd <file.gz> to read the original or generated notice text.' \
        'SOURCE.json records the selected suppliers and checksums of decompressed notices.' \
        > "$notices/README.txt"; \
    find /notices -type d -exec chmod 0755 '{}' +; \
    find /notices -type f -exec chmod 0444 '{}' +; \
    test "$(find /notices -type f -printf '%s\n' | awk '{sum += $1} END {print sum}')" -lt 5242880; \
    cd /; \
    rm -rf /upstream

FROM cgr.dev/chainguard/wolfi-base@sha256:1d95114038f76513a9ace6fca107d5582b08c65981f81f61cb56bf7fd2ef216d AS runtime

ARG TARGETARCH

LABEL org.opencontainers.image.source="https://github.com/littleware/spacesuit"
LABEL org.opencontainers.image.title="Spacesuit development base"
LABEL io.github.littleware.spacesuit.contract="1"

RUN test "$TARGETARCH" = "amd64" -o "$TARGETARCH" = "arm64" \
    && apk upgrade --no-cache \
    && apk add --no-cache \
        bash \
        bind-tools \
        ca-certificates \
        coreutils \
        curl \
        diffutils \
        file \
        findutils \
        gh=2.102.0-r2 \
        git \
        glibc-locale-en \
        gnutar \
        grep \
        gzip \
        iproute2 \
        iputils \
        jq \
        less \
        libc-bin \
        libstdc++ \
        mount \
        nftables=1.1.7-r0 \
        openssh-client \
        openssh-server \
        openssh-keygen \
        openssh-keyscan \
        openssl \
        patch \
        procps \
        sed \
        shadow \
        sudo \
        tini \
        umount \
        unzip \
        util-linux \
        xz \
        zip \
    && rm -f /etc/ssh/ssh_host_*_key /etc/ssh/ssh_host_*_key.pub \
    && groupadd --gid 1000 developer \
    && useradd --uid 1000 --gid developer --create-home --shell /bin/bash developer \
    && install -d -m 0755 /etc/sudoers.d \
    && printf '%s\n' 'developer ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/developer \
    && chmod 0440 /etc/sudoers.d/developer \
    && install -d -o developer -g developer /workspace \
    && install -d -o root -g root -m 0711 /run/spacesuit \
    && install -d -o developer -g developer -m 0700 \
        /run/spacesuit/radio \
        /run/spacesuit/radio/inbox \
        /run/spacesuit/radio/outbox

ARG CODEX_RELEASE=latest

ADD --chmod=0444 https://api.github.com/repos/openai/codex/releases/${CODEX_RELEASE} /tmp/spacesuit-codex-release.json

RUN set -eux; \
    codex_tag="$(jq -er '.tag_name | strings | select(test("^rust-v[0-9]+\\.[0-9]+\\.[0-9]+([+-][0-9A-Za-z.-]+)?$"))' /tmp/spacesuit-codex-release.json)"; \
    codex_version="${codex_tag#rust-v}"; \
    case "$TARGETARCH" in \
        amd64) package_target=x86_64-unknown-linux-musl ;; \
        arm64) package_target=aarch64-unknown-linux-musl ;; \
        *) exit 1 ;; \
    esac; \
    package_name="codex-package-${package_target}.tar.gz"; \
    package_url="$(jq -er --arg name "$package_name" \
        '.assets | map(select(.name == $name)) | if length == 1 then .[0].browser_download_url else empty end' \
        /tmp/spacesuit-codex-release.json)"; \
    package_digest="$(jq -er --arg name "$package_name" \
        '.assets | map(select(.name == $name)) | if length == 1 then .[0].digest | strings | select(test("^sha256:[0-9a-f]{64}$")) else empty end' \
        /tmp/spacesuit-codex-release.json)"; \
    test "$package_url" = "https://github.com/openai/codex/releases/download/${codex_tag}/${package_name}"; \
    codex_source="$(curl --fail --location --proto '=https' --tlsv1.2 --retry 3 \
        "https://api.github.com/repos/openai/codex/commits/${codex_tag}" \
        | jq -er '.sha | strings | select(test("^[0-9a-f]{40}$"))')"; \
    for notice in LICENSE NOTICE codex-rs/vendor/bubblewrap/COPYING third_party/wezterm/LICENSE; do \
        destination="/usr/share/licenses/codex/${notice}"; \
        install -d -m 0755 "$(dirname "$destination")"; \
        curl --fail --location --proto '=https' --tlsv1.2 --retry 3 \
            --output "$destination" "https://raw.githubusercontent.com/openai/codex/${codex_source}/${notice}"; \
        test -s "$destination"; \
        chmod 0444 "$destination"; \
    done; \
    jq -n --arg release "$codex_tag" --arg source "$codex_source" --arg package_digest "$package_digest" \
        '{release: $release, sourceCommit: $source, packageDigest: $package_digest, source: ("https://github.com/openai/codex/tree/" + $source), scope: "Original project, Bubblewrap and vendored WezTerm notices. Rust and native dependency attributions are in upstream; voice notices remain in codex-resources/voice. OS packages are separately inventoried."}' \
        > /usr/share/licenses/codex/SOURCE.json; \
    chmod 0444 /usr/share/licenses/codex/SOURCE.json; \
    curl --fail --location --proto '=https' --tlsv1.2 --retry 3 \
        --output /tmp/codex-package.tar.gz "$package_url"; \
    echo "${package_digest#sha256:}  /tmp/codex-package.tar.gz" | sha256sum --check --strict; \
    package_members="$(tar --list --gzip --file /tmp/codex-package.tar.gz)"; \
    package_members="$(printf '%s\n' "$package_members" | LC_ALL=C sort)"; \
    core_members="$(printf '%s\n' \
        'bin/' \
        'bin/codex' \
        'bin/codex-code-mode-host' \
        'codex-package.json' \
        'codex-path/' \
        'codex-path/rg' \
        'codex-resources/' \
        'codex-resources/bwrap' | LC_ALL=C sort)"; \
    zsh_members="$(printf '%s\n' \
        'codex-resources/zsh/' \
        'codex-resources/zsh/bin/' \
        'codex-resources/zsh/bin/zsh' | LC_ALL=C sort)"; \
    voice_members="$(printf '%s\n' \
        'codex-resources/voice/' \
        'codex-resources/voice/NOTICE.md' \
        'codex-resources/voice/bin/' \
        'codex-resources/voice/bin/codex-voice-host' \
        'codex-resources/voice/lib/' \
        'codex-resources/voice/lib/gstreamer-1.0/' \
        'codex-resources/voice/lib/gstreamer-1.0/libgstapp.so' \
        'codex-resources/voice/lib/gstreamer-1.0/libgstaudioconvert.so' \
        'codex-resources/voice/lib/gstreamer-1.0/libgstaudioresample.so' \
        'codex-resources/voice/lib/gstreamer-1.0/libgstcoreelements.so' \
        'codex-resources/voice/lib/gstreamer-1.0/libgstopus.so' \
        'codex-resources/voice/lib/gstreamer-1.0/libgstrtp.so' \
        'codex-resources/voice/lib/gstreamer-1.0/libgstrtpmanager.so' \
        'codex-resources/voice/lib/libffi.so.8' \
        'codex-resources/voice/lib/libgio-2.0.so.0' \
        'codex-resources/voice/lib/libglib-2.0.so.0' \
        'codex-resources/voice/lib/libgmodule-2.0.so.0' \
        'codex-resources/voice/lib/libgobject-2.0.so.0' \
        'codex-resources/voice/lib/libgstallocators-1.0.so.0' \
        'codex-resources/voice/lib/libgstapp-1.0.so.0' \
        'codex-resources/voice/lib/libgstaudio-1.0.so.0' \
        'codex-resources/voice/lib/libgstbase-1.0.so.0' \
        'codex-resources/voice/lib/libgstnet-1.0.so.0' \
        'codex-resources/voice/lib/libgstpbutils-1.0.so.0' \
        'codex-resources/voice/lib/libgstreamer-1.0.so.0' \
        'codex-resources/voice/lib/libgstrtp-1.0.so.0' \
        'codex-resources/voice/lib/libgsttag-1.0.so.0' \
        'codex-resources/voice/lib/libgstvideo-1.0.so.0' \
        'codex-resources/voice/lib/libintl.so.8' \
        'codex-resources/voice/lib/libopus.so.0' \
        'codex-resources/voice/lib/libpcre2-8.so.0' \
        'codex-resources/voice/lib/libz.so.1' \
        'codex-resources/voice/licenses/' \
        'codex-resources/voice/licenses/LGPL-2.1.txt' \
        'codex-resources/voice/licenses/Opus.txt' \
        'codex-resources/voice/licenses/PCRE2.md' \
        'codex-resources/voice/licenses/libffi.txt' \
        'codex-resources/voice/licenses/proxy-libintl.txt' \
        'codex-resources/voice/licenses/sljit.txt' \
        'codex-resources/voice/licenses/zlib.txt' \
        'codex-resources/voice/manifest.json' \
        'codex-resources/voice/runtime.json' \
        'codex-resources/voice/sources.json')"; \
    legacy_members="$(printf '%s\n' "$core_members" "$zsh_members" | LC_ALL=C sort)"; \
    test "$package_members" = "$legacy_members" \
        || test "$package_members" = "$(printf '%s\n' "$legacy_members" "$voice_members" | LC_ALL=C sort)" \
        || test "$package_members" = "$(printf '%s\n' "$core_members" "$voice_members" | LC_ALL=C sort)"; \
    package_listing="$(tar --list --verbose --gzip --file /tmp/codex-package.tar.gz)"; \
    test "$(printf '%s\n' "$package_listing" | cut -c1 | LC_ALL=C sort -u)" = "$(printf '%s\n' - d)"; \
    install -d -o root -g root -m 0555 /opt/spacesuit/codex-package-image; \
    tar --extract --gzip --file /tmp/codex-package.tar.gz \
        --directory /opt/spacesuit/codex-package-image \
        --no-same-owner --no-same-permissions; \
    jq -e \
        --arg version "$codex_version" \
        --arg target "$package_target" \
        '.layoutVersion == 1 and .version == $version and .target == $target and .variant == "codex" and .entrypoint == "bin/codex" and .resourcesDir == "codex-resources" and .pathDir == "codex-path"' \
        /opt/spacesuit/codex-package-image/codex-package.json >/dev/null; \
    test "$(/opt/spacesuit/codex-package-image/bin/codex --version)" = "codex-cli $codex_version"; \
    jq -n \
        --arg release "$codex_version" \
        --arg architecture "$TARGETARCH" \
        --arg package_digest "$package_digest" \
        '{kind: "spacesuit-codex-runtime", contractVersion: 1, release: $release, architecture: $architecture, packageDigest: $package_digest}' \
        > /opt/spacesuit/codex-package-image/.spacesuit-runtime.json; \
    jq -n \
        --arg release "$codex_version" \
        --arg architecture "$TARGETARCH" \
        '{kind: "spacesuit-image-contract", contractVersion: 1, release: $release, environmentPlatform: "linux", architecture: $architecture, features: ["app-server", "network-control", "radio-session", "ssh"]}' \
        > /opt/spacesuit/image-contract.json; \
    chown -R root:root /opt/spacesuit; \
    find /opt/spacesuit/codex-package-image -type d -exec chmod 0555 '{}' +; \
    find /opt/spacesuit/codex-package-image -type f -exec chmod 0444 '{}' +; \
    chmod 0555 \
        /opt/spacesuit/codex-package-image/bin/codex \
        /opt/spacesuit/codex-package-image/bin/codex-code-mode-host \
        /opt/spacesuit/codex-package-image/codex-path/rg \
        /opt/spacesuit/codex-package-image/codex-resources/bwrap; \
    if test -f /opt/spacesuit/codex-package-image/codex-resources/zsh/bin/zsh; then \
        chmod 0555 /opt/spacesuit/codex-package-image/codex-resources/zsh/bin/zsh; \
    fi; \
    if test -f /opt/spacesuit/codex-package-image/codex-resources/voice/bin/codex-voice-host; then \
        chmod 0555 /opt/spacesuit/codex-package-image/codex-resources/voice/bin/codex-voice-host; \
    fi; \
    chmod 0444 \
        /opt/spacesuit/codex-package-image/.spacesuit-runtime.json \
        /opt/spacesuit/image-contract.json; \
    ln -s codex-package-image /opt/spacesuit/codex-package; \
    rm -rf \
        /tmp/codex-package.tar.gz \
        /tmp/spacesuit-codex-release.json

COPY --from=helper-builder --chmod=0555 /spacesuit-admission-supervisor /usr/local/bin/spacesuit-admission-supervisor
COPY --from=helper-builder --chmod=0555 /spacesuit-admission-supervisor /spacesuit/admission-supervisor
RUN install -d -m 0555 /spacesuit/image /spacesuit/ssh /spacesuit/keys \
    && cp /opt/spacesuit/image-contract.json /spacesuit/image/image-contract.json \
    && cp /opt/spacesuit/codex-package/.spacesuit-runtime.json /spacesuit/image/runtime.json \
    && cp /opt/spacesuit/codex-package/codex-package.json /spacesuit/image/manifest.json \
    && chmod 0444 /spacesuit/image/*.json
COPY --from=helper-builder --chmod=0555 /spacesuit-context-injector /usr/local/bin/spacesuit-context-injector
COPY --from=helper-builder --chmod=0555 /spacesuit-codex-commit-attribution-hook /usr/local/bin/spacesuit-codex-commit-attribution-hook
COPY --from=agent-session-builder --chmod=0555 /src/target/release/spacesuit-agent-session /usr/local/bin/spacesuit-agent-session
COPY --from=agent-session-builder /notices/spacesuit/ /usr/share/licenses/spacesuit/
COPY --from=upstream-notice-builder /notices/ /usr/share/licenses/

# Check the actual bundled package, not a second mutable release-API response.
RUN (jq -e --slurpfile bundled /usr/share/licenses/codex/SOURCE.json \
        '.codex as $c | $bundled[0].release == ("rust-v" + $c.version) and $bundled[0].sourceCommit == $c.sourceCommit' \
        /usr/share/licenses/codex/upstream/SOURCE.json \
        || { echo 'The bundled Codex release needs reviewed upstream notice inputs.' >&2; exit 1; }) \
    && ln -s /opt/spacesuit/codex-package/bin/codex /usr/local/bin/codex \
    && ln -s /opt/spacesuit/codex-package/codex-path/rg /usr/local/bin/rg \
    && git config --system credential.https://github.com.helper '!/usr/bin/gh auth git-credential' \
    && test -x /usr/local/bin/codex \
    && test -x /usr/local/bin/spacesuit-agent-session \
    && test "$(stat --format='%u:%g:%a' /run/spacesuit)" = "0:0:711" \
    && test "$(stat --format='%u:%g:%a' /run/spacesuit/radio/inbox)" = "1000:1000:700" \
    && test "$(stat --format='%u:%g:%a' /run/spacesuit/radio/outbox)" = "1000:1000:700"

ENV PATH="/opt/spacesuit/codex-package/bin:/opt/spacesuit/codex-package/codex-path:${PATH}"

WORKDIR /workspace
USER developer

ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["/usr/local/bin/spacesuit-admission-supervisor"]

FROM upstream-notice-builder AS os-notice-builder

COPY --from=runtime /lib/apk/db/installed /os/installed
COPY release/os-notice-sources.json /os/config.json
ARG TARGETARCH

# Only attribution data leaves this stage. Sources are read, never built.
RUN <<'SH'
set -eu
apt-get update
apt-get install -y --no-install-recommends bzip2 ca-certificates curl jq unzip xz-utils
awk 'BEGIN {RS=""; FS="\n"} {p=""; o=""; v=""; for (i=1; i<=NF; i++) {if ($i ~ /^P:/) p=substr($i,3); if ($i ~ /^o:/) o=substr($i,3); if ($i ~ /^V:/) v=substr($i,3)} print (o == "" ? p : o) "\t" v "\t" p}' /os/installed \
    | LC_ALL=C sort -u | jq -Rn '[inputs | split("\t") | {origin: .[0], version: .[1], name: .[2]}]' > /os/packages.json
jq -e --slurpfile packages /os/packages.json '.inputs as $known |
    ($packages[0] | length) > 0 and
    all($packages[0][]; . as $p | any($known[]; .origin == $p.origin and .version == $p.version and (.packages | index($p.name)) != null))' /os/config.json \
    || { echo 'Review OS notice inputs for the installed package versions before distributing this image.' >&2; exit 1; }
install -d -m 0755 /notices/os
jq --slurpfile packages /os/packages.json '
    ($packages[0] | map(.origin)) as $origins |
    .inputs |= map(select(.origin as $o | $origins | index($o))) |
    .archives |= map(select(any(.origins[]; . as $o | $origins | index($o)))) |
    .files |= map(select(any(.origins[]; . as $o | $origins | index($o)))) |
    if ($origins | index("gh")) == null then del(.githubCli) else . end
    ' /os/config.json > /os/selected.json
jq -c '.archives[]' /os/selected.json | while IFS= read -r entry; do
    origin="$(printf '%s' "$entry" | jq -er '.origins[0]')"
    curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 --max-time 180 "$(printf '%s' "$entry" | jq -er '.url')" -o /os/archive
    printf '%s  /os/archive\n' "$(printf '%s' "$entry" | jq -er '.sha256')" | sha256sum --check --strict
    printf '%s' "$entry" | jq -c '.files[]' | while IFS= read -r file; do
        member="$(printf '%s' "$file" | jq -er '.member')"
        destination="/notices/os/$origin/$(printf '%s' "$member" | cut -d/ -f2-)"
        install -d -m 0755 "$(dirname "$destination")"
        if test "$(printf '%s' "$entry" | jq -er '.format')" = zip; then
            unzip -p /os/archive "$member" > /os/notice
        else
            tar -xOf /os/archive -- "$member" > /os/notice
        fi
        if printf '%s' "$file" | jq -e 'has("lines")' > /dev/null; then
            destination="$destination.NOTICE"
            head -n "$(printf '%s' "$file" | jq -er '.lines')" /os/notice > "$destination"
        else
            cp /os/notice "$destination"
        fi
        printf '%s  %s\n' "$(printf '%s' "$file" | jq -er '.sha256')" "$destination" | sha256sum --check --strict
    done
    rm /os/archive
done
jq -c '.files[]' /os/selected.json | while IFS= read -r entry; do
    destination="/notices/os/$(printf '%s' "$entry" | jq -er '.path')"
    install -d -m 0755 "$(dirname "$destination")"
    curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 --max-time 180 "$(printf '%s' "$entry" | jq -er '.url')" -o "$destination"
    printf '%s  %s\n' "$(printf '%s' "$entry" | jq -er '.sha256')" "$destination" | sha256sum --check --strict
done

# The distro gh executable omits its notice report. Add the official report;
# patched module versions have their own original notices in the catalog above.
entry="$(jq -ce --arg arch "$TARGETARCH" '.githubCli[$arch]' /os/selected.json)"
curl -fsSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 --max-time 180 "$(printf '%s' "$entry" | jq -er '.url')" -o /os/gh.tar.gz
printf '%s  /os/gh.tar.gz\n' "$(printf '%s' "$entry" | jq -er '.sha256')" | sha256sum --check --strict
tar -xzf /os/gh.tar.gz -C /os "gh_$(jq -er '.githubCli.version' /os/selected.json)_linux_$TARGETARCH/bin/gh"
"/os/gh_$(jq -er '.githubCli.version' /os/selected.json)_linux_$TARGETARCH/bin/gh" licenses > /notices/os/gh/THIRD_PARTY_NOTICES.txt
printf '%s  /notices/os/gh/THIRD_PARTY_NOTICES.txt\n' "$(printf '%s' "$entry" | jq -er '.noticeSha256')" | sha256sum --check --strict
find /notices/os -type f -exec gzip -n '{}' +

cp /os/selected.json /notices/os/SOURCE.json
printf '%s\n' \
    'Original OS source-package notice supersets. SOURCE.json records reviewed versions, original notice hashes, public sources and package recipes.' \
    'The recipes are .melange.yaml in the public APK control archive. Supplier license declarations are retained when a generated package has no separate notice file.' \
    'Hashes apply to the original uncompressed notice bytes. Files ending in .NOTICE contain the explicitly selected source header only.' \
    'For files ending in .gz, use gzip -cd file.gz to read the notice with the existing development-image tools.' \
    'Public source/attestation distribution must accompany the final release; source availability here is not a publication attestation.' \
    > /notices/os/README.txt
find /notices/os -type d -exec chmod 0755 '{}' +
find /notices/os -type f -exec chmod 0444 '{}' +
test "$(find /notices -type f -printf '%s\n' | awk '{sum += $1} END {print sum}')" -lt 5242880
rm -rf /os /var/lib/apt/lists/*
SH

FROM runtime
COPY --from=os-notice-builder /notices/os/ /usr/share/licenses/os/
RUN test "$(find /usr/share/licenses -type f -printf '%s\n' | awk '{sum += $1} END {print sum}')" -lt 5242880
