# TairaDPI

Windows 10/11 x64 ve Linux için yerel bir DPI aşma aracı. İnternet sağlayıcısının derin paket incelemesiyle (DPI) uyguladığı engellere karşı TLS bağlantısının ilk paketini böler, DNS sorgularını şifreli DoH ile çözer. Sürüm: **0.4.0 alfa**.

**Bu bir VPN değildir.** IP adresinizi gizlemez, trafiği tünellemez. Sonuç internet sağlayıcınıza ve ağ yolunuza bağlıdır; bir sitenin açılması garanti edilmez.

[GoodbyeDPI-Turkey](https://github.com/cagritaskn/GoodbyeDPI-Turkey) referans alınarak sıfırdan yazıldı; onun kodu ya da çalıştırılabilir dosyası kullanılmadı ([araştırma notu](docs/GOODBYEDPI-RESEARCH.md)). Windows'ta paket yakalama için resmî [WinDivert 2.2.2](https://reqrypt.org/windivert-doc.html) sürücüsü, Linux'ta çekirdeğin NFQUEUE kuyruğu kullanılır.

## Kurulum

1. [Releases](../../releases/latest) sayfasından `TairaDPI_0.4.0_x64-setup.exe` dosyasını indirin.
2. Dosya kod imzalı değildir. SmartScreen uyarırsa **Ek bilgi**, ardından **Yine de çalıştır** seçin.
3. Yönetici izni verin. Kurulum klasörü `C:\Program Files\TairaDPI` olarak sabittir.
4. Kurulum bitince TairaDPI açılır. Güç düğmesine basın.

Microsoft Defender, WinDivert sürücüsü nedeniyle uyarabilir; izin verip vermemek sizin kararınızdır. Antivirüs ya da sürücü imzası korumalarını kapatmayın. WebView2 Runtime eksikse kurulum onu Microsoft'tan indirir. Betikle kurulmuş eski bir sürümün üzerine kurulum yapılabilir; ayarlar korunur. Microsoft Entra ID (iş veya okul hesabı) ile açılan Windows oturumları desteklenmez. İndirdiğiniz dosyayı sürüm sayfasındaki `SHA256SUMS.txt` ile karşılaştırabilirsiniz.

## Linux

Linux desteği önizleme aşamasındadır ve hazır paketi henüz yoktur; kaynaktan derlenir. Motor, DNS koruması ve arayüz Windows ile aynıdır; paketler NFQUEUE ile yakalanır, hizmet systemd ile çalışır. systemd, nftables ya da iptables ve WebKitGTK 4.1 gerekir.

```sh
npm ci
scripts/linux/build.sh
cd .artifacts/linux-release && sudo ./install.sh
```

Sonra TairaDPI'ı uygulama menüsünden normal kullanıcı olarak açın. Derleme paketleri, güncelleme, kaldırma (`sudo ./uninstall.sh`), hizmetin yetkileri ve neyin test edildiği: [docs/LINUX.md](docs/LINUX.md).

## Özellikler

- **Otomatik yöntem:** varsayılan bölme ayarı. Gerekirse Ayarlar'da **Elle** seçilip bölme konumu (TLS kaydı 1, TLS kaydı 2, SNI) ve sıra (normal, ters) değiştirilir. Gelişmiş seçenekler (TCP yeniden birleştirme, sahte paket, TTL) varsayılan kapalıdır.
- **DNS koruması:** sistem DNS ayarı değişmez; giden UDP/53 sorguları DoH ile çözülür. Cloudflare varsayılandır, Quad9 ve Google seçilebilir. Yerel adlar ve VPN arayüzleri dışarıda kalır.
- **Sade arayüz:** 360 × 600 pencere, tek güç düğmesi ve durum listesi. Pencere kapatılınca sistem tepsisine küçülür; tepsiden çıkmak motoru durdurmaz.
- **Ayrı başlangıç ayarları:** motor bilgisayar açılışında (Windows hizmeti ya da systemd), arayüz oturum açılışında başlatılabilir.
- **Gizlilik:** trafik günlüğü, telemetri, hesap ve reklam yok. Paketler yalnız bellekte işlenir. Sistemin DNS, proxy, güvenlik duvarı ve sertifika ayarlarına dokunulmaz.

## Bilinen sınırlar

- QUIC/HTTP3 ve düz HTTP/80 trafiği işlenmez.
- DNS koruması TCP/53 sorgularını kapsamaz. Koruma açıkken Pi-hole veya NextDNS gibi filtreleyici çözümleyiciler atlanır; bunları kullanmak için DNS korumasını kapatın.
- Alan adı ya da uygulama seçimi yoktur; uygun bütün giden TCP/443 bağlantıları işlenir.
- Kod imzası, SBOM ve bağımsız güvenlik incelemesi henüz yok.
- "Motor çalışıyor" yalnız motorun durumunu gösterir; bir sitenin açıldığını doğrulamaz.

## Kaldırma

**Ayarlar > Uygulamalar > Yüklü uygulamalar > TairaDPI > Kaldır**. Kaldırıcı hizmeti, ayarları ve uygulama dosyalarını siler; başka uygulamaların da kullanabildiği WinDivert sürücü hizmetine dokunmaz. Motor o açılışta çalıştıysa sürücü dosyasının kenara alınan kopyası ve klasör bir sonraki yeniden başlatmada silinir.

## Kaynaktan derleme

Linux için: [docs/LINUX.md](docs/LINUX.md). Windows gereksinimleri: Windows 10/11 x64, WebView2 Runtime, Node.js 22.12+, Rust MSVC stable, Visual Studio C++ Build Tools ve Windows SDK, PowerShell 7.2+. Proje klasöründe normal kullanıcı PowerShell'i:

```powershell
npm ci
pwsh -File .\scripts\build.ps1
```

Çıktılar `.artifacts/` klasörüne yazılır: kurulum dosyası, elle kurulum ZIP'i ve `SHA256SUMS.txt`. Betikle kurulum (`scripts/install-service.ps1`), eski sürümden güncelleme ve kaldırma adımları ZIP'teki `BASLANGIC.txt` dosyasındadır. Geliştirme için `npm run dev` yalnız tarayıcı önizlemesi açar; `pwsh -File .\scripts\dev.ps1` Tauri arayüzünü açar ve kurulu bir hizmet ister. Test komutları: [docs/VALIDATION.md](docs/VALIDATION.md).

## Belgeler

- [Mimari](docs/ARCHITECTURE.md) ve [hizmet güvenliği](docs/SERVICE-SECURITY.md)
- [Linux](docs/LINUX.md)
- [Gelişmiş motor](docs/ADVANCED-ENGINE.md) ve [motor ölçümü](docs/ENGINE-PERFORMANCE.md)
- [Doğrulama](docs/VALIDATION.md) ve [0.4 canlı deneme raporu](docs/LIVE-TEST-0.4.md)
- [Arayüz tasarımı](docs/INTERFACE-DESIGN.md)

## Lisans

TairaDPI MIT lisanslıdır. WinDivert ve diğer bağımlılıklar kendi lisanslarına tabidir: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
