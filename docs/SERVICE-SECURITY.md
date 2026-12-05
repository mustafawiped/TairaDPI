# TairaDPI hizmet ve IPC güvenliği

## Ayrı yetki alanları

React/Tauri arayüzü standart kullanıcı olarak çalışır. WinDivert yönetici yetkisi gerektirir; bu uygulamada paket motorunun hizmeti LocalSystem olarak kurulmuştur. Gerekli ayrıcalık listesi `SeChangeNotifyPrivilege` ve `SeLoadDriverPrivilege` ile sınırlandırılır. Bu, LocalSystem hesabını bir sandbox'a dönüştürmez: sürücü ve hizmetin ele geçirilmesi hâlâ sistem yetkisi riski taşır. Arayüz yönetici olarak başlatılmamalıdır.

Program Files/TairaDPI dizini miras kapalı ACL ile SYSTEM ve Administrators için yazılabilir; Users yalnızca okuyup çalıştırabilir. Kurulum sahibi SID dosyası da aynı korumadadır. Hizmetin SCM erişim listesi SYSTEM/Administrators için tam, kurulum sahibi için yalnızca QUERY_STATUS erişimi verir. Parameters registry anahtarını yalnızca SYSTEM ve Administrators okuyup yazabilir. Sahip, ayarları tipli IPC komutuyla değiştirir.

## Yerel kontrol kanalı

`\\.\pipe\TairaDPI.v2` uzak bağlantıları reddeder. İlk açılış FIRST_PIPE_INSTANCE gerektirir; aynı adı önceden alan süreç varsa hizmet paket yakalamaya başlamaz. Her işlem bitince yeni pipe instance eski tanıtıcı kapanmadan oluşturulur. Böylece isim hizmet ömrü boyunca sahipli kalır; eski Tokio overlapped-read durumunun yeni istemciye taşınması önlenir. En fazla iki instance ve tek seri işlem vardır. Eski tanıtıcı önce disconnect edilmez: IOCP tamamlanmasını bekleyen tanıtıcının yanlışlıkla yeni istemci kabul etmesi engellenir.

Pipe DACL'si SYSTEM'e tam, sahip SID'ye `0x00100083` erişim verir: veri okuma/yazma, öznitelik okuma ve synchronize. GENERIC_WRITE verilmez; bu bayrak pipe üzerinde yeni sunucu instance oluşturma yetkisi de içerir. İstemci aynı dar haklarla açar; öznitelik okuma Windows IOCP kaydı için gereklidir. İstemci SECURITY_IDENTIFICATION ile açılır ve sunucu PID'sini SCM'nin Running durumundaki TairaDPI PID'siyle eşleştirir. Kimlik doğrulanmadan komut gönderilmez.

İstek/yanıt boyutu 1–4096 bayttır. Önce little-endian u32 uzunluk kontrol edilir; büyük tampon ayrılmaz. JSON bilinmeyen/tekrarlanan alanları ve enum dışı komutları reddeder. Yalnızca Status, Start, Stop ve Configure vardır; yol, DLL, shell, filtre ve URL kabul edilmez. İşlem zaman aşımı sunucuda 3, istemcide 5 saniyedir. Yanıttan sonra bir bayt alındı onayı beklenir. Zaman aşımında bağlantı kapatılır.

## Motor ve kapanma

Motor ve registry tek bir ayrı kontrol iş parçacığına aittir. En fazla dört bekleyen komut bulunabilir; kuyruk doluyken yeni iş kabul edilmez. Boştayken kanal üzerinde bekler, periyodik polling yapmaz. Senkron sürücü başlatma/durdurma işlemleri Tokio/SCM event loop'unu bloke etmez. Yanıt bekleyicisi kapanmış ve henüz başlamamış komutlar atlanır. Hizmet kapanışı bekleyen mutasyonlardan önceliklidir; motoru tutan iş parçacığı bitmeden Stopped bildirilmez. Başlangıç/kapanışta SCM checkpoint her saniye ilerler.

