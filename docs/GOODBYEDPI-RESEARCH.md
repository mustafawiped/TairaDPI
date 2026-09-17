# GoodbyeDPI incelemesi ve TairaDPI 0.3

17 Eylül 2026. İncelenen kaynaklar sabit commitlere bağlandı:

- [ValdikSS/GoodbyeDPI — f593a276](https://github.com/ValdikSS/GoodbyeDPI/tree/f593a276f9ec753889f80208c6a7c5cf455df94a)
- [cagritaskn/GoodbyeDPI-Turkey — 8500f689](https://github.com/cagritaskn/GoodbyeDPI-Turkey/tree/8500f689bf45777b1529b50d76f04665ddd1ffac)
- Turkey dağıtım betikleri: [release-0.2.3rc3-turkey](https://github.com/cagritaskn/GoodbyeDPI-Turkey/releases/tag/release-0.2.3rc3-turkey). ZIP içindeki betikler okundu; GoodbyeDPI EXE çalıştırılmadı. Güncel master kaynakları ile bu eski dağıtımın birebir aynı olduğu varsayılmadı.

## Kaynaktan çıkan farklar

[`goodbyedpi.c`](https://github.com/ValdikSS/GoodbyeDPI/blob/f593a276f9ec753889f80208c6a7c5cf455df94a/src/goodbyedpi.c) içindeki `send_native_fragment`, TCP verisini bölüp ikinci parçanın sıra numarasını ilerletiyor. `--reverse-frag` devam parçasını önce gönderiyor. İncelenen master'ın `-7` profili iki bayttan bölme, ters sıra ve hatalı checksum; `-8` ayrıca hatalı sıra numaralı ayrı sahte paket; `-9` ayrıca QUIC engelleme kullanıyor. Bunlar IP fragmentation değildir.

[`fakepackets.c`](https://github.com/ValdikSS/GoodbyeDPI/blob/f593a276f9ec753889f80208c6a7c5cf455df94a/src/fakepackets.c) sahte TLS içeriğini gerçek başlangıçtan önce gönderiyor. Hatalı checksum, doğru hesaplanmış değeri değiştirerek oluşturuluyor. Birlikte seçilen TTL/checksum/sequence yöntemleri ayrı sahte paketler gönderiyor. Hatalı sıra yönteminde SEQ 10000, ACK 66000 azaltılıyor. Kaynakta büyük sabit ve dinamik TLS şablonları bulunuyor.

Turkey dağıtımındaki ana DNS yönlendirmeli betik `-5 --set-ttl 5` ve Yandex DNS adresleri/1253 portunu kullanıyor. Alternatif betiklerde `-5`, TTL 3 ve `-9` bulunuyor. Bu yüzden yalnızca TTL eklemek, bütün profilleri uygulamak anlamına gelmiyor. DNS yönlendirme, pasif RST bastırma ve QUIC davranışları TCP bölmeden ayrı mekanizmalar.

## Rust uygulamasına alınan davranışlar

| Özellik | TairaDPI 0.3 davranışı |
| --- | --- |
| Ters bölme | İlk TLS kaydını 2 bayttan veya SNI içinden böler; daha yüksek SEQ taşıyan parça önce gönderilir. |
| Yeniden birleştirme + ters sıra | Sınırlı ilk kayıt tamamlandığında özgün segmentler ofsete göre ters sırayla gönderilir; büyük birleşik IP paketi üretilmez. |
| Checksum sahte paketi | Gerçek SEQ/ACK korunur; bağımsız 76 bayt örnek ClientHello taşınır; doğru checksum'un bir biti değiştirilir. Gönderim yolu bunu yeniden düzeltmez. |
| Birleşik seçenek | Checksum ve yanlış sıra numarası iki ayrı sahte paket olarak gönderilir; ikisi de 32 paket/saniye bütçesinden düşer. |
| Sıra ve TTL | Önceki `2^30` SEQ kaydırma korunur; ACK değiştirilmez. TTL modunda ek sıra koruması vardır. GoodbyeDPI ile aynı değildir. |
| Bellek/performans | Tam ClientHello yolunda yeni modlar dahil paket başına ek heap tahsisi yok; tamponlar yeniden kullanılır. Reassembly kapalıyken dar filtre korunur. |
| Gizlilik | Gerçek SNI, TLS random/session ID/key share sahte içeriğe kopyalanmaz. Trafik içeriği diske yazılmaz. |

Yeni yöntemler bağımsız Rust koduyla yazıldı; C kaynakları veya upstream sahte TLS şablonları ürüne kopyalanmadı. TairaDPI tüm GoodbyeDPI seçeneklerinin eşdeğeri değildir. DNS/proxy değişikliği, UDP/QUIC engelleme, otomatik TTL veya pasif RST bastırma bu çalışmada eklenmedi.

Checksum-only seçeneği varsayılan kapalıdır. Uç sistemin hatalı TCP checksum'u reddetmesine dayanır; ara cihaz checksum'u onarırsa bağlantı bozulabilir. Bu cihazdaki doğrulama başka ağlar için garanti değildir.

## Ölçülen sonuç

Bu bilgisayarda ters sıra + checksum ve ters sıra + iki ayrı sahte paket Discord/Roblox HTTPS erişimini sağladı. Ters sıra, sıra numarası ve TTL profilleri tek başına yeterli olmadı. Tek ek paket üreten checksum profili etkin bırakıldı. Ayrıntı: [0.3 canlı raporu](LIVE-TEST-0.3.md).

GoodbyeDPI ile eş koşullu hız/CPU testi yapılmadı. Daha yüksek throughput, daha güçlü genel aşma veya bütün ISS'lerde başarı iddiası yoktur.
