# TairaDPI mimarisi — v0.2

```mermaid
flowchart LR
    UI[React / normal kullanıcı] -->|sabit Tauri komutları| Desktop[Tauri Rust kabuğu]
    Desktop -->|yerel named pipe / kullanıcı DACL / SCM PID kontrolü| Service[Windows hizmeti / LocalSystem]
    Service --> Engine[Rust paket motoru]
    Engine -->|SHA-256 doğrulama / kısıtlı DLL arama| Driver[WinDivert 2.2.2]
    Driver -->|dar filtre veya TCP 443 devamları| Stream[Sınırlı ilk kayıt yeniden birleştirme]
    Stream --> Parser[Uzunluk kontrollü ayrıştırma]
    Parser -->|özgün segmentler veya bölünmüş segmentler| Driver
    Parser -->|isteğe bağlı sabit sahte ClientHello| Driver
```

## Yetki sınırı

WebView yükseltilmiş yönetici yetkisiyle açılmayı reddeder. Shell, genel dosya okuma/yazma ve uzak HTTP eklentileri yoktur. Renderer; durum, başlat, durdur, tipli ayarlar ve arayüz autostart komutlarını çağırır. Altı özel komut Tauri izin listesinde tanımlıdır; her çağrıda pencere adı ve tam yerel origin kontrol edilir. Tauri üretim CSP’si uzaktan script/font/iframe kaynaklarını engeller. Gezinme yalnızca yerel giriş sayfasıyla sınırlıdır; yeni pencereler ve indirmeler reddedilir. Geçici WebView profili kullanılır.

Paket yakalama, WinDivert gereği yönetici/SYSTEM yetkisi isteyen ayrı hizmettedir. Hizmetin EXE/DLL/SYS dosyaları Program Files altında, yalnızca Administrators ve SYSTEM yazabilir ACL ile kurulur. Registry ayarları standart kullanıcı tarafından doğrudan yazılamaz. Kullanıcı tarafından gönderilen yol, DLL adı, program argümanı, filtre veya shell komutu kabul edilmez.

Pipe `\\.\pipe\TairaDPI.v2` yalnızca SYSTEM ve kurulum sahibine açıktır. Uzak istemciler reddedilir. İlk açılış FIRST_PIPE_INSTANCE gerektirir; her işlem sonrası yenisi eskisi kapanmadan oluşturularak isim hizmet boyunca sahipli tutulur. İstemci, karşı tarafın PID’sini SCM’nin Running durumundaki TairaDPI hizmet PID’siyle eşleştirir. İstemci SECURITY_IDENTIFICATION kullanır; sahte pipe sunucusuna kullanıcıyı taklit etme yetkisi vermez. Sahibe generic-write yerine yalnızca veri okuma/yazma, öznitelik okuma ve synchronize hakları verilir.

Protokol: little-endian u32 uzunluk + en fazla 4096 bayt JSON. Sürüm alanı, kapalı komut enum’u, bilinmeyen alan reddi, sunucuda 3 saniye/istemcide 5 saniye zaman aşımı. Yanıt alındıktan sonra tek bayt ACK, ardından eski pipe tanıtıcısı kapatılır. Aynı kullanıcı kötü niyetliyse kendi motorunu durdurabilir veya IPC’yi meşgul edebilir; bu kullanıcı zaten kontrol sahibidir. Bir yerel yöneticiye karşı koruma iddiası yoktur.

## Paket doğruluğu

Saf Rust ayrıştırıcı uzunlukları doğrular, SNI alanını yalnızca bir aralık olarak kullanır. Bölme payload baytlarını değiştirmez. İkinci TCP sıra numarası wrapping aritmetiğiyle ilerletilir; FIN/PSH son segmente, CWR ilk segmente aittir. IPv4 ID ve IP uzunlukları ayarlanır. IPv4 ve TCP pseudo-header checksum’ları yeniden hesaplanır. IPv4 seçenekleri, IP parçaları, IPv6 uzantı başlıkları ve jumbogramlar, TCP MD5/AO seçenekleri, SYN/RST/URG bayraklı paketler ve tanınmayan başlangıçlar bölünmeden, değiştirilmeden iletilir.

Windows ABI kodu `windivert.rs` içinde sınırlandırılmıştır. Overlapped alımda tamponlar ve OVERLAPPED yapısı işlem tamamlanana kadar sabit adreste yaşar; iptalde CancelIoEx ardından tamamlanma beklenir. Address yapısı 80 bayt ve 8 hizalıdır. Shutdown ve close mutex ile serileştirilir. Controller yalnızca receive shutdown yapar; kapanmayı paket iş parçacığı yapar. Panic yakalandığında tanıtıcı kapanır. Kontrol komutları tek pipe işlemi üzerinden sıralanır.

## Gizlilik sınırı

TairaDPI uzaktaki bir sunucuya trafik taşımaz, TLS’i sonlandırmaz, CA sertifikası eklemez. SNI ve paket baytları işleme tamponlarında geçici olarak bulunur. Bunlar disk günlüğüne yazılmaz; işlem belleği/pagefile/crash dump yöneticiye karşı korunmaz. Log listesi yalnızca sabit durum mesajları ve sayılardan oluşur; arayüz son 50 olayı yalnız bellekte tutar. Kalıcı motor ayarları korumalı HKLM hizmet anahtarındadır.

## Neden bunlar ilk sürümde yok?

Özel kernel sürücüsü geliştirmek WDK, sürücü imzalama, çekirdek fuzzing ve geniş Windows sürüm testi gerektirir. Bu aşamada dar ve belgeli WinDivert sınırı tercih edildi. DoH ve QUIC kapsam dışındadır. 0.2, sınırlı ilk kayıt TCP yeniden birleştirmesi ile isteğe bağlı sahte paket/TTL ekler; [ADVANCED-ENGINE.md](ADVANCED-ENGINE.md) desteklenen alt kümeyi ve kaynak bütçelerini açıklar. Bir sonraki aşama gerçek ağda ölçüm ve uyumluluktur.
