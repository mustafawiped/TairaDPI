# Doğrulama ve sonraki aşama

## Tekrarlanabilir kontroller

Normal kullanıcı PowerShell, proje kökünde:

```powershell
. .\scripts\toolchain.ps1
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
pwsh -File .\scripts\fetch-driver.ps1
cargo test --locked -p taira-engine -- --ignored
npm run test:frontend
npm run build
```

17 Eylül 2026 yerel doğrulaması: 48 varsayılan Rust testi, ayrıca 2 resmi DLL testi ve 16 arayüz testi geçti. Rustfmt, workspace Clippy (`-D warnings`) ve TypeScript/Vite üretim derlemesi geçti. `npm audit --omit=dev` üretim JavaScript bağımlılıkları için bilinen açık bildirmedi; bu sonuç Rust/sürücü denetimi veya bağımsız güvenlik incelemesi değildir.

Paket testleri: IPv4/IPv6 reassembly, TCP sequence wraparound, FIN/PSH/CWR, IP/TCP checksum, bütün kesilme noktaları, IP parçaları ve uygunsuz TCP bayrakları, rastgele bayt dizileri, bozuk ClientHello uzunlukları, SNI tekrarı ve sıfır heap tahsisi. IPC testleri: aşırı büyük/kesilmiş çerçeveler, bilinmeyen komut/alanlar. Hizmet testleri: SID/SDDL enjeksiyonunun reddi, minimum pipe hakları, 32 ardışık gerçek yerel istemci, motor bloke olduğunda zaman aşımı, sınırlandırılmış kuyruk ve kapanış önceliği. Resmi DLL testleri: filtre derleme, bağımsız checksum karşılaştırması ve dosya değiştirme kilidi; paket yakalama yapmaz.

Arayüz testleri: eski durum yanıtlarının yeni Start/Stop sonucunu değiştirememesi, bağlantı kesilmesi, başarısız komut sonrası yeniden deneme, pencere gizlendiğinde sorgulamayı durdurma, çakışan sorguları önleme, durum eşlemesi, uyarı sırası, sayfa odağı ve Escape, kilitler, çift tıklama ve tuş tekrarı. Tauri testleri yalnızca tam yerel origin/başlangıç yolu için gezinmeye izin verildiğini doğrular.

5 Aralık 2026'da arayüz, Vite geliştirme sunucusuna karşı bir Chromium tarayıcı bölmesinde 360 × 600 ve 288 × 480 (Windows'ta %125 metin boyutunun karşılığı) boyutlarında görsel olarak incelendi. 360 × 600'de her ana ekran durumu kaydırmadan ve yatay taşma olmadan sığdı; 288 × 480'de ana ekranda ve iki bölümü açık Ayarlar'da yatay taşma görülmedi, dikey kaydırma uyarıya ulaştırdı. Ayarlar, Kurulum'un Ayarlar üzerinde açılışı ve Escape ile odağın dönüşü kontrol edildi. Konsolda hata veya uyarı görülmedi. Bu kontrol native WebView2 piksel doğrulamasının ve tüm işletim sistemi ağ davranışının ölçümünün yerine geçmez.

CPU mikro ölçümü ve sınırları: [ENGINE-PERFORMANCE.md](ENGINE-PERFORMANCE.md). Sürücü/servis canlı kabul testinin yerini tutmaz.

Release EXE normal kullanıcı olarak açıldı. Windows erişilebilirlik ağacında InPrivate WebView, “Hizmet bağlı değil”, devre dışı motor başlatma ve kullanılabilir arayüz başlangıç tercihi doğrulandı. Bu, Tauri yerel kaynaklarının ve komut köprüsünün paket içinde çalıştığını gösterir. Native ekran yakalama aracı Windows sürümünde `SetIsBorderRequired / E_NOINTERFACE` hatası verdi; bu nedenle native piksel/etkileşim otomasyonu tamamlanmadı. Görsel ve 3D etkileşim kontrolleri aynı arayüzün yerel geliştirme görünümünde yapıldı.

0.2 ek testleri: tüm TCP parça sınırları, sıra dışı ve örtüşen parçalar, gerçek 2 MiB toplam tampon sınırına ulaşma, akış/paket sınırları, yeni trafik olmadan 120 ms süre dolumu, süreyi uzatmayan retransmitler, gönderim hatasında boşaltma, bağımsız sahte TLS içeriği, TTL/sıra numarası, tekrar bastırma, gönderim bütçesi ve eski ayar JSON geçişi. Arayüzde gelişmiş kontrollerin kilitlenmesi, diğer tercihleri koruması ve 1–32 TTL aralığı doğrulanır. Resmi DLL iki filtreyi ve sahte paket checksumlarını da doğrular. Ayrıntı ve güncel CPU mikro ölçümü: [ADVANCED-ENGINE.md](ADVANCED-ENGINE.md).