Başlamış bir Windows sürücü çağrısı güvenli biçimde zorla iptal edilemez. İstemci zaman aşımına uğrasa da başlamış Start/Stop/Configure tamamlanabilir; arayüz yeniden Status okumalıdır. Kernel sürücü I/O'su takılırsa kapanma bekleyebilir. Kontrol sahibi kötü niyetli bir süreç kendi motorunu durdurabilir veya IPC'yi meşgul edebilir; aynı kullanıcı içindeki süreçler arasında izolasyon iddiası yoktur. Yerel yöneticiye karşı koruma iddiası yoktur.

## Kurulum ve kaldırma

Kurulum script'i hem kaynak checkout hem de EXE/DLL/SYS dosyalarıyla aynı dizindeki taşınabilir paket düzenini destekler. Var olan hedefin üzerine yazmaz. Yolun tüm mevcut bileşenlerinde reparse point reddedilir. Sürücü dosyaları sabit SHA-256 ile kopyalamadan önce ve sonra doğrulanır; SYS Authenticode imzası da iki kez doğrulanır. Hizmet EXE'sinin kopyalanırken değişmediği hash karşılaştırmasıyla kontrol edilir. Bu EXE hash'i yayıncı kimliği doğrulaması değildir; imzalı sürüm dağıtımı ayrıca gerekir.

Kaldırma, korumalı sahip işaretini, tam hizmet komut satırını ve LocalSystem hesabını doğrular; prefix eşleşmesi yeterli sayılmaz. Motor gerçekten durmadan dosyalar kaldırılmaz. Yalnızca sabit dosya listesi silinir, recursive silme yoktur. Kurulum rollback'i durdurulamayan hizmetin dosyalarını korur. Paylaşılan WinDivert hizmeti kaldırılmaz. Kullanıcı DNS/proxy/firewall ayarları değiştirilmez.

## Doğrulama sınırı

`cargo test -p taira-protocol -p taira-service --offline`: çerçeve sınırları/kesilme, fazladan alan/komut reddi, SID doğrulama, bloke motor sırasında async deadline, iptal edilen işler, kuyruk sınırı/kapanış önceliği, minimum pipe hakları ve 32 ardışık gerçek Windows pipe istemcisi. Pipe testleri geçici yerel isimlerde çalışır; hizmet kurmaz ve paket yakalamaz. `cargo clippy -p taira-protocol -p taira-service --offline --no-deps -- -D warnings` ve PowerShell AST syntax kontrolü uygulanır.

Gerçek kurulum ve güncelleme bu bilgisayarda kullanıcı onayıyla yapıldı. Aşağıdaki güncel sonuçlar önceki test planının yerini bu kapsamda alır.

