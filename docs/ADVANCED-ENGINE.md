# TairaDPI 0.3 — ters sıra, TCP reassembly ve sahte paketler

Motor, TCP bölme sırası, yeniden birleştirme ve sahte paket seçeneklerini sunar. Varsayılan profil SNI bölmedir; yeniden birleştirme ve sahte paket **kapalıdır**. Ayarlar yalnızca motor dururken değişir. Motorun çalışması veya sayaçların artması, DPI engelinin aşıldığının kanıtı değildir.

## TCP yeniden birleştirme kapsamı

Bu bir genel amaçlı TCP yığını değildir. Giden TCP/443 bağlantısında tanınan TLS başlangıcından itibaren **ilk TLS kaydı** birleştirilir. İlk gözlenen veri TLS kayıt başlangıcını taşımalıdır; başlangıçtan önce gelen parçalar geçmişe dönük toplanmaz. TLS başlığı tek baytlık ilk parçaya bölünebilir. Başlangıçtan sonra sıra dışı parçalar, aynı içeriğe sahip örtüşmeler ve 32 bit TCP sıra numarası taşması desteklenir. Çelişen örtüşmelerde uç sistemin hangi baytı seçeceği tahmin edilmez; özgün paketler iletilir.

| Kaynak | Sınır |
| --- | ---: |
| Aynı anda bekleyen başlangıç | 64 |
| Akış başına özgün paket | 32 |
| Akış başına saklanan paket baytı | 64 KiB |
| Toplam saklanan paket baytı | 2 MiB |
| Birleştirilen ilk TLS kaydı | 16 KiB + 5 bayt başlık |
| İlk parçadan itibaren bekleme hedefi | 120 ms |

120 ms, paket işçisinin süre dolum hedefidir; Windows zamanlayıcısı ve sürücü I/O gecikmesi nedeniyle gerçek teslim süresi için kesin üst sınır değildir. Tekrar iletim süreyi uzatmaz. Tamamlanmayan, sınırı aşan, bozuk veya çelişen başlangıçlar özgün paketleriyle iletilir. Durdurmada bekleyen akışlar boşaltılır; gönderim başarısız olsa bile kalan paketler için gönderim denenir ve hata bildirilir. İşletim sistemi/sürücü hatalarında kayıpsızlık garantisi yoktur.

Tamamlanan kayıt yalnızca bölme konumunu bulmak için kullanılır. Büyük bir birleşik IP paketi üretilmez: özgün segmentlerin başlıkları, sıra numaraları ve arayüz bilgileri korunur; normal profiller geliş sırasını, ters profiller azalan akış ofseti sırasını kullanır; bölme noktası bir segmentin içindeyse yalnızca o segment ikiye ayrılır. TCP payload baytları değişmez. Birleştirme çalışma alanı her incelemeden sonra sıfırlanır; saklanan paketler serbest bırakılırken `zeroize` uygulanır.

