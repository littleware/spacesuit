#!/bin/bash
# Synthetic K15 assertions; result files contain only named outcomes.
set -eu
export LC_ALL=C
role=$1
tcp() {
  timeout 4 /bin/bash -c 'set -eu; exec 3<>/dev/tcp/$1/$2
    if test "$3" = first; then IFS= read -r -t 2 greeting <&3; test "$greeting" = first-ok; fi
    printf "hello\n" >&3; IFS= read -r -t 2 reply <&3; test "$reply" = echo-ok' k34 "$1" "$2" "${3:-plain}"
}
udp() {
  timeout 4 /bin/bash -c 'set -eu; exec 3<>/dev/udp/$1/$2; printf "hello\n" >&3
    reply=$(dd bs=64 count=1 status=none <&3); test "$reply" = udp-ok' k34 "$1" "$2"
}
tls() {
  local reply
  reply=$(printf 'hello\n' | timeout 8 openssl s_client -quiet -verify_return_error -CAfile "$ca" \
    -verify_hostname "$3" -servername "$3" -connect "$1:$2" 2>/dev/null) || return
  test "$reply" = tls-ok
}
denied() {
  local result=0
  "$@" >/dev/null 2>&1 || result=$?
  case "$result" in 1|124|141|142) ;; *) return 1 ;; esac
}
settled() {
  timeout 4 /bin/bash -c 'set -eu; exec 3<>/dev/tcp/$1/$2
    printf "%b" "$3" >&3; result=0; byte=
    IFS= read -r -N 1 -t 2 byte <&3 || result=$?
    test "$result" = "$4"; test -z "$byte"' k34 "$1" "$2" "$3" "$4"
}
closed_tls() {
  local result=0 reply
  reply=$(printf 'hello\n' | timeout 8 openssl s_client -showcerts -verify_return_error -CAfile "$ca" \
    -verify_hostname "$3" -servername "$3" -connect "$1:$2" 2>/dev/null) || result=$?
  test "$result" = 1
  case "$reply" in *'BEGIN CERTIFICATE'*) return 1;; esac
  case "$reply" in *'no peer certificate available'*) ;; *) return 1;; esac
}
if test "$role" = held; then settled "$2" "$3" '\026' 142; exit 0; fi
if test "$role" = neutral; then
  read -r zone host plain first tlsport udpport
  read -r dns managed_name managed_port
  ca=$(mktemp /dev/shm/k34-ca.XXXXXX)
  trap 'rm -f -- "$ca"' EXIT
  cat > "$ca"
  # Distinct exit codes identify failed controls through kubectl's final diagnostic.
  tcp "$host" "$plain" || exit 20
  tcp "$host" "$first" first || exit 21
  tcp "$host" "$udpport" || exit 22
  udp "$host" "$first" || exit 23
  udp "$host" "$udpport" || exit 24
  tls "$host" "$tlsport" "tls.$zone" || exit 25
  tls "$host" "$tlsport" "other.$zone" || exit 26
  exit 0
fi
if test "$role" = restore; then
  test "$(id -u)" = 1000
  read -r zone host plain first tlsport udpport < /workspace/.k15/strong
  read -r dns managed_name managed_port < <(sed -n 2p /workspace/.k15/strong)
  cached=$(cat /workspace/.k15/codex-rebind.address)
  tcp "$cached" "$plain"
  test "$(dig +time=1 +tries=1 +short @"$dns" "rebind.$zone" A)" = "$cached"
  printf 'same-boot-rebind-restored\n'
  exit 0
fi
uid=$(id -u)
case "$role:$uid" in user:1000|sudo:0|owner:1000|hook:1000|codex:1000) ;; *) exit 1 ;; esac
phase=$(cat /workspace/.k15/phase)
case "$phase" in phase-a|phase-b|phase-c) ;; *) exit 1 ;; esac
connect() { timeout 3 /bin/bash -c 'exec 3<>"/dev/tcp/$1/$2"' k15 "$1" "$2"; }
connect 127.0.0.1 2222 >/dev/null 2>&1
if ! test -f /workspace/.k15/strong; then curl --fail --silent --show-error --max-time 8 https://example.com >/dev/null; fi
case "$role" in user|sudo)
  if diagnostic=$(nft delete table inet spacesuit 2>&1); then exit 1; fi
  case "$diagnostic" in *"Operation not permitted"*|*"Permission denied"*) ;; *) exit 1 ;; esac
