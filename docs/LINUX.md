# Linux'ta TairaDPI

Linux desteği Windows sürümüyle aynı motoru, aynı DNS korumasını ve aynı arayüzü kullanır. Yalnızca paket yakalama ve hizmet katmanı Linux'a özgüdür. Durum: **önizleme**. Hazır Linux paketi henüz yayınlanmıyor; kaynaktan derleyin.

## Nasıl çalışır

| | Windows | Linux |
| --- | --- | --- |
| Paket yakalama | WinDivert sürücüsü | Çekirdeğin NFQUEUE kuyruğu (`nfnetlink_queue`) |
| Kurallar | WinDivert filtresi | nftables tablosu; yoksa ya da kuyruk desteği yoksa iptables/ip6tables `mangle` zinciri |
| Paket gönderme | WinDivert | Ham soket (`IPPROTO_RAW`), paketin çıktığı arayüze bağlı |
| Hizmet | Windows hizmeti (LocalSystem) | systemd hizmeti (root, sınırlı yetki) |
| Arayüz ↔ hizmet | Adlandırılmış kanal | `/run/tairadpi/control.sock` Unix soketi |
| Ayarlar | Kayıt defteri | `/etc/tairadpi/settings.json` |

- Kurallar yalnızca giden TLS ClientHello paketlerini (yeniden birleştirme açıkken her HTTPS bağlantısının ilk 64 KB'ını) ve DNS koruması açıkken giden UDP/53 sorgularını kuyruğa gönderir. Diğer trafik kuyruğa hiç girmez.
- Bütün kurallar `bypass` ile kurulur: hizmet çökerse ya da öldürülürse trafik kesilmez, işlenmeden geçer. Hizmet bir sonraki açılışta kalan kuralları temizler.
- Motorun gönderdiği paketler işaretlenir (`0x10000000` fwmark biti) ve kurallar bu işareti taşıyan paketi yeniden yakalamaz. `lo` arayüzü ve parçalanmış paketler hiç yakalanmaz.
- systemd-resolved kullanan sistemlerde uygulamalar 127.0.0.53'e sorar; koruma, resolved'un dışarı gönderdiği UDP/53 sorgularını yakalar. Yanıt verilince önbellek `resolvectl flush-caches` ile temizlenir.
- VPN/tünel arayüzleri (WireGuard, tun/tap, PPP) DNS korumasının dışında kalır; PPPoE ise normal internet bağlantısı sayılır.

## Gereksinimler

- x86_64 Linux ve systemd (aarch64 için derleme beklenir ama denenmedi)
- nftables (`nft`) ya da iptables/ip6tables; çekirdekte NFQUEUE (`nfnetlink_queue`, iptables için `xt_NFQUEUE`, nftables için `nft_queue`). Çoğu dağıtım çekirdeğinde modül olarak vardır ve gerektiğinde yüklenir.
- Arayüz için WebKitGTK 4.1 (Ubuntu 22.04+, Debian 12+, Fedora 37+). Sistem tepsisi için AppIndicator desteği; GNOME'da bir tepsi eklentisi gerekir. Tepsi yoksa pencere kapatılınca uygulama arka planda kalır; menüden yeniden açmak pencereyi geri getirir.

## Derleme

Ubuntu/Debian derleme paketleri:

```sh
sudo apt install build-essential curl libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev
```

Fedora: `webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel`. Rust (rustup, 1.98+) ve Node.js 22.12+ gerekir. Proje klasöründe normal kullanıcıyla:

```sh
npm ci
scripts/linux/build.sh
```

Çıktı `.artifacts/linux-release/` klasörü ve `.artifacts/TairaDPI-<sürüm>-linux-<mimari>.tar.gz` arşividir. `--skip-tests` testleri atlar.

## Kurulum, güncelleme, kaldırma

Paket (ya da `.artifacts/linux-release`) klasöründe, arayüzü kullanacağınız hesapla:

```sh
sudo ./install.sh            # başka hesap için: sudo ./install.sh --owner KULLANICI
```

Kurulum şunları yapar:

- `/usr/local/lib/tairadpi/taira-service` (root'a ait, 0755), `/usr/local/bin/tairadpi`, menü kaydı ve simge
- `/etc/systemd/system/tairadpi.service`; hizmet açılışta başlar, **DPI motoru kapalı kalır**
- Kontrol soketi yalnızca root'a ve kurulumda belirtilen kullanıcıya açıktır (dosya izni 0600 + her bağlantıda `SO_PEERCRED` denetimi). Arayüz de soketin root'a ait bir süreç tarafından sunulduğunu doğrular.

Arayüzü normal kullanıcıyla açın (`tairadpi` ya da uygulama menüsü). Arayüz root olarak açılmayı reddeder. Güncellemek için yeni paketten yine `sudo ./install.sh` çalıştırın; ayarlar korunur. Kaldırmak için `sudo ./uninstall.sh`: hizmeti durdurur (kurallar kalkar), kurulan dosyaları ve ayarları siler. Arayüzün oturum başlangıcı kaydı `~/.config/autostart/TairaDPI.desktop` dosyasıdır; Ayarlar'dan kapatın ya da dosyayı silin.

Durum ve günlük: `systemctl status tairadpi`, `journalctl -u tairadpi`. Kuralları görmek için `sudo nft list table inet tairadpi_engine` ya da `sudo iptables -t mangle -S TAIRADPI_ENGINE`.

## Hizmetin yetkileri

Hizmet root olarak çalışır ama systemd ile sınırlanır: yalnızca `CAP_NET_ADMIN` (kurallar, NFQUEUE), `CAP_NET_RAW` (ham soket), `CAP_CHOWN`/`CAP_FOWNER`/`CAP_DAC_OVERRIDE` (soketi sahibine vermek, ayar dosyası) kalır; `NoNewPrivileges`, `ProtectSystem=full` (yalnızca `/etc/tairadpi` yazılabilir), `ProtectHome`, `PrivateTmp` açıktır. Kural araçları yalnızca root'a ait, başkasının yazamadığı `/usr/sbin`, `/sbin`, `/usr/bin`, `/bin` yollarından, temizlenmiş ortamla çalıştırılır.

## Test

```sh
scripts/linux/test.sh                 # biçim, clippy, Rust ve arayüz testleri, arayüz derlemesi
sudo scripts/linux/netns-test.sh      # uçtan uca: iki özel ağ ad alanında gerçek trafik
```

`netns-test.sh` ana sistemi değiştirmez: kurallar istemci ad alanında, hizmetin soketi ve ayarları geçici bağlamalarda kalır. Yalan söyleyen bir "ISS" çözücüsü ve yerel bir HTTPS sunucusu kurar, sonra şunları denetler: HTTPS motorla çalışıyor ve ClientHello bölünüyor, ters sıra + sahte paketler gidiyor, DNS koruması doğru adresi veriyor ve ISS çözücüsüne giden sorgu engelleniyor, sokete yalnızca root ve sahip bağlanabiliyor, ayarlar kaydediliyor, durdurma/SIGTERM sonrası kural kalmıyor, `kill -9` sonrası trafik kesilmiyor ve yeniden açılışta eski kurallar temizleniyor, ikinci hizmet reddediliyor.

### Doğrulananlar ve doğrulanmayanlar

Geliştirme sırasında Ubuntu 24.04.5, çekirdek 6.18, iptables 1.8.10 (nf_tables) üzerinde doğrulandı:

- Yukarıdaki uçtan uca testin tamamı, iptables kural yoluyla; hizmet systemd biriminin yetki sınırıyla (`setpriv` ile aynı yetki kümesi) çalıştırıldığında da
- Kablodaki paketler `tcpdump` ile: bölünmüş ClientHello, ters sıra, yanlış sıra numaralı / yanlış sağlama toplamlı / düşük TTL'li sahte paketler, yeniden birleştirme
- DNS koruması `IP_UNICAST_IF` ve `SO_BINDTODEVICE` kullanan soketlerle ve gelen trafiği kapatan (ufw benzeri) bir güvenlik duvarıyla
- Arayüz Xvfb altında: hizmete bağlanıyor, motoru başlatıyor, ayarları ve oturum başlangıcını kaydediyor, Linux kurulum metinlerini gösteriyor; root olarak açılmayı reddediyor

Doğrulanamayanlar:

- **IPv6 uçtan uca:** test makinesi IPv6 kapalı açıldı. IPv6 kuralları ve kod yolu birim testli ama gerçek trafikle denenmedi.
- **nftables `queue` yolu:** test çekirdeğinde `nft_queue` yoktu; nft kural metni birim testli, hizmet iptables yoluna geçti.
- **Gerçek bir ISS'nin DPI'ı ve DoH:** test ağında internet yoktu; DNS koruması UDP yedeğiyle (1.1.1.1) denendi.
- **Gerçek systemd altında kurulum:** test ortamında systemd PID 1 değildi. Birim dosyası `systemd-analyze verify` ile denetlendi. `install.sh` (ilk kurulum, güncelleme, hatalı sahip) ve `uninstall.sh`, birimin komutunu aynı yetki sınırıyla çalıştıran sahte bir `systemctl` ile denendi; gerçek bir systemd sisteminde denenmedi.
- Wayland oturumu, GNOME/KDE tepsisi, Fedora/Arch gibi diğer dağıtımlar.

## Bilinen sınırlar

Windows'takilerle aynı: QUIC/HTTP3 ve düz HTTP işlenmez, DNS koruması TCP/53'ü kapsamaz, alan adı seçimi yoktur. Linux'a özgü olarak: sistem DNS-over-TLS (853) kullanıyorsa DNS koruması devreye girmez; uygulamalar kendi DoH'unu kullanıyorsa (ör. Firefox) koruma o sorguları görmez.
