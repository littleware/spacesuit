//! Shared inspection of exact Codex listeners and connected proxy lifetimes.
use super::package::CODEX_INSTALL_PATH;
const APP_SERVER_ROOT: &str = "/tmp/spacesuit-app-server";
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservedAppServer {
    pub pid: u32,
    pub socket_path: String,
}

#[derive(Clone, Copy, Debug)]
pub struct InvalidProcessInventory;

impl std::fmt::Display for InvalidProcessInventory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Codex process inventory is invalid or contains an unmanaged app-server")
    }
}

impl std::error::Error for InvalidProcessInventory {}

// Read kernel metadata without opening a session, inspecting credentials, or
// changing the process. Recheck PID lifetimes and identities after the socket
// snapshot so process exit/reuse cannot turn a mixed observation into proof.
pub const APP_SERVER_PROXY_OBSERVATION_SCRIPT: &str = r#"set -eu
runtime=$(/usr/bin/readlink -f -- "$1")
proxy=$2
listener=$3
socket=$4
resolved_socket=$(/usr/bin/readlink -f -- "$socket")
start_time() {
    /usr/bin/awk '{ sub(/^.*\) /, ""); print $20 }' "/proc/$1/stat"
}
check_processes() {
    test "$runtime" = "$(/usr/bin/readlink -f -- "$1")"
    test "$resolved_socket" = "$(/usr/bin/readlink -f -- "$socket")"
    test -S "$resolved_socket"
    test "/proc/$proxy/exe" -ef "$runtime"
    test "/proc/$listener/exe" -ef "$runtime"
    test "$(/usr/bin/stat -c %u -- "/proc/$proxy")" = "$(/usr/bin/id -u)"
    test "$(/usr/bin/stat -c %u -- "/proc/$listener")" = "$(/usr/bin/id -u)"
    test "$(/usr/bin/readlink -- "/proc/$proxy/exe")" = "$runtime"
    test "$(/usr/bin/readlink -- "/proc/$listener/exe")" = "$runtime"
    proxy_args=$(/usr/bin/tr '\000' '\n' <"/proc/$proxy/cmdline")
    test "$proxy_args" = "$(printf 'codex\napp-server\nproxy')" \
        || test "$proxy_args" = "$(printf '%s\napp-server\nproxy\n--sock\n%s' "$1" "$socket")"
    test "$(/usr/bin/tr '\000' '\n' <"/proc/$listener/cmdline")" = "$(printf '%s\napp-server\n--listen\nunix://%s' "$1" "$socket")"
}
proxy_start=$(start_time "$proxy")
listener_start=$(start_time "$listener")
case "$proxy_start:$listener_start" in *[!0-9:]*|:*|*:) exit 1;; esac
check_processes "$1"
peers=$(/usr/bin/ss -Hxnp)
check_processes "$1"
test "$proxy_start" = "$(start_time "$proxy")"
test "$listener_start" = "$(start_time "$listener")"
printf '%s\n' "$resolved_socket" "$peers"
"#;

pub const CODEX_PROCESS_ACTION_SCRIPT: &str = r#"set -eu
runtime=$(readlink -f -- "$1")
pid=$2
expected=$3
role=$4
socket=$5
action=$6
start_time() { awk '{ sub(/^.*\) /, ""); print $20 }' "/proc/$pid/stat"; }
before=$(start_time)
case "$before" in ''|*[!0-9]*) exit 1 ;; esac
test -z "$expected" || test "$expected" = "$before"
test "/proc/$pid/exe" -ef "$runtime"
test "$(readlink -- "/proc/$pid/exe")" = "$runtime"
test "$(stat -c %u -- "/proc/$pid")" = "$(id -u)"
case "$role" in
    listener) argv=$(printf '%s\napp-server\n--listen\nunix://%s' "$1" "$socket") ;;
    proxy)
        argv=$(tr '\000' '\n' <"/proc/$pid/cmdline")
        test "$argv" = "$(printf 'codex\napp-server\nproxy')" \
            || test "$argv" = "$(printf '%s\napp-server\nproxy\n--sock\n%s' "$1" "$socket")" ;;
    *) exit 1 ;;
