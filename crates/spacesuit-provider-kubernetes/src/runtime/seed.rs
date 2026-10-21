//! Filesystem preparation inside the offline, closed image-seed container.
pub(super) const SCRIPT: &str = r#"set -eu
image=$1
user=$2
mode=$3
operation=$4
replace=$5
previous_workspace=$6
previous_codex=$7
requirements=$8
expected_layout=${9-}
case "$requirements" in
present)
    test "$mode" = strong
    # Check the image before the primary's file mount can hide a collision.
    test -d /etc
    test ! -L /etc
    test "$(stat -c %u -- /etc)" = 0
    if test -e /etc/codex || test -L /etc/codex; then
        test -d /etc/codex
        test ! -L /etc/codex
        test "$(stat -c %u -- /etc/codex)" = 0
    fi
    test ! -e /etc/codex/requirements.toml
    test ! -L /etc/codex/requirements.toml
    ;;
absent) ;;
*) exit 64 ;;
esac
stage=/seed/.replacement
test ! -L /seed/data
test ! -L "$stage"

if test "$mode" != strong; then
    test -n "$expected_layout"
    if test -f /seed/.image-operation && test "$(cat /seed/.image-operation)" = "$operation"; then
        test "$(cat /seed/.image)" = "$image"
        test "$(cat /seed/.layout.json)" = "$expected_layout"
        # Only immutable image tools read protected markers. In particular, a
        # kubelet init retry cannot chown keys or execute files the agent retained.
        printf '%s\n' "$expected_layout" > /dev/termination-log
        exit 0
    fi
fi

data_path() {
    if test "$1" = workspace; then printf /seed/data/workspace
    else printf '/seed/data/home/%s/.codex' "$user"; fi
}

direct_home() {
    test -d /seed/data/home && test ! -L /seed/data/home
    test -d "/seed/data/home/$user" && test ! -L "/seed/data/home/$user"
}

previous_storage() {
    if test "$1" = workspace; then printf '%s' "$previous_workspace"
    else printf '%s' "$previous_codex"; fi
}

mark() {
    touch "$stage/$1"
    sync -f /seed
}

copy_volume() {
    source=$1
    target=$2
    test -d "$source" && test ! -L "$source"
    rm -rf -- "$target/data.pending"
    cp -a -- "$source" "$target/data.pending"
    sync -f "$target"
    rm -rf -- "$target/data"
    mv -- "$target/data.pending" "$target/data"
    printf 'initialized\n' > "$target/.initialized.pending"
    mv "$target/.initialized.pending" "$target/.initialized"
    sync -f "$target"
}

if test -f /seed/.image-operation && test "$(cat /seed/.image-operation)" = "$operation"; then
    test "$(cat /seed/.image)" = "$image"
