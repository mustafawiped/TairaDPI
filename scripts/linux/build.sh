#!/usr/bin/env bash
# Builds the Linux release: .artifacts/linux-release/ and a .tar.gz of it.
# Usage: scripts/linux/build.sh [--skip-tests]
# Needs Rust, Node.js and the WebKitGTK build packages (see docs/LINUX.md).
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$(pwd)

[[ $(uname -s) == Linux ]] || { echo "Linux gerekir." >&2; exit 1; }
arch=$(uname -m)
[[ -d node_modules ]] || npm ci
[[ ${1:-} == --skip-tests ]] || scripts/linux/test.sh
version=$(node -p "require('./package.json').version")

cargo build --locked --release -p taira-service
# The Tauri CLI sets TAURI_ENV_PLATFORM=linux for the page build, which picks the Linux texts.
npx tauri build --no-bundle

out=$repo/.artifacts/linux-release
[[ ! -L $out && ! -L $repo/.artifacts ]] || { echo "Release klasörü bir bağlantı; durduruldu." >&2; exit 1; }
rm -rf -- "$repo/.artifacts/linux-release"
mkdir -p "$out/docs"
install -m 0755 target/release/taira-service target/release/tairadpi "$out/"
install -m 0755 scripts/linux/install.sh scripts/linux/uninstall.sh "$out/"
install -m 0644 packaging/linux/tairadpi.desktop "$out/"
install -m 0644 src-tauri/icons/128x128.png "$out/tairadpi.png"
install -m 0644 README.md THIRD_PARTY_NOTICES.md "$out/"
install -m 0644 LICENSE "$out/TAIRADPI-LICENSE"
install -m 0644 public/fonts/Inter-LICENSE.txt "$out/INTER-LICENSE.txt"
docs=(LINUX.md ARCHITECTURE.md SERVICE-SECURITY.md ADVANCED-ENGINE.md)
for doc in "${docs[@]}"; do install -m 0644 "docs/$doc" "$out/docs/"; done

cat > "$out/BASLANGIC.txt" <<TEXT
TairaDPI $version — Linux ($arch) önizlemesi

1. Paketi bir klasöre çıkartın. WebKitGTK 4.1 gerekir (Ubuntu/Debian: libwebkit2gtk-4.1-0).
2. Bu klasörde, arayüzü kullanacağınız hesapla terminal açıp çalıştırın:
       sudo ./install.sh
   Başka bir hesap için: sudo ./install.sh --owner KULLANICI
   Hizmet systemd ile kurulur ve açılışta başlar; DPI motoru KAPALI kalır.
3. TairaDPI'ı uygulama menüsünden ya da 'tairadpi' komutuyla NORMAL kullanıcı olarak açın
   ve motoru başlatın. Arayüzü sudo ile açmayın.

Güncelleme: yeni paketten yine sudo ./install.sh çalıştırın. Ayarlar korunur.
Kaldırma: sudo ./uninstall.sh. Hizmet, ayarlar ve kurulan dosyalar silinir.

Gereken: systemd, nftables ya da iptables, çekirdekte NFQUEUE desteği (nfnetlink_queue).
Ayrıntılar ve sorun giderme: docs/LINUX.md

Motorun çalışması, her internet sağlayıcısında DPI engelinin aşıldığı anlamına gelmez.
DPI aşma, VPN veya anonimlik sağlamaz; IP adresinizi gizlemez.
SHA256SUMS.txt bu paketin dosyalarının özetlerini içerir; kod imzası yerine geçmez.
TEXT

sums=$(cd "$out" && find . -type f -printf '%P\n' | sort | xargs sha256sum)
printf '%s\n' "$sums" > "$out/SHA256SUMS.txt"
archive=$repo/.artifacts/TairaDPI-$version-linux-$arch.tar.gz
tar -C "$repo/.artifacts" --owner=0 --group=0 --transform "s,^linux-release,TairaDPI-$version-linux-$arch," \
    -czf "$archive" linux-release
(cd "$repo/.artifacts" && sha256sum "$(basename "$archive")" > "$(basename "$archive").sha256")
echo "Derleme hazır: $out"
echo "Paket: $archive"
echo "Kurulum: cd $out && sudo ./install.sh"