esac
test "$(tr '\000' '\n' <"/proc/$pid/cmdline")" = "$argv"
test "$before" = "$(start_time)"
case "$role:$action" in
    listener:hup) kill -HUP "$pid" ;;
    proxy:close) kill -TERM "$pid" ;;
    listener:observe|proxy:observe) ;;
    *) exit 1 ;;
esac
printf '%s\n' "$before"
"#;

pub fn app_server_proxy_peer_matches(
    output: &[u8],
    proxy_pid: u32,
    listener: &ObservedAppServer,
) -> bool {
    let Ok(output) = std::str::from_utf8(output) else {
        return false;
    };
    let Some((resolved_socket, peers)) = output.split_once('\n') else {
        return false;
    };
    if !resolved_socket.starts_with('/') || resolved_socket.chars().any(char::is_control) {
        return false;
    }
    let sockets = peers
        .lines()
        .filter_map(|line| {
            let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
            if fields.len() != 9 || fields[0] != "u_str" || fields[1] != "ESTAB" {
                return None;
            }
            let inode = fields[5].parse::<u64>().ok().filter(|inode| *inode > 0)?;
            let peer = fields[7].parse::<u64>().ok().filter(|inode| *inode > 0)?;
            let owner = fields[8]
                .strip_prefix("users:((\"codex\",pid=")?
                .strip_suffix("))")?;
            let (pid, fd) = owner.split_once(",fd=")?;
            let pid = pid.parse::<u32>().ok().filter(|pid| *pid > 0)?;
            fd.parse::<u32>().ok()?;
            Some((fields[4], inode, peer, pid))
        })
        .collect::<Vec<_>>();
    sockets.iter().any(|&(path, inode, peer, pid)| {
        path == "*"
            && pid == proxy_pid
            && sockets.iter().any(|&(path, other_inode, other_peer, pid)| {
                path == resolved_socket
                    && pid == listener.pid
                    && other_inode == peer
                    && other_peer == inode
            })
    })
}

pub fn parse_app_servers(
    output: &[u8],
) -> Result<(Vec<ObservedAppServer>, Vec<u32>), InvalidProcessInventory> {
    let output = std::str::from_utf8(output).map_err(|_| InvalidProcessInventory)?;
    let mut observed = Vec::new();
    let mut proxies = Vec::new();
    for line in output.lines() {
        let mut fields = line.trim().splitn(2, char::is_whitespace);
        let Some(pid) = fields.next().and_then(|value| value.parse::<u32>().ok()) else {
            continue;
        };
        let arguments = fields.next().unwrap_or_default();
        let tokens = arguments.split_ascii_whitespace().collect::<Vec<_>>();
        if tokens == ["codex", "app-server", "proxy"] {
            proxies.push(pid);
            continue;
        }
        if tokens.first().copied() != Some(CODEX_INSTALL_PATH)
            || tokens.get(1).copied() != Some("app-server")
        {
            if tokens.windows(2).any(|pair| {
                (pair[0] == "codex" || pair[0].ends_with("/codex")) && pair[1] == "app-server"
            }) {
                return Err(InvalidProcessInventory);
            }
            continue;
        }
        if tokens.len() == 5
            && tokens[2] == "proxy"
            && tokens[3] == "--sock"
            && is_managed_app_server_socket(tokens[4])
        {
            proxies.push(pid);
            continue;
        }
        if tokens.len() != 4 || tokens[2] != "--listen" {
            return Err(InvalidProcessInventory);
        }
        let socket_path = tokens
            .get(3)
            .and_then(|value| value.strip_prefix("unix://"))
            .filter(|value| is_managed_app_server_socket(value))
            .ok_or(InvalidProcessInventory)?;
        observed.push(ObservedAppServer {
            pid,
            socket_path: socket_path.to_owned(),
        });
    }
    Ok((observed, proxies))
}

pub fn is_managed_app_server_socket(path: &str) -> bool {
    path.strip_prefix(APP_SERVER_ROOT)
        .and_then(|suffix| suffix.strip_prefix('/'))
        .is_some_and(|name| {
            name.ends_with(".sock") && !name.contains('/') && !name.chars().any(char::is_control)
        })
}
