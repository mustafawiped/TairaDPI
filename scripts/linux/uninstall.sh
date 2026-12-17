#!/usr/bin/env bash
# Removes the TairaDPI service, its settings and the installed app:   sudo ./uninstall.sh
set -euo pipefail

prefix=/usr/local
lib_dir=$prefix/lib/tairadpi
marker=$lib_dir/install-owner.uid
unit_file=/etc/systemd/system/tairadpi.service

fail() { echo "TairaDPI: $*" >&2; exit 1; }
[[ $EUID -eq 0 ]] || fail "root yetkisi gerekir: sudo $0"

if [[ -e $unit_file ]]; then
    [[ -f $marker && ! -L $marker ]] || fail "Hizmet var ama kurulum işareti yok; kaldırma durduruldu."
    uid=$(<"$marker")
    [[ $uid =~ ^[1-9][0-9]*$ ]] || fail "Kurulum sahibi doğrulanamadı."
    grep -qxF "ExecStart=$lib_dir/taira-service --owner-uid=$uid" "$unit_file" \
        || fail "Beklenmeyen hizmet tanımı; kaldırma durduruldu."
    # Stopping the service removes its firewall rules.
    systemctl disable --now tairadpi.service >/dev/null 2>&1 || true
    rm -f "$unit_file"
    systemctl daemon-reload
fi
# Only our own files; never a recursive delete over a computed path.
for file in "$lib_dir/taira-service" "$lib_dir/LINUX.md" "$marker" "$prefix/bin/tairadpi" \
    "$prefix/share/applications/tairadpi.desktop" \
    "$prefix/share/icons/hicolor/128x128/apps/tairadpi.png" /etc/tairadpi/settings.json; do
    if [[ -L $file ]]; then fail "Beklenmeyen bağlantı: $file"; fi
    rm -f "$file"
done
rmdir "$lib_dir" /etc/tairadpi 2>/dev/null || true
if command -v update-desktop-database >/dev/null; then
    update-desktop-database -q "$prefix/share/applications" || true
fi

echo "TairaDPI kaldırıldı. DNS, proxy ve güvenlik duvarı ayarlarınız değiştirilmedi."
echo "Arayüzün oturum başlangıcını kapatmadıysanız ~/.config/autostart/TairaDPI.desktop dosyasını silebilirsiniz."