Önceki native EXE kontrolü 0.1 sürümüne aittir. 0.2 gelişmiş ayar ekranı yerel tarayıcı önizlemesinde kontrol edildi; bu, yeni sürücü I/O yolunun canlı doğrulaması değildir.

## Kurulum dosyası (0.4.0)

`scripts/test-setup-service.ps1`, `scripts/test.ps1` kapısının parçasıdır ve hem Windows PowerShell 5.1 hem PowerShell 7 altında çalışır. Normal kullanıcıyla ve ağsız çalışır; hizmete, HKLM'e ve Program Files klasörüne dokunmaz. HKCU altında yalnız kendi oluşturup sildiği geçici bir anahtarı kullanır. Kontroller:

- SID kuralı (`crates/service` testleriyle aynı örnekler) ve hizmet komut satırının birebir biçimi. Fazladan argüman, başka klasör, tırnaksız yol ve sistem hesabı SID'i reddedilir.
- Sabit kurulum klasörü. Büyük harfli yazım ve sondaki `\` kabul edilir; başka klasör, alt klasör, benzer ad, x86 Program Files ve boş değer reddedilir.
- Bellekteki klasör ve kayıt defteri ACL'leri: korumalı, sahibi Administrators, yalnız beklenen kurallar.
- Sürücü özetleri ve varsayılan ayar JSON'u `install-service.ps1` ile aynıdır. Sahte sürücü dosyaları reddedilir, gerçek dosyalar kabul edilir.
- PowerShell 7 penceresinden başlatma (yalnız PowerShell 7 geçişinde): `cmd.exe` üzerinden açılan Windows PowerShell, PowerShell 7 modül yolunu devralsa da sürücü doğrulamasını ve hizmet sorgusunu çalıştırır.
- Junction içeren yol reddedilir. Oturumdaki `explorer.exe` sahibi geçerli kullanıcı olarak bulunur.
- Kullanımdaki sürücü dosyası: `LoadLibraryEx` ile görüntü olarak eşlenen kopya silinemez; adım onu `WinDivert64.sys.1.old`, ikinci seferde `WinDivert64.sys.2.old` adıyla yana alır. Kullanılmayan dosya doğrudan silinir.
- Ayar anahtarı: geçici HKCU anahtarında eksik `Settings` varsayılanla yazılır, var olan değer değişmez, ACL korumalıdır. 5.1 geçişi Windows PowerShell dalını çalıştırır.
- Yetkili kullanıcı sırası: işaret, oturum sahibi, geçerli hesap. Geçersiz işaret reddedilir.
- Sahte hizmet işlemleriyle kurulum, geri alma, kaldırma ve durdurma mantığı. Yalnız bu çalıştırmada oluşturulan hizmet geri silinir; başka klasördeki ya da başka hesaptaki hizmete dokunulmaz. Durdurma ve kaldırma, hizmetten sonra sürücü dosyasını yana alır; kaldırmada bu adımın hatası kaldırmayı durdurmaz.
- Giriş noktası: bilinmeyen eylem, yönetici olmayan kullanıcı, başka klasör ve başarısız eylem tam olarak 1 döndürür. Başarılı Stop, Install ve Uninstall tam olarak 0 döndürür ve sabit klasörle bir kez çalışır.
- Paketleme: sürüm her yerde 0.4.0; ana Tauri yapılandırmasında kaynak yok; ek yapılandırmada yedi kaynak, Türkçe ve makine geneli kurulum; kanca dosyasında BOM ve dört kanca. Yeniden başlatmada yalnız yana alınan `WinDivert64.sys.*.old` kopyaları silinir; asıl sürücü yolu hiçbir zaman işaretlenmez.

### Canlı deneme

6 Aralık 2026'da kullanıcı onayıyla bir Windows 11 Pro x64 (10.0.26300) bilgisayarda, sürümdeki kurulum dosyasıyla (SHA-256 `5f83e6c3…`) yapıldı; beş adım da beklendiği gibi geçti. UAC onaylarını kullanıcı verdi; kontroller yönetici gerektirmeyen okuma komutlarıyla yapıldı. Adımlar:

1. Kurulum klasörü değiştirilir: kurulum uyarıyla durur, klasör oluşmaz, çalışan hizmet etkilenmez.
2. Arayüz, motor ve Discord açıkken betikle kurulmuş hizmetin üzerine, Dosya Gezgini'nden başlatılan kurulum: arayüz kapatılır, `WinDivert64.sys` yazma hatası çıkmaz, ayrıntı listesi okunur, bitişte yeniden başlatma sorulmaz ve uygulama açılır. Başlat menüsü kısayolu, hizmet bağlantısı, Discord, DNS sağlayıcı seçimi, sahip işareti ve ana EXE izinleri kontrol edilir.
3. Arayüz ve motor açıkken Ayarlar > Uygulamalar'dan kaldırma: hizmet, kısayol ve arayüz başlangıç değeri gider; internet normal çalışır. Sürücü kullanımda olduğu için klasörde yalnız `WinDivert64.sys.N.old` kopyaları kalır; bunlar ve klasör yeniden başlatmada silinir.
4. PowerShell 7 penceresinden başlatılan temiz kurulum (yeniden başlatmadan): uygulama açılır, motor ve Discord çalışır; DNS sağlayıcı varsayılandır, sahip işareti kullanıcının SID'idir.
5. Yeniden başlatma: `.old` kopyaları silinir; klasör ve 4. adımın kurulumu yerinde kalır, hizmet çalışır, motor başlar.

Sonuçlar:

1. Uyarı çıktı ve kurulum durdu; `C:\TairaDPI-deneme` oluşmadı. Hizmetin işlem numarası, arayüz ve kurulu dosyalar değişmedi; kurulum betiği hiç çalışmadı.
2. Kurulum betiği `Stop` ve `Install` eylemlerini 2 saniyede bitirdi. Motorun yüklediği sürücü `WinDivert64.sys.1.old` adıyla yana alındı. Yeniden başlatmada silinecekler listesine yalnız bu kopya yazıldı, asıl sürücü yolu yazılmadı. Hata penceresi ve yeniden başlatma sorusu çıkmadı. Quad9 seçimi, sahip işareti ve Discord korundu. Ana EXE'de yalnız kalıtılmış `SYSTEM` ve `Administrators` (F), `Users` (RX) kuralları var. Ayrıntı listesinin okunurluğu bu denemede ayrıca not edilmedi.
3. Hizmet, hizmet anahtarı, kaldırma kaydı ve Başlat kısayolu silindi. Klasörde yalnız `WinDivert64.sys.1.old` kaldı; silme listesine bu kopya ve klasör yazıldı. Arayüz başlangıç değeri denemeden önce de yoktu. Hata penceresi ve yeniden başlatma sorusu çıkmadı, internet normal çalıştı.
4. Kurulum `pwsh -NoProfile -Command` ile PowerShell 7 ortamından başlatıldı; betik iki eylemi de hatasız bitirdi. Uygulama açıldı, motor ve Discord çalıştı, DNS sağlayıcı Cloudflare'e döndü. Sahip işareti kullanıcının SID'iydi.
5. `.1.old` silindi ve silme listesi boşaldı. Klasör dolu olduğu için yerinde kaldı. Hizmet çalıştı; motor sürücüyü `C:\Program Files\TairaDPI\WinDivert64.sys` yolundan yükledi.

Ek olarak, yeniden başlatmadan sonra aynı sürüm "Bileşen Ekle/Yeniden Yükle" seçeneğiyle yeniden kuruldu. Bu kez sürücü doğrudan `WinDivert64.sys` dosyasını kullanıyordu. Kurulum onu `.1.old` adıyla yana aldı, yenisini yazdı ve hizmeti yeniden başlattı; hata çıkmadı.

### Kabul edilen sınırlar

- Sonraki bir sürümün kurulum dosyasında Tauri'nin varsayılan "önce kaldır" seçeneği seçilirse 0.4.0 kaldırıcısı hizmeti ve ayarları siler; yeni sürüm varsayılan ayarlarla kurulur. 0.5 planı bunu ele alır.
- Microsoft Entra ID (iş/okul) oturumları desteklenmez; hizmet yalnız `S-1-5-21-…` biçimindeki SID'leri kabul eder.
- Kurulum ayrıntı listesindeki satırlar sistemin OEM kod sayfasıyla aktarılır; Türkçe olmayan sistemlerde bazı harfler `?` görünebilir. Hata pencereleri etkilenmez.
- Kurulum dosyası WinDivert sürücüsünü içerdiği için Defender uyarabilir. Defender ayarlarına dokunulmaz.
- Motor bu açılışta çalıştıysa yana alınan `WinDivert64.sys.N.old` kopyası, kaldırmada da klasör, yeniden başlatmaya kadar kalır.

## Gerçek Windows kabul testi — kısmen yapıldı

17 Eylül 2026 bu bilgisayarda hizmet kurulumu, sürücü başlatma, beş profil ve kapalı/açık HTTPS kontrolleri yapıldı. 0.2 motoru çalıştı ancak Discord/Roblox erişimi sağlanamadı. 0.3 sürümünde ters sıra ve hatalı checksum ile her iki site ve iki API hedefi açıldı; kapalı/açık GET deneyi iki turda doğrulandı. [0.3 sonucu](LIVE-TEST-0.3.md). Kurulumdaki registry ACL yol hatası düzeltilip gerçek kurulumla doğrulandı. Ayrıntılar ve kapsam sınırları: [canlı test raporu](LIVE-TEST-2026-09-17.md). Aşağıdaki geniş kabul planı bütünüyle tamamlanmış değildir.

İzole Windows 10 ve Windows 11 x64 makinelerde:

1. Kurulumdan sonra Program Files ve HKLM ACL’lerini kontrol et. Standart kullanıcı dosyaları/ayarları doğrudan değiştirememeli; yalnızca tipli IPC komutları çalışmalı.
2. Kurulum sahibi hesapla arayüzü aç. Motor kapalı görünmeli. Farklı standart kullanıcıdan aynı pipe açma işlemi reddedilmeli.
3. Hizmet çalışmadan aynı pipe adını kullanan test sunucusu oluştur. Arayüz SCM PID eşleştirmesinde bu sunucuyu reddetmeli; kullanıcı token’ı impersonation için kullanılamamalı.
4. TLS bağlantısını motor kapalı/açık karşılaştır. IPv4 ve IPv6 HTTPS akışları sunucuda aynı uygulama verisini almalı. Paket kaydı yalnızca sentetik trafik ve açıkça izin verilen hedeflerde kullanılmalı; gerçek gezinme içeriği test raporuna alınmamalı.
5. İki parçalı ve yeniden sıralanmış sentetik TLS başlangıçları; idle timeout, SYN/RST/FIN, 64 akış/2 MiB sınırı ve sunucuda gerçek stream eşitliği. TTL 1 ve yüksek değerlerde gerçek TTL korunması, sahte verinin TCP streamine kabul edilmemesi ve bağlantı uyumluluğu. Başlat/durdur tekrarı, yoğun bağlantı açma, uyku/uyanma ve ağ adaptörü değişimi sırasında kilitlenme/handle büyümesi kontrolü.
6. Yanlış DLL/SYS, engellenen sürücü, send/recv hatası, bozuk IPC ve yarım kalan istemci durumlarında doğru hata gösterimi ve motor kapanışı.
7. Otomatik motor başlatmayı aç, Windows’u yeniden başlat, oturum açılmadan hizmet durumunu doğrula. Tercihi kapatıp tekrar doğrula.
8. Arayüz autostart/tepsi/tek örnek davranışını ve normal kullanıcı yetkisini doğrula. Başka bir yönetici hesabıyla kurulumda OwnerSid hedefini doğrula.
9. Kaldırmadan sonra TairaDPI SCM kaydı, dosyalar ve autostart tercihlerini kontrol et. Başka bir WinDivert kullanan uygulamayı bozmadığını doğrula.

## Performans karşılaştırması

Henüz referans uygulamaya karşı sonuç yok. Aynı makine/ağ/iş yükü ile motor kapalı, TairaDPI ve sürümü kaydedilmiş referans uygulama karşılaştırılmalı. Başlangıçtaki ısınma ayrı tutulmalı; en az 5 tekrar raporlanmalı.

| Ölçüm | Raporlanacak değer |
| --- | --- |
| Boşta kaynak | Hizmet ve arayüz ayrı CPU %, private bytes, working set |
| Bağlantı kurulumu | TLS p50/p95/p99, başarısız bağlantı ve yeniden iletim sayısı |
| Hız | HTTPS indirme/yükleme throughput, aynı hedef ve içerik |
| Yük | Saniyede ClientHello, kuyruk düşüşü, maksimum bellek |
| Yaşam döngüsü | Motor başlat/durdur süresi, 100 çevrim sonrası handle/thread sayısı |
| Aşma | ISS ve DPI yöntemi bazında, izin verilen hedeflere erişim başarısı |

Ölçümden önce “daha hızlı”, “her ISS’de çalışır” veya “sıfır yavaşlama” ifadesi kullanılmamalıdır.

## Öncelikli devam işleri

1. Windows hizmeti ve gerçek ağ kabul testleri; hatalara göre profilleri geliştirmek.
2. Eklenen ilk kayıt yeniden birleştirme ve sahte paket/TTL modlarının izole ağda paket kaybı, uyumluluk ve gecikme testleri.
3. DNS çözümünü kullanıcı seçimiyle tasarlamak; sağlayıcı gizliliği ve bootstrap sınırlarını belirlemek.
4. QUIC/HTTP3 için ayrı yaklaşım; sessizce UDP engellemek varsayılan olmamalı.
5. İmzalı kurulum paketi, imzalı sürüm güncellemeleri, SBOM ve bağımsız güvenlik değerlendirmesi.


0.3 güncelleme sağlamlığı ve gerçek IPC bozuk istek kabul testleri: [güncel güvenlik sonuçları](SERVICE-SECURITY.md). Bu kontroller bağımsız güvenlik denetiminin yerine geçmez.
