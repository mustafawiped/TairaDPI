# TairaDPI 0.4 (Plan 1: bypass çekirdeği) — gerçek Windows testi

## Ortam

- **Tarih ve bilgisayar:** 5 Aralık 2026, Windows 11 Pro x64 (derleme 26300) geliştirme bilgisayarı.
- **Bağlantı:** Kablolu Ethernet, IPv4 ve IPv6, ev yönlendiricisi arkasında.
- **İSS:** DNS yanıtlarını zehirliyor. Örneğin `discord.com` için `195.175.254.2` ve `2a01:358:4014:a00::3` dönüyor. Ayrıca TLS SNI'ye göre DPI uyguluyor.
- **Hizmet ve sürücü:** Testler, kullanıcı onayıyla güncellenen LocalSystem hizmeti ve gerçek WinDivert sürücüsü üzerinden yapıldı.
- **Ayarlar:** Sistem DNS ve proxy ayarları değiştirilmedi.

## Kurulum ve ayar göçü

### Testler

`scripts/test.ps1` temiz geçti:

| Bölüm | Sonuç |
| --- | --- |
| DNS | 66 test, 1 yok sayılan |
| Motor | 45 test, 4 yok sayılan |
| Bellek ayırma | 3 test |
| Protokol | 8 test |
| Hizmet | 21 test |
| Güncelleme betiği | Geçti |
| Arayüz | 19 test ve derleme geçti |

### Güncelleme

- `scripts/build.ps1 -SkipTests` ile derleme yapıldı.
- Kullanıcı yönetici PowerShell 7'de `scripts/update-service.ps1` çalıştırdı. Yönetici olmayan ilk denemede betik yönetici izni istedi ve hiçbir şeyi değiştirmeden durdu.
- Kurulu hizmet EXE'sinin SHA-256 değeri, derlenen EXE ile eşleşti.

### Ayar göçü

0.3'ün v2 ayarları v3'e taşındı:

`{"autoConnect":true,"method":"auto","manual":{"splitAt":"record2","order":"reverse","fakeMode":"ttl","fakeTtl":32,"tcpReassembly":true},"dns":"cloudflare"}`

- Eski profil "Elle" profili olarak korundu.
- Motor, Otomatik yöntemin varsayılan profiliyle çalıştı: TLS başlığı · 2 bayt, normal sıra, sahte paket yok, birleştirme kapalı.
- DNS koruması açıktı ve 162 sorguyu yanıtlamıştı.
- Kayıt defterine geri yazılan değer okunmadı; anahtar yönetici izni ister.

## İlk segment kabul kapısı

### Yapay ClientHello ölçümü

Sabit IP'lere yapay ClientHello gönderildi. Her hedef ve her boyut için iki deneme yapıldı. `OK`, ServerHello geldi demektir. Temel ölçüm, aynı IP'ye SNI'sız gönderilen ClientHello'dur. 104.18.48.115 SNI'sız istekte TLS uyarısı döndürür; bu da geçerli bir gidiş-dönüş süresidir.

| Hedef | 517 B | 1850 B |
| --- | --- | --- |
| www.cloudflare.com (kontrol) | OK 114–118 ms | OK 113–115 ms |
| discord.com | OK 106–111 ms | OK 108–110 ms |
| updates.discord.com | OK 110–114 ms | OK 111 ms |
| gateway.discord.gg | OK 113–114 ms | OK 114–115 ms |
| cdn.discordapp.com | OK 105–110 ms | OK 107–119 ms |
| media.discordapp.net | OK 106–113 ms | OK 106–115 ms |
| dl.discordapp.net | OK 120–129 ms | OK 110–133 ms |
| www.roblox.com | OK 117–122 ms | OK 122–123 ms |
| apis.roblox.com | OK 123 ms | OK 119–123 ms |

- SNI'sız temel ölçümler 106–127 ms arasında.
- Medyanın temel ölçümü aşması en çok +12,5 ms; sınır 150 ms.
- **Sonuç:** Geçti.

