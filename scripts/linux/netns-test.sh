#!/usr/bin/env bash
# End-to-end test of the Linux service in two private network namespaces, as root.
# Nothing on the host changes: the firewall rules live in the client namespace, and the
# service's socket and settings sit on throwaway mounts.
#
# Checks: HTTPS goes through the engine (split and fake packets, IPv6 too where the kernel
# has it), the DNS guard answers instead of the "ISP" resolver, only root and the owner may
# use the socket, SIGTERM and a crash both end with no rules left, and a second service is
# refused.
set -euo pipefail

if [[ ${TAIRADPI_NETNS_INNER:-} != 1 ]]; then
    [[ $EUID -eq 0 ]] || { echo "Bu test root ister: sudo $0" >&2; exit 1; }
    for tool in ip openssl curl python3 unshare setpriv; do
        command -v "$tool" >/dev/null || { echo "Eksik araç: $tool" >&2; exit 1; }
    done
    if ! command -v nft >/dev/null && ! command -v iptables >/dev/null; then
        echo "nft ya da iptables gerekir." >&2; exit 1
    fi
    repo=$(cd "$(dirname "$0")/../.." && pwd)
    if [[ -z ${TAIRADPI_BIN:-} ]]; then
        (cd "$repo" && cargo build --locked --release -q -p taira-service \
            && cargo build --locked --release -q -p taira-protocol --example control)
        export TAIRADPI_BIN=$repo/target/release
    fi
    created=()
    for dir in /etc/tairadpi /run/tairadpi; do
        [[ -e $dir ]] || { mkdir -m 0755 "$dir"; created+=("$dir"); }
    done
    status=0
    TAIRADPI_NETNS_INNER=1 unshare --mount --propagation private "$0" || status=$?
    for dir in "${created[@]}"; do rmdir "$dir" 2>/dev/null || true; done
    exit $status
fi

# Inside a private mount namespace from here on.
mount -t tmpfs -o mode=0755 tairadpi-etc /etc/tairadpi
mount -t tmpfs -o mode=0755 tairadpi-run /run/tairadpi
service=$TAIRADPI_BIN/taira-service
control=$TAIRADPI_BIN/examples/control
work=$(mktemp -d)
client=tdpi-c$$
server=tdpi-s$$
owner=${TAIRADPI_TEST_OWNER:-4242}
stranger=$((owner + 1))
failures=0
pids=()

