#!/usr/bin/env bash
# Installs (or updates) the TairaDPI service for one desktop user. Run with sudo from the
# account that will use the app:   sudo ./install.sh
# Another account:                  sudo ./install.sh --owner NAME
# The DPI engine stays off until it is started from the app.
set -euo pipefail
umask 022

prefix=/usr/local
lib_dir=$prefix/lib/tairadpi
service_bin=$lib_dir/taira-service
marker=$lib_dir/install-owner.uid
app_bin=$prefix/bin/tairadpi
desktop_file=$prefix/share/applications/tairadpi.desktop
icon_file=$prefix/share/icons/hicolor/128x128/apps/tairadpi.png
unit_file=/etc/systemd/system/tairadpi.service

fail() { echo "TairaDPI: $*" >&2; exit 1; }

unit() { # owner uid
    cat <<UNIT
[Unit]
Description=TairaDPI yerel paket motoru
Documentation=file://$lib_dir/LINUX.md
After=network-pre.target
Wants=network-pre.target

[Service]
Type=simple
ExecStart=$service_bin --owner-uid=$1
Restart=on-failure
RestartSec=2
RuntimeDirectory=tairadpi
RuntimeDirectoryMode=0755
ConfigurationDirectory=tairadpi
ConfigurationDirectoryMode=0755
UMask=0022
# Root, but only with what the engine needs: firewall rules and the packet queue
# (NET_ADMIN), raw sockets (NET_RAW) and handing the control socket to its owner.
CapabilityBoundingSet=CAP_NET_ADMIN CAP_NET_RAW CAP_CHOWN CAP_FOWNER CAP_DAC_OVERRIDE
NoNewPrivileges=yes
ProtectSystem=full
ReadWritePaths=/etc/tairadpi
ProtectHome=yes
PrivateTmp=yes
LockPersonality=yes
RestrictRealtime=yes
SystemCallArchitectures=native

[Install]
WantedBy=multi-user.target
UNIT
}

if [[ ${1:-} == --print-unit ]]; then
    unit "${2:?uid}"
    exit 0
fi

owner_name=${SUDO_USER:-}
while [[ $# -gt 0 ]]; do
    case $1 in
        --owner) owner_name=${2:-}; shift 2 ;;
        --owner=*) owner_name=${1#--owner=}; shift ;;
        *) fail "Bilinmeyen seçenek: $1" ;;
    esac
done

[[ $EUID -eq 0 ]] || fail "root yetkisi gerekir: sudo $0"
[[ -n $owner_name ]] || fail "Arayüzü kullanacak hesabı belirtin: sudo $0 --owner KULLANICI"
owner_uid=$(id -u -- "$owner_name" 2>/dev/null) || fail "Kullanıcı bulunamadı: $owner_name"
[[ $owner_uid -ne 0 ]] || fail "Hizmet sahibi root olamaz; arayüzü kullanacak normal hesabı verin."
[[ -d /run/systemd/system ]] || fail "systemd çalışmıyor; bu kurulum systemd ister."
[[ $(uname -s) == Linux ]] || fail "Linux gerekir."

here=$(cd "$(dirname "$0")" && pwd)
if [[ -f $here/taira-service ]]; then
    source_dir=$here                              # release package
    desktop_source=$here/tairadpi.desktop
    icon_source=$here/tairadpi.png
    doc_source=$here/docs/LINUX.md
else
    repo=$(cd "$here/../.." && pwd)               # source checkout
    source_dir=$repo/target/release
    desktop_source=$repo/packaging/linux/tairadpi.desktop
    icon_source=$repo/src-tauri/icons/128x128.png
    doc_source=$repo/docs/LINUX.md
fi
for file in "$source_dir/taira-service" "$source_dir/tairadpi"; do
    [[ -f $file && ! -L $file ]] || fail "$file yok. Önce scripts/linux/build.sh ile derleyin."
done

have_rules=0
command -v nft >/dev/null && have_rules=1
command -v iptables >/dev/null && command -v ip6tables >/dev/null && have_rules=1
[[ $have_rules -eq 1 ]] || fail "nftables (nft) ya da iptables/ip6tables gerekir."
# The kernel loads these on demand; loading them here only gives an early, clear error.
modprobe -q nfnetlink_queue 2>/dev/null || [[ -e /proc/net/netfilter/nfnetlink_queue ]] \
    || [[ -d /sys/module/nfnetlink_queue ]] || echo "Uyarı: nfnetlink_queue çekirdek modülü yüklenemedi; motor başlamayabilir." >&2

update=0
if [[ -e $unit_file || -e $marker ]]; then
    [[ -f $marker && ! -L $marker ]] || fail "Kurulum işareti bulunamadı; önce uninstall.sh çalıştırın."
    installed_uid=$(<"$marker")
    [[ $installed_uid == "$owner_uid" ]] \
        || fail "Hizmet başka bir hesap (uid $installed_uid) için kurulu. Önce uninstall.sh çalıştırın."
    update=1
    systemctl stop tairadpi.service || true
fi

copy() { # source, destination, mode
    install -D -o root -g root -m "$3" "$1" "$2.new"
    cmp -s "$1" "$2.new" || { rm -f "$2.new"; fail "$2 kopyalanırken değişti; kurulum durduruldu."; }
    mv -f "$2.new" "$2"
}
install -d -o root -g root -m 0755 "$lib_dir"
copy "$source_dir/taira-service" "$service_bin" 0755
copy "$source_dir/tairadpi" "$app_bin" 0755
[[ -f $desktop_source ]] && copy "$desktop_source" "$desktop_file" 0644
[[ -f $icon_source ]] && copy "$icon_source" "$icon_file" 0644
[[ -f $doc_source ]] && copy "$doc_source" "$lib_dir/LINUX.md" 0644
printf '%s' "$owner_uid" > "$marker.new" && chmod 0644 "$marker.new" && mv -f "$marker.new" "$marker"
unit "$owner_uid" > "$unit_file.new" && chmod 0644 "$unit_file.new" && mv -f "$unit_file.new" "$unit_file"
if command -v update-desktop-database >/dev/null; then
    update-desktop-database -q "$prefix/share/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -q -t "$prefix/share/icons/hicolor" || true
fi

systemctl daemon-reload
systemctl enable tairadpi.service >/dev/null
if ! systemctl restart tairadpi.service; then
    journalctl -u tairadpi.service -n 20 --no-pager >&2 || true
    fail "Hizmet başlatılamadı. Ayrıntı: journalctl -u tairadpi"
fi
for _ in $(seq 50); do [[ -S /run/tairadpi/control.sock ]] && break; sleep 0.1; done
[[ -S /run/tairadpi/control.sock ]] || fail "Hizmet açıldı ama kontrol soketi oluşmadı. Ayrıntı: journalctl -u tairadpi"

if [[ $update -eq 1 ]]; then
    # The service starts the engine again only when the saved settings say to connect.
    echo "TairaDPI hizmeti güncellendi. Ayarlar korundu."
    echo "\"Bilgisayar açılınca DPI’ı başlat\" açıksa motor kendiliğinden yeniden başladı; değilse arayüzden başlatın."
else
    echo "TairaDPI hizmeti kuruldu. Yetkili kullanıcı: $owner_name (uid $owner_uid)"
    echo "DPI motoru KAPALI. TairaDPI'ı uygulama menüsünden ya da 'tairadpi' komutuyla normal kullanıcı olarak açıp başlatın."
fi