### Gerçek istemciler

İki gerçek istemci kullanıldı:
- **curl:** Schannel, `--resolve` ile sabit IP.
- **Başsız Edge:** Büyük, post-kuantum ClientHello gönderir. `--host-resolver-rules` ve `--disable-quic` ile çalıştırıldı.

`404` yanıtı, kök adresin beklenen yanıtıdır; TLS ve HTTP tamamlanmıştır. `x35`, TLS bağlantısının kesildiği anlamına gelir.

| Hedef | Motor kapalı | Otomatik | Elle: 2 bayt, normal sıra |
| --- | --- | --- | --- |
| curl www.cloudflare.com | 200 | 200 | 200 |
| curl discord.com | x35 | 200 | 200 |
| curl updates.discord.com | x35 | 404 | 404 |
| curl gateway.discord.gg | x35 | 404 | 404 |
| curl www.roblox.com | x35 | 200 | 200 |
| Edge discord.com | boş sayfa | açıldı, 3,2 sn | açıldı, 2,4 sn |
| Edge www.roblox.com | boş sayfa | açıldı, 3,3 sn | açıldı, 3,1 sn |

Motor açıkken:
- Hata sayısı 0, sahte paket 0.
- İlk segmentte bölünen akış sayısı 117 ve 102.
- DNS koruması 182 ve 165 sorguyu yanıtladı; geçirilen sorgu yok.

**0.3 ile karşılaştırma:** 0.3'te sahte paketsiz bölme profilleri bu ağda başarısız olmuştu. Yalnız yanlış checksum'lı sahte paket içeren profiller geçmişti. 0.4'ün ilk segment yolu ise sahte paket olmadan geçti.

## DNS

Sorgular sistem DNS'iyle yapıldı:
- IPv4 sunucuları 1.1.1.1 ve 1.0.0.1. Bu sunuculara giden düz UDP sorguları İSS tarafından zehirleniyor.
- IPv6 sunucusu yönlendirici.

| Sorgu | Yanıt | Süre |
| --- | --- | --- |
| discord.com A | 162.159.x (5 adres) | 72 ms |
| discord.com AAAA | yok (doğru) | 56 ms |
| www.roblox.com A | 128.116.31.3 | 56 ms |
| clientsettings.roblox.com A | 128.116.31.3 | 54 ms |
| gateway.discord.gg A | 162.159.x (5 adres) | 53 ms |
| updates.discord.com A | 162.159.x (5 adres) | 56 ms |
| dl.discordapp.net A | 104.18.x (2 adres) | 54 ms |

- `195.175.254.2` ve `2a01:358:4014:a00::3` hiç görülmedi.
- Süreler, DoH'un tek gidiş-dönüş süresine uyuyor. 1–2 saniyelik yeniden deneme görülmedi; Windows enjekte edilen yanıtları kabul ediyor.
- HTTPS yanıtları: `https://discord.com/api/v9/gateway` 200, `https://www.roblox.com/` 200, `https://clientsettings.roblox.com/v2/client-version/WindowsPlayer` 200.
- Sayaçlar: 20 yanıt, 0 yedek yol, 0 geçirilen sorgu.

## Discord

### Güncelleyici

Discord güncelleyicisi x86'dan x64'e geçişi daha önce üç kez denemiş ve başaramamıştı; günlükte "Prior transition failed state: true, count: 3" yazıyordu. Kullanıcının gördüğü "Update failed" ekranının nedeni buydu.

Hizmet güncellendikten yaklaşık 40 saniye sonra:
- Güncelleyici `updates.discord.com` adresinden bildirimi aldı.
- Yeni masaüstü sürümünü indirip kurdu.
- 9 saniyede "Update to latest complete" yazdı.
- Discord yeni sürümle kendiliğinden yeniden açıldı.

Güncelleyici günlüğünde `CERT_E_` veya `WSAETIMEDOUT` satırı yok.

### Kullanıcı doğrulaması

