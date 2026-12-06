# TairaDPI motor ölçümü ve sınırları

Bu belge paket ayrıştırma ve bölme motorunun tekrarlanabilir mikro ölçümünü açıklar. Sonuçlar **internet hızı, gerçek WinDivert kapasitesi, DPI aşma başarı oranı veya GoodbyeDPI karşılaştırması değildir**. Henüz iki ürünün aynı ağda karşılaştırıldığı bir test yapılmadı.

0.2 akış işlemcisi ve yeni mikro ölçümü: [ADVANCED-ENGINE.md](ADVANCED-ENGINE.md). Aşağıdaki tablo 0.1 paket bölme yordamının tarihsel ölçümüdür; güncel tam işlemci performansı olarak kullanılmamalıdır.

## Tasarım

- Varsayılan WinDivert filtresi yalnızca giden TCP/443 üzerinde TLS ClientHello başlangıcına benzeyen paketleri kullanıcı alanına alır. Normal TLS uygulama verisi filtre dışında kalır; ilgisiz verinin aynı bayt desenini taşıması aday olarak yakalanmasına yol açabilir.
- Bir alım tamponu ve iki çıktı tamponu başta ayrılır: her biri en fazla 65.575 bayt, toplam yaklaşık 192 KiB paket depolaması. 0.2 ayrıca yaklaşık 16 KiB birleştirme çalışma alanı, sahte paket tamponu, metadata ve mod açıkken en fazla 2 MiB saklanan paket baytı kullanır. İşçi tek iş parçacığı kullanır. Bu değerler tüm süreç belleğini kapsamaz.
- SNI metne dönüştürülmez; ayrıştırıcı yalnızca bölme ofseti üretir. Alan adı, IP adresi ve paket içeriği günlük veya geçmiş olarak tutulmaz. Ham paket baytları yeniden kullanılan tamponlarda geçici olarak bulunur.
- Çıktı kapasiteleri önceden ayrıldığında bölme yolunda ek heap tahsisi yoktur. İşçi biterken `zeroize` tamponların tüm kapasitesini temizler. İşletim sistemi sayfalaması, zorla süreç sonlandırma veya sistem çökmesi için tam bellek gizliliği garantisi verilmez.
- TCP sıra numarası, FIN/PSH/CWR bayrakları, IPv4 uzunluğu/kimliği ve IPv4/TCP sağlama toplamları yeniden hesaplanır. Sağlama toplamı döngüsü tam 16 bit çiftler üzerinde çalışır; tek kalan bayt ayrı işlenir. WinDivert gönderiminde aynı sağlama toplamı ikinci kez hesaplanmaz.
- Çekirdek kuyruğu 2.048 paket, 4 MiB ve 512 ms ile sınırlandırılır. Durdurmada yeni yakalama kapanır ve bekleyen paketler değiştirilmeden geri verilir. İşlem hatasında yakalama kapatılır; hatasız bağlantı devamı garantisi yoktur. Başarısız sürücü I/O'sunun çekirdek düzeyinde takılıp kalması sahada henüz denenmedi.
- Arayüz görünürken durumu 2,5 saniyede bir sorar. Sorgular çakışmaz; pencere gizliyken sorgu yapılmaz.
- DLL ve sürücü SHA-256 değerleri doğrulanır. Doğrulanan dosyalar DLL ömrü boyunca yazma/silme/yeniden adlandırmaya kapalı paylaşım kipinde açık tutulur; son dosya bileşenindeki reparse point reddedilir. Üst dizin güvenliği kurulumun Windows ACL korumasına dayanır.

