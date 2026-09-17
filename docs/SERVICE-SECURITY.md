# TairaDPI hizmet ve IPC güvenliği

## Ayrı yetki alanları

React/Tauri arayüzü standart kullanıcı olarak çalışır. Paket motoru Windows hizmetidir; WinDivert sürücüsü için LocalSystem gerekir. Kurulum, hizmet token'ında yalnızca `SeChangeNotifyPrivilege` ve `SeLoadDriverPrivilege` tutar. Bu, LocalSystem hesabını bir sandbox'a dönüştürmez: sürücü ve hizmetin ele geçirilmesi hâlâ sistem yetkisi riski taşır. Arayüz yönetici olarak başlatılmamalıdır.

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

Gerçek yükseltilmiş kurulum, azaltılmış hizmet token'ıyla WinDivert başlatma, farklı kullanıcı hesabından erişim reddi, yeniden başlatma/autoconnect ve sürücü arızasında SCM kapanışı kontrollü Windows test makinesinde ayrıca doğrulanmalıdır. Bu kontroller geliştirme makinesinin hizmet/başlangıç/ağ durumunu değiştirmemek için çalıştırılmadı.

Kaynak: [Microsoft named-pipe access rights](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights), [WinDivert 2.2 kurulumu ve API](https://reqrypt.org/windivert-doc.html), yerel `sc.exe privs` yardım çıktısı.