Kaynak: [Microsoft named-pipe access rights](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights), [WinDivert 2.2 kurulumu ve API](https://reqrypt.org/windivert-doc.html), yerel `sc.exe privs` yardım çıktısı.

## Güncelleme güvenliği ve geri dönüş

`update-service.ps1`, kurulum sahibi işaretini ve SCM komut satırını doğrular. Kurulum klasörünün mirası kapalı olmalı; klasör, hizmet EXE ve sahip işaretinin sahibi SYSTEM/Administrators olmalı. Null DACL veya başka bir kimliğe yazma, silme, izin değiştirme ya da sahiplik alma hakkı veren ACL reddedilir. Bu kontrol yerel yönetici saldırganına karşı koruma iddiası değildir.

Yeni EXE önce korunan kurulum klasöründe `CreateNew` ile hazırlanır. Kaynak dosya yazma/silme paylaşımı olmadan bir kez açılır; aynı açık tanıtıcı üzerinden SHA-256 hesaplanır ve kopyalanır. Hazırlanan dosya diske flush edilir, aynı tanıtıcıdan tekrar doğrulanır. Bu aşama hizmet durdurulmadan tamamlanır. 0 veya 64 MiB üzeri kaynak reddedilir.

Hizmetin gerçekten durduğu doğrulandıktan sonra `File.Replace` ile eski EXE yedeklenir ve hazırlanmış EXE devreye alınır; ACL birleştirme hataları yok sayılmaz. Yeni dosya hash ve ACL kontrolünden sonra hizmet başlatılır. Başlatma/değiştirme başarısızlığında hizmetin durduğu beklenir; eski hash ile eşleşen yedek geri alınır. Yanlış yedekle otomatik başlatma yapılmaz. Eski hedefin kaybolduğu kısmi değiştirme hatası da ele alınır. Başarılı başlatmadan sonra yedek kaldırılır.

Elektrik kesintisi veya işletim sistemi/disk arızasında tam işlemsel dayanıklılık garantisi yoktur. Önceki `.update-stage`/`.update-backup` dosyası varsa sonraki güncelleme bunların üzerine yazmaz; yönetici incelemesi için durur. Script ve yeni EXE henüz imzalı değildir: hash, güvenilir yayıncı kimliği sağlamaz. Yalnızca güvenilen kaynak/paket yönetici olarak çalıştırılmalıdır. Kaynak: [Microsoft File.Replace](https://learn.microsoft.com/en-us/dotnet/api/system.io.file.replace), [ReplaceFileW hata durumları](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew).

## 17 Eylül 2026 canlı sağlamlaştırma kontrolleri

- Hazırlama + ReplaceFile güncellemesi gerçek kurulu hizmette tamamlandı. Ayarlar/sahip korundu; kurulu ve derlenen EXE SHA-256 eşleşti.
- SCM hesabı LocalSystem, gerekli ayrıcalık listesi `SeChangeNotifyPrivilege/SeLoadDriverPrivilege` olarak okundu. Bu yapılandırma kontrolüdür; tüm çalışma anı token haklarının dökümü değildir.
- Program Files klasörünün korumalı DACL'si SYSTEM/Administrators tam erişim, Users yalnızca okuma/çalıştırma gösterdi. Normal kullanıcı token'ıyla mevcut EXE'yi yazma için açma denemesi AccessDenied verdi; hiçbir bayt yazılmadı. Parameters DACL'sinde yalnızca SYSTEM/Administrators var.
- Kurulu hizmete altı bozuk istek gönderildi: sıfır/aşırı büyük uzunluk, yarım kalan gövde, tanınmayan komut, tekrarlanan sürüm alanı, ek DLL yolu alanı. Her biri reddedildi; sonrasında kimliği doğrulanan Status aynı ayarlar/durumu döndürdü. Uyumsuz sürümlü Start isteği motoru başlatmadı. Araç: `cargo run --release -p taira-protocol --example probe_ipc`. Bu araç yetkili yerel kabul testi içindir; dağıtım paketine girmez.
- `scripts/test-service-update.ps1`: dosya hazırlama, var olan dosyayı ezmeme, eski baytları koruyan değiştirme, yanlış hash reddi, geri dönüş, eksik hedefe geri dönüş, eşzamanlı yazıcı/boş kaynak reddi, null DACL ve güvenilmeyen sahip/hak reddi doğrulandı. Testler yalnızca çalışma alanı küçük dosyalarını ve bellek içi ACL nesnelerini kullanır.
- Motor tekrar başlatıldı; Cloudflare, Discord, Roblox ve iki API hedefinde iki GET denemesinin tamamı HTTP 200. Motor otomatik açılma tercihi kapalı kaldı.

Farklı kullanıcı hesabı/uzak istemciyle canlı erişim reddi, uyku/uyanma, Windows 11, güç kesintisi, gerçek sürücü arızası ve kötü niyetli paketlerin uzun süreli fuzz testi tamamlanmış değildir. Üçüncü taraf çekirdek sürücüsünün iç kodu bu çalışmanın denetim kapsamı değildir. Yerel tarayıcı önizlemesi son turda araç tarafından engellendi; 0.3 yeni seçeneklerinin piksel kontrolü tamamlanmadı, otomatik arayüz testleri ve üretim derlemesi geçti. Bağımsız güvenlik incelemesi ve EXE imzalama genel dağıtımdan önce gereklidir.