Kullanıcı şunları doğruladı:
- Giriş yapılıyor.
- Sunucu listesi yükleniyor.
- Ses kanalı bağlanıyor.

## Roblox

- Roblox istemcisi bu bilgisayarda kurulu değil. Başlatıcının sürüm bilgisini aldığı `clientsettings.roblox.com` adresi 200 döndü.
- `www.roblox.com` curl ve Edge ile açıldı.
- Oyun ve oyuna katılma test edilmedi; kapsam dışı.

## Engellenmeyen siteler

Başsız Edge, sistem DNS'iyle ve adres sabitlemeden çalıştırıldı:

| Site | Süre |
| --- | --- |
| www.wikipedia.org | 1,3 sn |
| www.cloudflare.com | 1,9 sn |
| discord.com | 2,8 sn |
| www.roblox.com | 2,9 sn |

## Geri dönüş

| Durum | discord.com A | discord.com AAAA |
| --- | --- | --- |
| Motor durdurulunca | `195.175.254.2`, TTL 414 sn | `2a01:358:4014:a00::3`, TTL 453 sn |
| Motor yeniden başlatılınca | 162.159.x, hemen | — |

- Durdurmada önbellek temizlendi ve sistem eski, zehirli davranışına döndü.
- Başlatmada koruma önbelleği temizledi; doğru yanıtlar hemen geldi.
- Ayarlar ve çalışma durumu korundu.

Zehirli yanıtın 7 dakikayı aşan ömrü, korumasız geçen bir süre sonunda önbelleğin neden temizlenmesi gerektiğini gösteriyor. Hizmet bunu artık kendisi yapıyor:
- Korumasız geçen son sorgudan en az 2 saniye sonra, ilk sağlayıcı yanıtı geldiğinde önbelleği temizler.
- Bu temizlik en çok 30 saniyede bir yapılır.

Bu davranış birim testleriyle doğrulandı. Canlı WAN kesintisi denenmedi.

## Bilinen sınırlar

- **TCP/53:** Ele alınmıyor. TC=1 yanıtından sonra TCP'ye geçen sorgular korunmaz.
- **Yerel DNS ayarları:** DNS koruması açıkken Pi-hole veya NextDNS gibi yerel DNS ayarları atlanır.
- **QUIC (UDP/443):** Plan 2'de ele alınacak.
- **PPPoE:** Bilgisayarın kendisinin çevirdiği PPPoE bağlantısı tünel sayılır. Bu bağlantıda DNS korunmaz, ama arayüz korumayı açık gösterir. Bu bilgisayar yönlendirici arkasında olduğu için etkilenmedi.
- **VPN tanıma:** Arayüz türüne ve bağdaştırıcı açıklamasına bakar. Listede olmayan bir VPN bağdaştırıcısında sorgular seçilen sağlayıcıya gider.
- **İlk durum:** DNS koruması, ilk yanıt gelmeden de "açık" görünür. Bu testte kanıt olarak yanıt sayacının artışı kullanıldı.
- **DoH anahtar değişimi:** Klasik yöntem kullanılıyor (rustls, ring sağlayıcısı). Post-kuantum anahtar değişimi yok.
- **Kapsam:** Test yalnız bu İSS'de ve bu bilgisayarda yapıldı.

## Tekrar

Proje kökünde, motor çalışırken:

```powershell
Resolve-DnsName discord.com -Type A -DnsOnly
Resolve-DnsName www.roblox.com -Type A -DnsOnly
curl.exe -s -o NUL -w "%{http_code}" https://discord.com/api/v9/gateway
curl.exe -s -o NUL -w "%{http_code}" https://clientsettings.roblox.com/v2/client-version/WindowsPlayer
```

ClientHello ölçüm aracı ve gerçek istemci betiği oturuma özel test araçlarıdır; depoda yer almazlar. Bu belgede bilgisayarın IP veya MAC adresleri, hesap adları ve kullanıcı yolları yer almaz.
