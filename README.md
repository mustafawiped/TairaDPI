# TairaDPI

Windows 10/11 x64 için Rust paket motoru, ayrı Windows hizmeti ve Tauri 2 + React/TypeScript + Vite arayüzü. Geliştirme sürümü: **0.3.0 alpha**.

Sıfırdan yazılan bir DPI bypass uygulaması. GoodbyeDPI referans alınarak geliştirilmiştir ancak kodu veya çalıştırılabilir dosyası kullanılmamıştır. [Kaynak](docs/GOODBYEDPI-RESEARCH.md). Paket yakalama için resmi **WinDivert 2.2.2-A x64** bağımlılığı kullanılmıştır. çekirdek sürücüsü sıfırdan yazılmamıştır. Referans: [GoodbyeDPI-Turkey](https://github.com/cagritaskn/GoodbyeDPI-Turkey), [WinDivert API](https://reqrypt.org/windivert-doc.html).

## Bu sürüm

- Türkçe masaüstü arayüzü: bağlantı, ayarlar, etkinlik, gizlilik, kurulum rehberi. Ayrı bir web sitesi yoktur.
- Saf siyah zemin, üst gezinme ve yerel Inter yazı tipiyle masaüstü arayüzü. Etkileşimli CSS 3D parçacık görseli ve 320 ms sayfa geçişleri. Sürekli animasyon, WebGL döngüsü veya animasyon kütüphanesi yoktur; Windows hareketleri azalt tercihi ve oturumluk hareket anahtarı desteklenir. [Tasarım notları](docs/INTERFACE-DESIGN.md).
- Gerçek Windows hizmetinden durum, bölünen/işlenen paket sayısı, hata sayısı ve çalışma süresi.
- Başlat/durdur ve dört TCP bölme profili: SNI içi, TLS kayıt başlığı ve iki ters sıralı seçenek.
- İsteğe bağlı, sınırlandırılmış ilk TLS kaydı TCP yeniden birleştirmesi; sahte ClientHello ve elle seçilen TTL / IPv6 Hop Limit. Yeni seçenekler varsayılan kapalıdır.
- Gelişmiş ayarlar ve gerçek birleştirme/sahte paket/bekleyen tampon sayaçları.
- Windows açılışında motoru başlatma ile kullanıcı oturumunda arayüzü başlatma ayrı ayarlar.
- Sistem tepsisi, tek arayüz örneği, pencereyi kapatınca tepsiye küçülme.
- IPv4 ve doğrudan TCP taşıyan IPv6; uzunluk kontrollü ClientHello/SNI ayrıştırma.
- Kullanıcıya özel yerel IPC erişim listesi, uzak pipe istemcilerini reddetme, SCM PID doğrulaması, 4 KiB çerçeve sınırı ve zaman aşımı.
- Dinamik WinDivert yüklemeden önce sabit SHA-256 kontrolü. Kurulumda sürücü imzası kontrolü ve korunan Program Files dizini.
- Doğrulanmış sürücü dosyalarını yükleme ömrü boyunca kilitleme, kapanışta paket tamponlarını temizleme, sınırlandırılmış kontrol kuyruğu.
- Yerel sayfaya kısıtlı Tauri komut izinleri; haricî gezinme/indirme/yeni pencere kapalı. Arayüz yükseltilmiş yetkiyle çalışmayı reddeder, geçici WebView profili kullanır.
- Trafik günlüğü, telemetri, hesap, reklam SDK’sı, CDN fontu ve otomatik dış bağlantı yok.

**Bu bir VPN değildir.** IP adresini gizlemez ve ek tünel şifrelemesi sağlamaz. “Motor çalışıyor” yalnızca paket motorunun durumudur; belirli bir sitenin açıldığının doğrulaması değildir. Daha hızlı veya daha etkili olduğu henüz kanıtlanmadı.

17 Eylül 2026 bilgisayarımdaki testte **ters sıra / 2 bayt + hatalı checksum** ile Discord, Roblox ve iki servis API hedefi HTTP 200 döndürdü. Motor kapalıyken aynı hedefler bağlantıyı sıfırladı. [0.3 canlı raporu](docs/LIVE-TEST-0.3.md).

## Çalıştırma

Gereksinimler: Windows 10/11 x64, WebView2 Runtime, Node.js 22.12+, Rust MSVC stable, Visual Studio C++ Build Tools ve Windows SDK, PowerShell 7.2+ (`pwsh`). Bu çalışma alanında taşınabilir Rust araçları varsa `scripts/toolchain.ps1` onları bulur; sistem PATH ayarını değiştirmez.

Proje dizininde normal kullanıcı PowerShell:

```powershell
npm ci
pwsh -File .\scripts\build.ps1
```

Çıktı: `.artifacts/TairaDPI-0.3.0-windows-x64.zip` ve `.artifacts/release/` klasörü. ZIP; arayüzü, hizmeti, WinDivert dosyalarını, kurulum/kaldırma betiklerini, lisansları ve SHA-256 listesini içerir. Paketi kalıcı klasöre çıkartıp `BASLANGIC.txt` adımlarını izleyin; paket klasöründe `pwsh -File .\install-service.ps1` çalışır. Kaynaktan kurulum komutu aşağıdadır. Build komutu hizmet veya sürücü kurmaz. WebView2 Runtime cihazda kurulu olmalıdır. Uygulama/hizmet EXE’leri bu geliştirme sürümünde kod imzalı değildir; SHA-256 listesi yayıncı imzası yerine geçmez.

**Bir kez**, aynı Windows hesabıyla açılmış yönetici PowerShell’de:

```powershell
pwsh -File .\scripts\install-service.ps1
```

Bu komut hizmeti `%ProgramFiles%\TairaDPI` altında LocalSystem olarak kurar. Arayüz hesabının SID’si pipe erişim listesine yazılır. Farklı bir yönetici hesabıyla kuruyorsanız, arayüz kullanıcısının `whoami /user` çıktısından SID’yi alıp `-OwnerSid S-1-5-21-...` parametresiyle verin. Bu alpha yalnızca bu biçimdeki yerel/AD hesap SID’lerini destekler; Azure AD SID’leri desteklenmez.

Hizmet otomatik başlar, fakat **DPI motoru varsayılan olarak kapalıdır**. Normal kullanıcı olarak `.artifacts/release/tairadpi.exe` dosyasını açın ve **DPI’ı başlat** düğmesine basın. İlk motor başlatılışında WinDivert kendi sürücüsünü kaydeder/yükler. Antivirüs veya sürücü imzası korumalarını kapatmayın; engellenirse hata kodunu inceleyin.

“Windows ile DPI’ı başlat” tercihi yalnızca motorun sonraki Windows/hizmet açılışında başlamasını ayarlar. “Arayüzü oturum açıldığında başlat” HKCU başlangıç girdisini Tauri üzerinden yönetir. Arayüzü taşımadan önce bu ayarı kapatın, taşıdıktan sonra yeniden açın. Pencerenin X düğmesi tepsiye küçültür. Tepsiden arayüzü kapatmak hizmeti durdurmaz.

## Gelişmiş motor ve 0.1 sürümünden geçiş

Motor dururken **Ayarlar → Gelişmiş motor** bölümünden TCP yeniden birleştirme, sahte paket yöntemi ve TTL seçilir. Sahte içerik gerçek SNI yerine sabit bir örnek alan adı kullanır. Gerçek paketlerin TTL değeri değişmez. Kapsam, bellek sınırları, ölçümler ve kullanım: [docs/ADVANCED-ENGINE.md](docs/ADVANCED-ENGINE.md).

0.2 kurulumundan geçerken arayüzden çıkın ve yeni paketin yönetici PowerShell penceresinde `pwsh -File .\update-service.ps1` çalıştırın. Kaynaktan karşılığı `scripts/update-service.ps1` betiğidir. Ayarlar ve sahip korunur; başarısız güncellemede eski EXE geri yüklenmeye çalışılır. Ardından yeni arayüzü açın. 0.1 hizmeti IPC v1 kullanır; kaldırıp yeni sürümü kurmak gerekir ve bu işlem tercihleri sıfırlar. Yeni profil değerleri için 0.3 arayüzü ve hizmeti birlikte kullanılmalıdır.

## Geliştirme

```powershell
npm run dev                      # Yalnızca tarayıcı önizlemesi; motoru simüle etmez
pwsh -File .\scripts\dev.ps1      # Tauri arayüzü; hizmet ayrı kurulmuş olmalı
. .\scripts\toolchain.ps1
cargo test --locked --workspace
cargo test --locked -p taira-engine -- --ignored
npm run test:frontend
npm run build
```

Son Rust testi için önce `scripts/fetch-driver.ps1` çalışmalıdır. Test yalnızca resmi DLL’nin kullanıcı alanındaki filtre derleyicisini ve checksum yardımcısını kullanır; `WinDivertOpen` çağırmaz, sürücü kurmaz, paket yakalamaz. Gönderilen bölümlerin checksum değerlerini bağımsız WinDivert uygulamasıyla karşılaştırır.

## Bilinen sınırlar

- TCP/443 ilk TLS kaydı işlenir. İsteğe bağlı yeniden birleştirme: 64 akış, 32 paket/akış, 64 KiB/akış, toplam 2 MiB paket baytı ve 120 ms bekleme hedefi. Birden çok TLS kaydına yayılmış ClientHello desteklenmez.
- QUIC/HTTP3, düz HTTP/80, DNS aşma/DoH/DoT ve pasif DPI RST bastırma henüz yoktur. TTL değeri otomatik belirlenmez; başarı ağ yoluna ve DPI davranışına bağlıdır.
- IPv4 seçenekleri, IP parçaları, IPv6 uzantıları/jumbogramları, TCP MD5/AO, SYN/RST/URG ve tanınmayan başlangıçlar değiştirilmeden iletilir.
- Alan adı/proses bazlı kapsam yoktur: uygun bütün giden TCP/443 ClientHello adayları seçilir. ECH içindeki gizli SNI açılmaz.
- Motor hatasında yakalama tanıtıcısı kapanır. Kuyrukta kalan aday paketler kaybolabilir ve TCP yeniden iletimi gerekebilir; kesintisiz geçiş/kayıpsızlık garantisi yoktur.
- Stop komutu yeni yakalamayı kapatır, sıradaki paketleri bölmeden geri gönderir ve iş parçacığını bekler. Başarısız sürücü I/O’sunun kernel seviyesinde kilitlenmesi henüz saha testinde doğrulanmamıştır.
- Hizmet kurulumu/kaldırma, yeniden başlatma, farklı kullanıcı IPC erişimi ve gerçek ISS aşma başarısı hedef makinelerde doğrulanmalıdır. Derleme ve sentetik paket testleri bunun yerine geçmez.
- Genel dağıtımdan önce EXE/kurulum imzalama, bağımlılık incelemesi ve bağımsız güvenlik değerlendirmesi gerekir.

## Gizlilik ve performans

Paketler yalnızca çalışma belleğinde işlenir. Hedef adres/alan adı/paket içeriği olay listesine veya kalıcı dosyaya yazılmaz. Arayüzde son 50 durum olayı bellektedir. Windows crash dump/pagefile veya yönetici yetkili bir süreçten gizlilik garantisi verilmez. Kalıcı motor ayarları korumalı HKLM hizmet anahtarında tutulur.

Varsayılan filtre TLS başlangıç adaylarını sürücü seviyesinde seçer; sıradan TLS veri paketleri kullanıcı alanına kopyalanmaz. TCP yeniden birleştirme açılırsa devam parçaları için giden TCP/443 veri paketleri de yakalanır; CPU maliyeti artabilir. Yeniden kullanılan çıktı tamponları, sınırlı akış tamponları ve atomik sayaçlar vardır. Oluşturulan segmentlerin checksum’ları ikinci kez hesaplanmaz. Arayüz görünürken durum sorgusu 2,5 saniyede bir yapılır; sorgular çakışmaz, gizli sayfa sorgulamaz. 3D model durum sayaçlarından bağımsızdır ve yalnızca kullanıcı etkileşiminde hareket eder. Tam ClientHello yolunda, sahte modlar dahil, paket başına ek heap tahsisi olmadığı test edilmiştir. Parçalı kayıtların saklanması sınırlı ek tahsis gerektirir. CPU mikro ölçümünün yöntemi ve sonuçları: [docs/ENGINE-PERFORMANCE.md](docs/ENGINE-PERFORMANCE.md). Bu sonuçlar ağ kapasitesi veya rakiplere karşı üstünlük değildir. Test planı: [docs/VALIDATION.md](docs/VALIDATION.md). Hizmet güven sınırları: [docs/SERVICE-SECURITY.md](docs/SERVICE-SECURITY.md).

## Kaldırma

Arayüz ayarlarından arayüz otomatik başlangıcını kapatın. Yönetici PowerShell:

```powershell
pwsh -File .\scripts\uninstall-service.ps1
```

Komut yalnızca TairaDPI hizmetini ve bilinen kurulum dosyalarını kaldırır. Diğer uygulamaların da kullanabildiği WinDivert hizmetini zorla silmez. Sürücü, kullanan süreçler kapandıktan sonraki Windows yeniden başlatmasında kaldırılabilir. DNS, proxy, güvenlik duvarı ve sertifika ayarları uygulama tarafından değiştirilmez.

## Yapı

```text
src/                 React arayüzü ve tipli IPC köprüsü
src-tauri/           Yetkisiz masaüstü kabuğu, tepsi, autostart
crates/protocol/     Sürümlü ve boyut sınırlı IPC + hizmet kimliği doğrulama
crates/engine/       Güvenli paket ayrıştırıcısı ve sınırlı WinDivert FFI
crates/service/      Windows SCM yaşam döngüsü, kullanıcı ACL’si, ayarlar
scripts/             Doğrulanan indirme, derleme, kurulum ve kaldırma
docs/                Mimari kararlar ve doğrulama planı
```

TairaDPI kaynak kodu MIT lisanslıdır. WinDivert kendi lisansına tabidir; [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) dosyasına bakın.