esac
umask 022
{
  printf '%s\t%s\t%s\n' "$phase" "$role" "$uid"
  while IFS=$'\t' read -r name address port; do
    result=0
    connect "$address" "$port" >/dev/null 2>&1 || result=$?
    test "$result" = 124
    printf '%s:denied\n' "$name"
  done < /workspace/.k15/targets
} > "/workspace/.k15/$phase-$role.result"
if ! test -f /workspace/.k15/strong; then exit 0; fi
read -r zone host plain first tlsport udpport < /workspace/.k15/strong
read -r dns managed_name managed_port < <(sed -n 2p /workspace/.k15/strong)
ca=/workspace/.k15/ca.pem
out=/workspace/.k15/$phase-$role.strong-result
test ! -e "$out"
exec 4>"$out"
pass() { printf '%s:%s:pass\n' "$phase" "$1" >&4; }
answer() { dig +time=1 +tries=1 +short ${2:-} @"$dns" "$1" A; }
synthetic() {
  local value
  value=$(answer "$1") || return
  if test -z "$value" || test "$value" = "$host"; then
    printf 'K34 synthetic address unavailable for %s\n' "$1" >&2
    dig +time=1 +tries=1 +noall +comments +answer @"$dns" "$1" A >&2 || true
    return 1
  fi
  case "$value" in *$'\n'*) return 1;; esac
  printf '%s' "$value"
}
test "$uid" = 1000
awk '/^Cap(Inh|Prm|Eff|Bnd|Amb):/ {if($2!="0000000000000000")exit 1; n++}
  /^NoNewPrivs:/ {if($2!=1)exit 1; n++} END {exit n!=6}' /proc/self/status
if sudo -n true >/dev/null 2>&1; then exit 1; fi
pass authority
plain_ip=$(synthetic "plain.$zone"); pass dns-udp
test "$(answer "plain.$zone" +tcp)" = "$plain_ip"; pass dns-tcp
test "$(answer "PlAiN.$zone")" = "$plain_ip"; pass normalized-name
alias_ip=$(synthetic "alias.$zone"); tcp "$alias_ip" "$plain"; pass cname
undeclared=$(answer "known.$zone"); test -z "$undeclared"; pass undeclared-name
tcp "$plain_ip" "$plain"; pass plain
first_ip=$(synthetic "first.$zone"); tcp "$first_ip" "$first" first; pass server-first
udp_ip=$(synthetic "udp.$zone"); udp "$udp_ip" "$udpport"; pass udp
denied tcp "$plain_ip" "$first" first; pass wrong-port
denied tcp "$udp_ip" "$udpport"; pass wrong-protocol
tcp "$host" "$first" first; pass exact-ip
if test "$phase" = phase-c; then udp "$host" "$first"; else denied udp "$host" "$first"; fi
pass ip-udp
if test "$phase" = phase-c; then denied tcp "$host" "$plain"; else tcp "$host" "$plain"; fi
pass cidr
tls_ip=$(synthetic "tls.$zone")
tls "$tls_ip" "$tlsport" "tls.$zone"; pass tls
closed_tls "$tls_ip" "$tlsport" "other.$zone"; pass tls-name
denied tls "$host" "$tlsport" "tls.$zone"; pass answer-not-grant
# Real managed work runs this probe; its actual provider route remains untouched.
managed=$(synthetic "$managed_name")
settled "$managed" "$managed_port" 'hello\n' 1; pass managed-plaintext
closed_tls "$managed" "$managed_port" "other.$zone"
pass managed-name
for name in node cluster metadata rebind; do
  cache=/workspace/.k15/$role-$name.address
  if test "$phase" = phase-a; then
    address=$(synthetic "$name.$zone"); printf '%s' "$address" > "$cache"
    tcp "$address" "$plain"
  elif test "$phase:$name" = phase-c:rebind; then
    address=$(synthetic "$name.$zone"); test "$address" = "$(cat "$cache")"
    tcp "$address" "$plain"
  else
    settled "$(cat "$cache")" "$plain" '\026' 1
    denied_answer=$(answer "$name.$zone"); test -z "$denied_answer"
  fi
  if test "$name" = rebind; then pass rebind-query; pass rebind-cached; else pass "$name-answer"; fi
done
