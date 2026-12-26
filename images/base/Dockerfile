# syntax=docker/dockerfile:1.7

FROM rust:1.100.1-alpine@sha256:2f8c15e04967a212aa08ed42123f793030e0db65b3d5da840b54cc48ef4bd51b AS helper-builder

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

FROM rust:1.100.1-alpine@sha256:2f8c15e04967a212aa08ed42123f793030e0db65b3d5da840b54cc48ef4bd51b AS attribution-tools

ADD --checksum=sha256:f2309e4e7cd6fbb25c4c8d68e69c728936dec58a0cb7940dcb382d5be32aa52b https://static.crates.io/crates/cargo-about/cargo-about-0.9.3.crate /tmp/cargo-about.crate
COPY release/cargo-about/Cargo.lock /tmp/cargo-about/Cargo.lock
RUN tar xzf /tmp/cargo-about.crate --strip-components=1 -C /tmp/cargo-about --exclude=cargo-about-0.9.3/Cargo.lock \
    && CARGO_BUILD_JOBS=4 cargo install --path /tmp/cargo-about --locked --features cli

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

FROM cgr.dev/chainguard/wolfi-base@sha256:cfff18f50a493b2187d38f35387a4ba2c906ecbc9fc80c3434fdb526837ed063 AS runtime

ARG TARGETARCH

LABEL org.opencontainers.image.source="https://github.com/spacesuitdev/spacesuit"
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
        gh=2.107.0-r1 \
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

COPY --chmod=0444 release/os-package-sources.json /usr/share/licenses/os/SOURCE.json
RUN chmod 0755 /usr/share/licenses/os && install -m 0444 /lib/apk/db/installed /usr/share/licenses/os/installed.apk.txt

COPY --from=helper-builder --chmod=0555 /spacesuit-admission-supervisor /usr/local/bin/spacesuit-admission-supervisor

ARG CODEX_RELEASE=latest
ARG EXPECTED_CODEX_COMMIT=""
ARG EXPECTED_CODEX_DIGEST=""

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
    if [ -n "$EXPECTED_CODEX_COMMIT$EXPECTED_CODEX_DIGEST" ]; then \
        test "$codex_source" = "$EXPECTED_CODEX_COMMIT"; \
        test "$package_digest" = "$EXPECTED_CODEX_DIGEST"; \
    fi; \
    for notice in LICENSE NOTICE codex-rs/vendor/bubblewrap/COPYING third_party/wezterm/LICENSE; do \
        destination="/usr/share/licenses/codex/${notice}"; \
        install -d -m 0755 "$(dirname "$destination")"; \
        curl --fail --location --proto '=https' --tlsv1.2 --retry 3 \
            --output "$destination" "https://raw.githubusercontent.com/openai/codex/${codex_source}/${notice}"; \
        test -s "$destination"; \
        chmod 0444 "$destination"; \
    done; \
    jq -n --arg release "$codex_tag" --arg source "$codex_source" --arg package_digest "$package_digest" \
        '{release: $release, sourceCommit: $source, packageDigest: $package_digest, source: ("https://github.com/openai/codex/tree/" + $source), scope: "The project, Bubblewrap and vendored WezTerm notices that OpenAI publishes with this release. Voice notices remain in codex-resources/voice. OS packages are separately inventoried."}' \
        > /usr/share/licenses/codex/SOURCE.json; \
    chmod 0444 /usr/share/licenses/codex/SOURCE.json; \
    curl --fail --location --proto '=https' --tlsv1.2 --retry 3 \
        --output /tmp/codex-package.tar.gz "$package_url"; \
    echo "${package_digest#sha256:}  /tmp/codex-package.tar.gz" | sha256sum --check --strict; \
    install -d -o root -g root -m 0755 /opt/spacesuit; \
    /usr/local/bin/spacesuit-admission-supervisor install-codex-package \
        /tmp/codex-package.tar.gz /opt/spacesuit/codex-package-image "$package_digest"; \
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
    chmod 0555 /opt/spacesuit/codex-package-image; \
    chmod 0444 \
        /opt/spacesuit/codex-package-image/.spacesuit-runtime.json \
        /opt/spacesuit/image-contract.json; \
    ln -s codex-package-image /opt/spacesuit/codex-package; \
    rm -rf \
        /tmp/codex-package.tar.gz \
        /tmp/spacesuit-codex-release.json

COPY --from=helper-builder --chmod=0555 /spacesuit-admission-supervisor /spacesuit/admission-supervisor
RUN install -d -m 0555 /spacesuit/image /spacesuit/ssh /spacesuit/keys \
    && cp /opt/spacesuit/image-contract.json /spacesuit/image/image-contract.json \
    && cp /opt/spacesuit/codex-package/.spacesuit-runtime.json /spacesuit/image/runtime.json \
    && cp /opt/spacesuit/codex-package/codex-package.json /spacesuit/image/manifest.json \
    && chmod 0444 /spacesuit/image/*.json
COPY --from=helper-builder --chmod=0555 /spacesuit-context-injector /usr/local/bin/spacesuit-context-injector
COPY --from=helper-builder --chmod=0555 /spacesuit-codex-commit-attribution-hook /usr/local/bin/spacesuit-codex-commit-attribution-hook
COPY --from=agent-session-builder --chmod=0555 /src/target/release/spacesuit-agent-session /usr/local/bin/spacesuit-agent-session
COPY --from=agent-session-builder /notices/ /usr/share/licenses/

RUN ln -s /opt/spacesuit/codex-package/bin/codex /usr/local/bin/codex \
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