TLS üst sınırı ve ClientHello yapısı [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446.html#section-5.1), alım/gönderim ve kuyruk davranışı [WinDivert 2.2 belgesi](https://reqrypt.org/windivert-doc.html) ile karşılaştırıldı.

## Tekrarlama

Depo kökünde PowerShell:

```powershell
. ./scripts/toolchain.ps1
cargo test -p taira-engine
cargo test -p taira-engine -- --ignored
cargo bench -p taira-engine --bench packet
```

İkinci komut grubu doğrulanmış `vendor/windivert` dosyalarını gerektirir. DLL'nin filtre derleme ve sağlama toplamı yardımcılarını çağırır, dosya kilitlerini sınar; **`WinDivertOpen` çağırmaz, sürücü kurmaz, canlı paket yakalamaz**. Mikro ölçüm de sürücü yüklemez.

`tests/support/mod.rs` sentetik ClientHello oluşturur: GREASE, SNI, supported groups, imza algoritmaları, ALPN, supported versions, X25519 key share ve padding uzantıları vardır. `benchmark.example.org` ve dokümantasyon için ayrılan IP adresleri kullanılır. Gerçek trafik kaydı içermez. Kaynak paketin sağlama toplamları kasıtlı olarak boş bırakılmıştır; bu ölçüm girdi doğrulaması değil, çıktı sağlama toplamının hesaplanmasını içerir.

Her vaka 100 ms ısınma, ardından 31 zamanlı batch çalıştırır. Batch boyutu ısınmada belirlenir; `black_box` girdilerin ve çıktıların atılmasını engeller. P50/P95, **batch ortalamalarının** yüzdelikleridir; tek paket gecikmesi yüzdelikleri değildir. İki çıktı kopyası, ayrıştırma ve sağlama toplamı hesapları ölçüme dahildir. Sayaçlar, sürücü, sistem çağrıları, ağ kartı ve masaüstü arayüzü dahil değildir.

## Yerel sonuç — 17 Eylül 2026

AMD Ryzen 5 7500F, Windows 10 build 19045, Rust 1.98.1, x86_64 MSVC, Cargo bench optimize derlemesi, thin LTO ve tek codegen unit. CPU affinity veya güç kipi sabitlenmedi; paylaşılan geliştirme makinesinde tek koşu. Güven aralığı veya farklı donanım genellemesi yoktur.

| Paket | TLS yükü | Strateji | Girdi baytı | P50 ns/paket | P95 ns/paket | CPU içinde milyon paket/sn |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| IPv4 | 512 | SNI | 552 | 89,7 | 100,7 | 11,15 |
| IPv4 | 512 | Kayıt başlangıcı | 552 | 87,3 | 100,6 | 11,45 |
| IPv4 | 1.400 | SNI | 1.440 | 150,6 | 176,4 | 6,64 |
| IPv4 | 1.400 | Kayıt başlangıcı | 1.440 | 164,3 | 259,1 | 6,08 |
| IPv6 | 512 | SNI | 572 | 80,2 | 105,7 | 12,46 |
| IPv6 | 512 | Kayıt başlangıcı | 572 | 89,2 | 97,4 | 11,21 |
| IPv6 | 1.400 | SNI | 1.460 | 133,2 | 157,5 | 7,51 |
| IPv6 | 1.400 | Kayıt başlangıcı | 1.460 | 148,5 | 165,7 | 6,73 |

Reddedilen uygulama verisi ve eksik IP paketi vakaları sırasıyla 4,8 ve 3,8 ns P50 batch ortalaması verdi; bu vakalar baytların tamamını okumadığı için bunlardan bant genişliği sonucu çıkarılmaz. Benchmark çıktısındaki `input_MiB_per_second` sadece işlenen giriş uzunluğunun matematiksel oranıdır, ağ bant genişliği değildir.

## Doğrulama

- IPv4/IPv6, iki strateji, yeniden birleştirmenin özgün veriye eşitliği, sıra numarası taşması, TCP bayrakları ve sağlama toplamları.
- Tüm kesilme noktaları, bozuk iç uzunluklar, 16 KiB TLS plaintext sınırı, boş/tekrarlı SNI ve desteklenmeyen TCP seçenekleri.
- Rastgele 0–70.000 bayt girdilerde panic olmaması ve değiştirilen ClientHello girdilerinde sınırların korunması için property testleri.
- Maksimum paket uzunluğu ve tek/çift kuyruk uzunluklarında vektörleştirilebilir sağlama toplamı döngüsünün bağımsız skaler toplamla uyuşması.
- 8.000 geçerli/geçersiz ayrıştırma çağrısını kapsayan thread-local allocator sayacı: **0 heap tahsisi**.
- Gerçek, hash ile sabitlenmiş WinDivert DLL'sinin filtreyi kabul etmesi ve üretilen IPv4/IPv6 sağlama toplamlarıyla uyuşması.
- Değiştirilmiş DLL reddi; DLL/sürücü kilitlerinin yükleme boyunca yazma ve silmeyi engellemesi, unload sonrasında serbest kalması.

## Kapsam dışında kalanlar

0.2, ilk TLS kaydı için isteğe bağlı sınırlı TCP yeniden birleştirmesi yapar. Birden çok TLS kaydına yayılan/çok büyük ClientHello, IPv4 seçenekleri, IPv6 uzantıları ve TCP-AO/MD5 taşıyan paketler değiştirilmeden geçer. Yeni modun TCP/443 veri paketlerini de yakalaması ek sürücü maliyeti getirir; buradaki eski CPU tablosu bunu ölçmez. QUIC/UDP, DNS engeli, IP tabanlı engel ve ECH içindeki gerçek alan adının işlenmesi desteklenmez. `TlsRecordSplit` adı, TLS kaydının başlangıcından TCP segmentine bölmeyi ifade eder; TLS kayıt baytları yeniden yazılmaz.

Bir sonraki performans kararı kontrollü test ağında WinDivert alım/gönderim gecikmesi, bağlantı başarı oranı, CPU/bellek kullanımı, durdurma sırasında paket kaybı ve aynı koşullardaki GoodbyeDPI ölçümüyle verilmelidir. Bu veriler olmadan “kat kat hızlı” ya da “her engeli aşar” iddiası doğru olmaz.