Devam paketleri TLS işareti taşımadığı için bu seçenek açıkken giden TCP/443 veri paketleri ile SYN/FIN/RST de yakalanır. Bu ek kullanıcı/çekirdek geçişi maliyeti oluşturur. Kapalıyken dar ClientHello aday filtresi kullanılır. İşçi, bekleyen akış yokken süreli sorgulama yapmaz; overlapped receive olayı üzerinde bekler. Akış varken en yakın son tarihe kadar bekler. İptal edilen I/O tamamlanmadan tampon veya olay tanıtıcısı serbest bırakılmaz. API sözleşmesi: [WinDivert alımı](https://reqrypt.org/windivert-doc.html#divert_recv_ex), [CancelIoEx](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-cancelioex).

## Bölme profilleri

SNI ve TLS kayıt başlığı profilleri ilk parçayı önce gönderir. **Ters sıra / 2 bayt** ilk iki TLS baytını ikinci sırada, devamını ilk sırada gönderir. **Ters sıra / SNI** aynı sıralamayı SNI içinden bölerek uygular. TCP sıra numaraları ve gerçek uygulama baytları korunur. Kısmi gönderim başarısızlığında özgün paketin yeniden iletimi denenir. Yeniden birleştirme açıksa özgün segmentler de ofsetlerine göre ters gönderilir.

## Sahte paket ve TTL

- **Kapalı:** ek paket oluşturulmaz.
- **Sıra numarası:** doğrulanmış gerçek ClientHello öncesinde sabit örnek ClientHello gönderilir. Sıra numarası, gerçek başlangıçtan wrapping aritmetiğiyle `2^30` geriye alınır.
- **Hatalı checksum:** gerçek SEQ/ACK ile bağımsız örnek ClientHello gönderilir; doğru TCP checksum değerinin bir biti değiştirilir. Uç sistemin bunu reddetmesine dayanır. Ara cihaz checksum'u düzeltirse bağlantı bozulabilir; isteğe bağlıdır.
- **Checksum + sıra:** checksum-only ve sıra numarası sahte paketlerini ayrı gönderir. Tek pakette iki yöntemi birleştirmez. Her ikisi hız bütçesinden düşer.
- **TTL fooling:** aynı sıra numarası önlemine ek olarak yalnızca sahte paketin IPv4 TTL veya IPv6 Hop Limit değeri değiştirilir. Değer 1–32; başlangıç değeri 3. Otomatik hop tahmini veya tarama yoktur.

Sahte TLS içeriği bağımsız oluşturulur: `www.example.com`, sabit örnek random, boş session ID. Gerçek SNI, TLS random, session ID ve key share kopyalanmaz. IP/TCP başlığı gerçek hedef bağlantının adreslerini, portlarını ve desteklenen TCP seçeneklerini taşır. Bu yüzden sahte paket anonim değildir. Gerçek paketlerin TTL değeri değişmez. IP/TCP checksum'ları yeniden hesaplanır; checksum-only sahte paketin TCP checksum'u ardından kasıtlı bozulur ve gönderim yolu bu değeri düzeltmez; SYN/FIN/RST/URG veya ECN bayrağı sahte pakete taşınmaz.

`2^30` kaydırma, standart TCP'nin maksimum ölçekli alım penceresinden büyüktür; bu seçim normal uç sistemin sahte veriyi gerçek akışa eklememesini amaçlar. Uç sistem ve ara cihaz uyumluluğu için saha testi gerekir; bu matematik DPI cihazının nasıl davranacağını veya bağlantının etkilenmeyeceğini garanti etmez. Referanslar: [TCP sıra uzayı ve kabul kuralları, RFC 9293](https://www.rfc-editor.org/rfc/rfc9293.html), [pencere ölçekleme, RFC 7323](https://www.rfc-editor.org/rfc/rfc7323.html).

Aynı bağlantı anahtarı + başlangıç sıra numarası için 5 saniyelik tekrar bastırma vardır. En fazla 256 girişlik önbellek yalnızca adres/port, arayüz, sıra numarası ve son tarih tutar; paket içeriği tutmaz. Süresi dolan girişler sonraki sahte-paket adayında çıkarılır; boşta anında bellek silme iddiası yoktur. Her 1 saniyelik sayaç penceresinde en fazla 32 sahte paket gönderilir. Pencere sınırında kısa süreli iki grubun yakın gelmesi mümkündür. Tamponlar veya akış anahtarları diske/telemetriye yazılmaz; process dump/pagefile ve yerel yöneticiye karşı gizlilik garantisi yoktur.

## Kullanım ve yükseltme

Motoru durdurun. **Ayarlar → Gelişmiş motor** bölümünde gerekli seçenekleri açıp yeniden başlatın. TTL ağ yoluna bağlıdır; değer fazla düşükse sahte paket DPI'a ulaşmayabilir, fazla yüksekse sunucuya ulaşabilir. Ek sıra numarası önlemi yalnızca sıra ve TTL sahte paketlerinde kullanılır. Checksum-only paketi gerçek SEQ/ACK değerlerini korur. Sorun yaşanırsa sahte paketi kapatıp varsayılan profili deneyin.

**Etkinlik** ekranı gönderilen sahte paket, birleştirilen başlangıç, birleştirmeden iletilen başlangıç/adayı, bekleyen akış ve tampon baytı sayılarını gösterir. Sayaçlar alan adı veya ziyaret geçmişi içermez; farklı atomik sayaçlar çok kısa süre farklı anları yansıtabilir. Yeni motor başlangıcında sıfırlanırlar.

IPC v2 kullanılır; eski v1 hizmeti ile yeni arayüz birlikte çalışmaz. 0.1 kurulumunuz varsa önce motoru durdurun, arayüzden çıkın, eski hizmeti yönetici PowerShell ile kaldırın; güncel paketteki hizmeti kurup yeni arayüzü açın. Betikler aynı hizmetin üstüne sessiz kurulum yapmaz. Temiz kurulum ayarları sıfırlar. Protokol düzeyinde eski ayar JSON'u yeni alanlar kapalı ve TTL 3 olacak şekilde okunabilir.

Birden çok TLS kaydına bölünmüş ClientHello, IP fragmentleri, IPv4 seçenekleri, IPv6 uzantıları, TCP-AO/MD5, DNS/QUIC/HTTP3 ve pasif DPI RST bastırma kapsam dışındadır. Bu sürüm bir masaüstü alpha geliştirme paketidir. Bu bilgisayarda 0.3 ters sıra/checksum profilinin Discord/Roblox HTTPS başarısı ölçüldü; diğer ağlar ve uygulamaların tamamı için garanti değildir. [Canlı sonuçlar](LIVE-TEST-0.3.md). 0.2 güncellemesi için yeni paketin `update-service.ps1` betiği ayarları korur; arayüz ve hizmet birlikte güncellenmelidir.

## Doğrulama ve CPU mikro ölçümü

Sentetik testler tüm iki-parça sınırlarını, IPv4/IPv6, sıra taşmasını, sıra dışı parçaları, tutarlı/çelişkili örtüşmeleri, zaman aşımını, FIN/RST/SYN, paket/akış/bayt sınırlarını, gönderim hatasını, ayar geçişini ve sahte içerik ayrımını kapsar. Rastgele parça ofseti/içerik testleri panic ve bellek sınırlarını kontrol eder. Resmi WinDivert DLL yardımcıları iki filtreyi derler, bölünmüş ve sahte paketlerin checksum'larını bağımsız hesapla karşılaştırır; sürücü açılmaz.

`cargo bench --locked -p taira-engine --bench stream`: bir ısınma + 31 batch, batch başına 20.000 sentetik başlangıç; sürücü, ağ, sistem çağrıları veya 120 ms bekleme dahil değildir. Aşağıdaki 0.2 ölçümleri yeni ters/checksum profillerinin ölçümü değildir; batch ortalamalarının yüzdelikleridir, tek bağlantı gecikmesi değildir. Aynı yerel Windows 10 / Ryzen 5 7500F / Rust 1.98.1 geliştirme makinesinde tek koşu, CPU affinity sabitlenmedi.

| İş yükü | Girdi paket sayısı | P50 ns/başlangıç | P95 ns/başlangıç |
| --- | ---: | ---: | ---: |
| IPv4 / 512 TLS baytı / varsayılan | 1 | 114,5 | 137,2 |
| IPv6 / 1400 TLS baytı / varsayılan | 1 | 150,9 | 179,3 |
| IPv4 / 512 / TTL | 1 | 147,8 | 197,2 |
| IPv4 / 512 / yeniden birleştirme | 2 | 567,7 | 595,7 |
| IPv6 / 1400 / yeniden birleştirme + TTL | 2 | 1032,5 | 1054,5 |

Tam kayıt için tüm sahte modlarda paket başına ek heap tahsisi **0** olarak test edildi; başlangıç kurulum tahsisleri buna dahil değildir. Parçalı kayıtların saklanması ve sıfırlanması ek tahsis/CPU maliyeti getirir. Bu ölçümler internet hızı, WinDivert kapasitesi veya GoodbyeDPI üstünlüğü göstermez.