else
    if test "$replace" = yes; then test -f /seed/.image; fi
    if test -f /seed/.image && test "$replace" = no; then
        test "$(cat /seed/.image)" = "$image"
    fi
    install -d -m 0700 "$stage"
    if ! test -f "$stage/operation"; then
        printf '%s\n' "$operation" > "$stage/operation.pending"
        sync -f /seed
        mv "$stage/operation.pending" "$stage/operation"
        sync -f /seed
    fi
    test "$(cat "$stage/operation")" = "$operation"
    if ! test -f "$stage/protected"; then
        for scope in workspace codex-home; do
            if test "$(previous_storage "$scope")" != environment; then continue; fi
            if test "$replace" = no && ! test -d "/spacesuit/seed/$scope"; then continue; fi
            if test -d "$stage/$scope"; then continue; fi
            if test "$scope" = codex-home; then direct_home; fi
            source=$(data_path "$scope")
            test -d "$source" && test ! -L "$source"
            mv -- "$source" "$stage/$scope"
        done
        sync -f /seed
        mark protected
    fi

    if ! test -f "$stage/copied" && { test "$replace" = yes || ! test -f /seed/.image; }; then
        # The old OS can be discarded only after user data is durably protected.
        rm -rf -- /seed/data
        mkdir /seed/data
        if test "$mode" = strong; then
            printf '["home","opt","workspace"]\n' > /seed/.layout.pending
            cp -a -- /home /workspace /seed/data/
            mkdir -p /seed/data/opt
            cp -a -- /opt/spacesuit /seed/data/opt/
            chown 1000:1000 /seed/data/opt/spacesuit
            chmod 0755 /seed/data/opt/spacesuit
        else
            read -r seed_copy_started ignored < /proc/uptime || seed_copy_started=
            printf '%s\n' "$expected_layout" > /seed/.layout.pending
            jq -e 'length > 0 and length <= 32 and all(.[]; test("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$"))' /seed/.layout.pending >/dev/null
            jq -r '.[]' /seed/.layout.pending | while IFS= read -r name; do
                cp -a -- "/$name" /seed/data/
            done
            read -r seed_copy_finished ignored < /proc/uptime || seed_copy_finished=
        fi
        install -d -o 1000 -g 1000 -m 0700 "/seed/data/home/$user/.ssh" "/seed/data/home/$user/.codex"
        mv /seed/.layout.pending /seed/.layout.json
        sync -f /seed
        mark copied
        if test "$mode" != strong; then
            read -r seed_flush_finished ignored < /proc/uptime || seed_flush_finished=
            printf 'spacesuit-seed copy_start_seconds=%s copy_finish_seconds=%s flush_finish_seconds=%s\n' "$seed_copy_started" "$seed_copy_finished" "$seed_flush_finished" >&2 || true
        fi
    fi
    for scope in workspace codex-home; do
        if test -f "$stage/$scope-restored"; then continue; fi
        previous=$(previous_storage "$scope")
        if test -d "/spacesuit/seed/$scope"; then
            if test "$previous" = environment; then
                copy_volume "$stage/$scope" "/spacesuit/seed/$scope"
            fi
        else
            if test "$scope" = codex-home; then direct_home; fi
            target=$(data_path "$scope")
            if test "$previous" = volume && ! test -f "$stage/$scope-copied"; then
                source=/spacesuit/seed/previous-$scope/data
                test -d "$source" && test ! -L "$source"
                rm -rf -- "$stage/$scope"
                cp -a -- "$source" "$stage/$scope"
                sync -f /seed
                mark "$scope-copied"
            fi
            if test "$previous" = image && ! test -f "$stage/copied"; then
                if test "$scope" = workspace; then source=/workspace; else source=/home/$user/.codex; fi
                rm -rf -- "$target"
                if test -d "$source"; then cp -a -- "$source" "$target"
                else install -d -o 1000 -g 1000 -m 0700 "$target"; fi
            elif test -d "$stage/$scope"; then
                rm -rf -- "$target"
                mv -- "$stage/$scope" "$target"
            fi
            test -d "$target" && test ! -L "$target"
            sync -f /seed
        fi
        mark "$scope-restored"
    done
fi

seed_ssh() {
    directory=$1/spacesuit-ssh
    install -d -o 1000 -g 1000 -m 0700 "$directory"
    if ! test -f "$directory/host_key"; then
        ssh-keygen -q -t ed25519 -N '' -f "$directory/host_key"
    fi
    chown 1000:1000 "$directory/host_key" "$directory/host_key.pub"
    chmod 0600 "$directory/host_key"
    chmod 0644 "$directory/host_key.pub"
}
for scope in workspace codex-home; do
    target=/spacesuit/seed/$scope
    if ! test -d "$target"; then continue; fi
    if test -f "$target/.initialized"; then continue; fi
    test ! -L "$target/data"
    install -d -o 1000 -g 1000 -m 0700 "$target/data"
    if test "$scope" = workspace; then source=/workspace; else source=/home/$user/.codex; fi
    if test -d "$source"; then cp -a -- "$source/." "$target/data/"; fi
    chown 1000:1000 "$target/data"
    if test "$scope" = codex-home; then seed_ssh "$target/data"; fi
    sync -f "$target"
    printf 'initialized\n' > "$target/.initialized.pending"
    mv "$target/.initialized.pending" "$target/.initialized"
    sync -f "$target"
done
if ! test -d /spacesuit/seed/codex-home; then seed_ssh "/seed/data/home/$user/.codex"; fi
printf '%s\n' "$image" > /seed/.image.pending
sync -f /seed
mv /seed/.image.pending /seed/.image
sync -f /seed
printf '%s\n' "$operation" > /seed/.image-operation.pending
sync -f /seed
mv /seed/.image-operation.pending /seed/.image-operation
sync -f /seed
# Every destination is durable before the operation marker permits old data cleanup.
rm -rf -- "$stage"
sync -f /seed
cp /seed/.layout.json /dev/termination-log
"#;
