# TairaDPI 0.3 — gerçek Windows testi

17 Eylül 2026, mevcut Windows 10 x64 geliştirme bilgisayarı ve mevcut ağ. Testler kullanıcı onayıyla kurulu LocalSystem hizmeti ve gerçek WinDivert sürücüsü üzerinden yapıldı. Hizmet, ayarlar ve sahip SID'si korunarak güncellendi; kurulu EXE SHA-256 değeri derlenen EXE ile eşleşti.

## Profil karşılaştırması

Her hedefte iki bağımsız curl HTTP/1.1 HEAD isteği, IPv4, normal TLS sertifika doğrulaması. Kontrol hedefi Cloudflare. `35 / 0`, TLS bağlantı hatası ve HTTP yanıtı alınmadığını gösterir; alınan hata connection reset idi.

| Profil | Cloudflare | Discord | Roblox |
| --- | --- | --- | --- |
| Ters sıra / 2 bayt | 200 × 2 | 35 / 0 × 2 | 35 / 0 × 2 |
| Ters sıra / SNI | 200 × 2 | 35 / 0 × 2 | 35 / 0 × 2 |
| Ters sıra + yanlış SEQ | 200 × 2 | 35 / 0 × 2 | 35 / 0 × 2 |
| Ters sıra + yanlış checksum | 200 × 2 | 200 × 2 | 200 × 2 |
| Ters sıra + checksum ve SEQ ayrı paketleri | 200 × 2 | 200 × 2 | 200 × 2 |
| Ters sıra + TTL 3 ve SEQ koruması | 200 × 2 | 35 / 0 × 2 | 35 / 0 × 2 |

## Motor kapalı/açık doğrulaması

İki tur **kapalı → ters sıra/checksum açık** karşılaştırması yapıldı. Her aşamada yeni curl süreci, IPv4, HTTP/1.1 GET, `--noproxy '*'`, 6 saniye bağlantı ve 12 saniye toplam sınır kullanıldı. Sertifika kontrolü kapatılmadı; gövde/başlık/cookie saklanmadı.

| Hedef | Kapalı, her iki tur | Açık, her iki tur |
| --- | --- | --- |
| https://www.cloudflare.com/ | 200 | 200 |
| https://discord.com/ | TLS reset | 200 |
| https://www.roblox.com/ | TLS reset | 200 |
| https://discord.com/api/v10/gateway | TLS reset | 200 |
| https://users.roblox.com/v1/users/1 | TLS reset | 200 |

Ham yerel ölçümler: `.artifacts/live-test/v03/`, GET karşılaştırması `get-confirmation.json`. Bu dosyalarda yalnızca sabit açık test URL'leri, hata/kod ve süreler var. Paket yakalama dosyası veya ziyaret geçmişi üretilmedi. Önceki tanıda sistem DNS ve Cloudflare DoH adresleri eşleşti; doğrulanmış IP ile eski SNI profilinde istekler yine başarısız oldu. Sistem DNS/proxy ayarı değiştirilmedi.

Etkin bırakılan ayarlar: `reverse_tls_split`, `wrong_checksum`, yeniden birleştirme kapalı, `autoConnect=false`. Birleşik sahte mod da çalıştı ancak ek ikinci pakete ihtiyaç görülmedi. Son karşılaştırma anlık görüntüsünde 5 yakalanan/5 bölünen/5 sahte paket, 0 motor hatası, 0 bekleyen akış ve 0 tampon baytı vardı. Bunlar motor sayacı; uygulama başarısının kanıtı yukarıdaki HTTPS yanıtlarıdır.

## Kapsam sınırları ve tekrar

Discord oturum açma, WebSocket oturum sürekliliği, ses/video; Roblox istemcisi, oyun indirme/katılma ve UDP oyun trafiği test edilmedi. IPv6 canlı testi ve diğer ISS'lerde test yapılmadı. Yeniden birleştirme bu başarılı profilde kapalıydı; saha başarısı reassembly başarısı olarak sunulmamalı. GoodbyeDPI çalıştırılmadığından karşılaştırmalı performans üstünlüğü çıkarılamaz.

Yeni sürüm arayüz ve hizmet birlikte kullanılmalıdır. Motor açıkken profil değiştirilemez. Yeniden ölçüm için, proje kökünde:

```powershell
.\scripts\probe-https.ps1 -Label current -IpVersion 4 -Method GET -IncludeApi -Repetitions 2
```

Bu betik yalnızca sabit açık hedefleri test eder; motor ayarlarını değiştirmez. Bir hedef başarısızsa bunu genel internet kesintisi veya kesin DPI kanıtı olarak yorumlamayın.