cleanup() {
    for pid in "${pids[@]}"; do kill -9 "$pid" 2>/dev/null || true; done
    wait 2>/dev/null || true
    ip netns del "$client" 2>/dev/null || true
    ip netns del "$server" 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT

check() { # name, condition result (0 = pass)
    if [[ $2 -eq 0 ]]; then echo "  ✓ $1"; else echo "  ✗ $1"; failures=$((failures + 1)); fi
}
in_client() { ip netns exec "$client" "$@"; }
as_user() { local uid=$1; shift; in_client setpriv --reuid="$uid" --regid="$uid" --clear-groups "$@"; }
rule_count() {
    local n=0
    if in_client nft list tables 2>/dev/null | grep -q tairadpi; then n=$((n + 1)); fi
    if in_client iptables -t mangle -S 2>/dev/null | grep -qi tairadpi; then n=$((n + 1)); fi
    echo $n
}
field() { python3 -c "import json,sys; d=json.load(sys.stdin); print(eval(sys.argv[1], {}, {'d': d}))" "$1"; }

echo "Ağ kuruluyor"
ip netns add "$client"
ip netns add "$server"
ip link add "c$$" type veth peer name "s$$"
ip link set "c$$" netns "$client"
ip link set "s$$" netns "$server"
ip -n "$client" addr add 10.77.0.1/24 dev "c$$"
ip -n "$server" addr add 10.77.0.2/24 dev "s$$"
ip -n "$server" addr add 1.1.1.1/32 dev "s$$"
for ns in "$client" "$server"; do ip -n "$ns" link set lo up; done
ip -n "$client" link set "c$$" up
ip -n "$server" link set "s$$" up
ip -n "$client" route add 1.1.1.1/32 via 10.77.0.2
# IPv6 too, where the kernel has it.
ipv6=0
if [[ -e /proc/sys/net/ipv6 ]]; then
    ipv6=1
    ip -n "$client" addr add fd77::1/64 dev "c$$" nodad
    ip -n "$server" addr add fd77::2/64 dev "s$$" nodad
fi
# The engine sees the packets the client sends; offloads only merge them on the server side.
ip netns exec "$server" ethtool -K "s$$" gro off lro off >/dev/null 2>&1 || true

# With IPv6 the server listens on both families from one socket.
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=tairadpi.test \
    -keyout "$work/key.pem" -out "$work/cert.pem" >/dev/null 2>&1
ip netns exec "$server" openssl s_server -quiet -accept 443 -www \
    -cert "$work/cert.pem" -key "$work/key.pem" >/dev/null 2>&1 &
pids+=($!)
# A resolver that lies like a filtering ISP: 6.6.6.6 at 10.77.0.2, the truth at 1.1.1.1.
cat > "$work/dns.py" <<'PY'
import socket, struct, sys
log = open(sys.argv[1], "a", buffering=1)
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.setsockopt(socket.IPPROTO_IP, socket.IP_PKTINFO, 1)
s.bind(("0.0.0.0", 53))
while True:
    data, anc, _, addr = s.recvmsg(2048, 256)
    dst = next(socket.inet_ntoa(v[8:12]) for l, k, v in anc if k == socket.IP_PKTINFO)
    ip = "93.184.216.34" if dst == "1.1.1.1" else "6.6.6.6"
    log.write(dst + "\n")
    end = 12
    while data[end]:
        end += data[end] + 1
    end += 5
    reply = data[:2] + b"\x81\x80" + data[4:6] + b"\x00\x01\x00\x00\x00\x00" + data[12:end]
    reply += b"\xc0\x0c\x00\x01\x00\x01\x00\x00\x00\x3c\x00\x04" + socket.inet_aton(ip)
    pkt = struct.pack("i4s4s", 0, socket.inet_aton(dst), socket.inet_aton(dst))
    s.sendmsg([reply], [(socket.IPPROTO_IP, socket.IP_PKTINFO, pkt)], 0, addr)
PY
ip netns exec "$server" python3 "$work/dns.py" "$work/dns.log" &
pids+=($!)
cat > "$work/ask.py" <<'PY'
import random, socket, struct, sys
q = struct.pack(">HHHHHH", random.randint(0, 65535), 0x0100, 1, 0, 0, 0)
q += b"".join(bytes([len(p)]) + p.encode() for p in sys.argv[1].split(".")) + b"\0\0\1\0\1"
server = sys.argv[2] if len(sys.argv) > 2 else "10.77.0.2"
s = socket.socket(socket.AF_INET6 if ":" in server else socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(3)
s.connect((server, 53))
s.send(q)
try:
    print(socket.inet_ntoa(s.recv(2048)[-4:]))
except socket.timeout:
    print("timeout")
PY
sleep 0.5
https() { in_client curl -sk --max-time 5 -o /dev/null -w '%{http_code}' https://10.77.0.2/ || true; }
https6() { in_client curl -sk -6 --max-time 5 -o /dev/null -w '%{http_code}' 'https://[fd77::2]/' || true; }
ask() { in_client python3 "$work/ask.py" "$@"; }

start_service() {
    # Started directly, not through a function: $! must be the service itself.
    ip netns exec "$client" "$service" --owner-uid="$owner" >"$work/service.log" 2>&1 &
    service_pid=$!
    pids+=("$service_pid")
    # Wait for an answer, not for the socket file: a killed run leaves its socket behind.
    for _ in $(seq 50); do
        in_client "$control" status >/dev/null 2>&1 && return
        sleep 0.1
    done
    echo "Hizmet açılmadı:"; cat "$work/service.log"; exit 1
}

echo "Hizmet başlatılıyor"
check "HTTPS motor olmadan çalışıyor" "$([[ $(https) == 200 ]]; echo $?)"
if [[ $ipv6 -eq 1 ]]; then
    check "IPv6 HTTPS motor olmadan çalışıyor" "$([[ $(https6) == 200 ]]; echo $?)"
fi
check "sahte çözücü motor olmadan 6.6.6.6 döndürüyor" "$([[ $(ask example.com) == 6.6.6.6 ]]; echo $?)"
start_service
mode=$(stat -c '%a %u' /run/tairadpi/control.sock)
check "soket 0600 ve sahibinde ($mode)" "$([[ $mode == "600 $owner" ]]; echo $?)"
check "root bağlanabiliyor" "$(in_client "$control" status >/dev/null; echo $?)"
check "ayarlar varsayılanlarla yazıldı" "$([[ -s /etc/tairadpi/settings.json ]]; echo $?)"
check "sahip bağlanabiliyor" "$(as_user "$owner" "$control" status >/dev/null; echo $?)"
check "başka kullanıcı reddediliyor" "$(! as_user "$stranger" "$control" status >/dev/null 2>&1; echo $?)"

echo "Motor ve DNS koruması"
as_user "$owner" "$control" start >/dev/null
check "kurallar kuruldu" "$([[ $(rule_count) -gt 0 ]]; echo $?)"
check "HTTPS motorla çalışıyor" "$([[ $(https) == 200 ]]; echo $?)"
: >"$work/dns.log"
check "DNS koruması doğru adresi veriyor" "$([[ $(ask example.com) == 93.184.216.34 ]]; echo $?)"
check "ISS çözücüsüne sorgu gitmedi" "$(! grep -q 10.77.0.2 "$work/dns.log"; echo $?)"
as_user "$owner" "$control" profile reverse-combined >/dev/null
check "ters sıra ve sahte paketlerle HTTPS" "$([[ $(https) == 200 ]]; echo $?)"
snapshot=$(as_user "$owner" "$control" status)
split=$(field 'd["snapshot"]["split"]' <<<"$snapshot")
fake=$(field 'd["snapshot"]["fakeSent"]' <<<"$snapshot")
errors=$(field 'd["snapshot"]["errors"]' <<<"$snapshot")
answered=$(field 'd["snapshot"]["dns"]["answered"]' <<<"$snapshot")
check "ClientHello bölündü (split=$split)" "$([[ $split -gt 0 ]]; echo $?)"
check "sahte paket gönderildi (fakeSent=$fake)" "$([[ $fake -gt 0 ]]; echo $?)"
check "motor hatası yok (errors=$errors)" "$([[ $errors -eq 0 ]]; echo $?)"
check "DNS koruması yanıtladı (answered=$answered)" "$([[ $answered -gt 0 ]]; echo $?)"
grep -q '"method":"manual"' /etc/tairadpi/settings.json
check "ayar değişikliği kaydedildi" $?
if [[ $ipv6 -eq 1 ]]; then
    check "IPv6 HTTPS motorla çalışıyor" "$([[ $(https6) == 200 ]]; echo $?)"
    split6=$(as_user "$owner" "$control" status | field 'd["snapshot"]["split"]')
    check "IPv6 ClientHello bölündü (split $split → $split6)" "$([[ $split6 -gt $split ]]; echo $?)"
    check "IPv6 DNS koruması doğru adresi veriyor" "$([[ $(ask example.net fd77::2) == 93.184.216.34 ]]; echo $?)"
else
    echo "  - IPv6 yok; IPv6 kontrolleri atlandı"
fi
as_user "$owner" "$control" stop >/dev/null
check "durdurunca kurallar kalktı" "$([[ $(rule_count) -eq 0 ]]; echo $?)"

echo "Kapanış ve çökme"
as_user "$owner" "$control" start >/dev/null
kill -TERM "$service_pid"
wait "$service_pid" && term=0 || term=$?
check "SIGTERM ile temiz çıkış" "$term"
check "SIGTERM sonrası kural yok" "$([[ $(rule_count) -eq 0 ]]; echo $?)"
check "SIGTERM sonrası soket kaldırıldı" "$([[ ! -e /run/tairadpi/control.sock ]]; echo $?)"
start_service
as_user "$owner" "$control" start >/dev/null
kill -9 "$service_pid"
wait "$service_pid" 2>/dev/null || true
check "çökmeden sonra HTTPS kesilmiyor" "$([[ $(https) == 200 ]]; echo $?)"
check "çökmeden sonra DNS kesilmiyor" "$([[ $(ask example.org) != timeout ]]; echo $?)"
if [[ $ipv6 -eq 1 ]]; then
    check "çökmeden sonra IPv6 HTTPS kesilmiyor" "$([[ $(https6) == 200 ]]; echo $?)"
fi
start_service
check "yeniden açılınca eski kurallar temizlendi" "$([[ $(rule_count) -eq 0 ]]; echo $?)"
check "ikinci hizmet reddediliyor" "$(! in_client "$service" --owner-uid="$owner" >/dev/null 2>&1; echo $?)"
kill -TERM "$service_pid"
wait "$service_pid" || true

if [[ $failures -gt 0 ]]; then
    echo "$failures kontrol başarısız."
    exit 1
fi
echo "Tüm kontroller geçti."
