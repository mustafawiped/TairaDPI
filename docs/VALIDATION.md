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
