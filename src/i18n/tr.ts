import { turkish } from '../messages';
import type { Text } from './en';

const later =
  'İleride farklı bir ağa geçersen ve DPI aşma çalışmazsa Ayarlar’dan yeniden yapılandırabilirsin.';
const retry = 'Ayarlar’dan yeniden yapılandırabilirsin.';

export const tr: Text = {
  locale: 'tr-TR',
  message: turkish,

  words: {
    preview: 'Önizleme',
    starting: 'Açılıyor',
    stopping: 'Kapanıyor',
    noService: 'Hizmet yok',
    connecting: 'Bağlanıyor',
    error: 'Hata',
    tuning: 'Ayarlanıyor',
    on: 'Açık',
    off: 'Kapalı',
  },
  details: {
    preview: 'Motor denetimi TairaDPI.exe içinde çalışır.',
    moment: 'Birkaç saniye sürer.',
    connecting: 'Yerel hizmet aranıyor.',
    faulted: 'Motor durdu; paket yakalama kapalı.',
    driver: 'Sürücü dosyaları doğrulanamadı.',
    off: 'Açmak için işarete tıkla.',
    measuring: 'Ağın ölçülüyor; en çok 30 sn.',
    trying: (step, steps) => `Yöntem ${step}/${steps} deneniyor.`,
    justStarted: 'Az önce açıldı',
    minutes: (minutes) => `${minutes} dk’dır çalışıyor`,
    hours: (hours, minutes) => `${hours} sa ${minutes} dk’dır çalışıyor`,
  },
  rows: {
    bypass: 'Engel aşma',
    dns: 'DNS koruması',
    method: 'Yöntem',
    running: 'Çalışıyor',
    starting: 'Açılıyor',
    off: 'Kapalı',
    via: (provider) => `${provider} ile`,
    fallback: 'Yedek yolda',
    unprotected: 'Korumasız',
    faulted: 'Başlamadı',
    auto: 'Otomatik',
    manual: 'Elle',
  },
  notices: {
    service: 'TairaDPI’ın çalışması için yerel hizmet gerekir.',
    reinstall: 'Hizmeti yeniden kurman gerekebilir.',
    faulted: 'Motor bir hata bildirdi.',
    dnsFaulted: 'DNS koruması başlatılamadı.',
    dnsUnprotected: (provider) => `${provider} yanıt vermiyor; ağının DNS’i kullanılıyor.`,
    dnsFallback: (provider) => `${provider} şifresiz UDP ile soruluyor.`,
    discord: 'Discord açıksa kapatıp yeniden aç.',
    untuned: 'Yöntem bu ağa göre ayarlanmadı.',
    development: 'Geliştirme görünümü.',
  },
  actions: {
    close: 'Kapat',
    ok: 'Tamam',
    back: 'Geri',
    setup: 'Kurulum rehberi',
    restart: 'Yeniden başlat',
    settings: 'Ayarlar',
    tune: 'Ayarla',
    toggle: 'DPI aşma',
  },

  settings: {
    title: 'Ayarlar',
    locked: 'Yerel hizmet bağlı değil; ayarlar kilitli.',
    startup: 'Başlangıç',
    autoConnect: 'Windows açılınca DPI’ı başlat',
    launchAtLogin: 'Oturum açılınca tepside başlat',
    tray: 'Pencereyi kapatınca TairaDPI tepside çalışmaya devam eder.',
    connection: 'Bağlantı',
    language: 'Dil',
    languageNotSaved: 'Dil kaydedilemedi; bir sonraki açılışta eskisine döner.',
    advanced: 'Gelişmiş',
    manualProfile: 'Elle profil',
    manualOnly: 'Bu alanlar yalnız Elle yönteminde düzenlenir.',
    counters: 'Sayaçlar',
    captured: 'İşlenen aday',
    split: 'Bölünen paket',
    firstSegment: 'İlk segmentte bölünen',
    reassembled: 'Birleştirilen başlangıç',
    fakeSent: 'Gönderilen sahte paket',
    errors: 'Paket hatası',
    pending: 'Bekleyen akış / tampon',
    events: 'Son olaylar',
    noEvents: 'Henüz olay yok.',
    clear: 'Listeyi temizle',
    eventPrivacy: 'IP adresleri, alan adları ve paket içerikleri kaydedilmez.',
    about: 'Hakkında',
    connected: 'Yerel hizmet bağlı.',
    disconnected: 'Yerel hizmet bağlı değil.',
    privacy: [
      'Trafik kaydı, analiz veya hesap yok.',
      'DNS koruması açıkken sorgular seçtiğin sağlayıcıya şifreli gider.',
      'TairaDPI bir VPN değildir; IP adresini gizlemez.',
    ],
  },
  connection: {
    method: 'Yöntem',
    auto: 'Otomatik',
    manual: 'Elle',
    tuneNote:
      'Farklı bir ağda DPI aşma çalışmazsa yeniden yapılandır. Discord, Roblox ve Cloudflare’e kısa test bağlantıları açar; en çok 30 saniye sürer.',
    tune: 'Yeniden yapılandır',
    tuning: 'Yapılandırılıyor',
    dns: 'DNS koruması',
    off: 'Kapalı',
    dnsOff: 'Sorgular ağının DNS’ine gider; zehirli yanıtlar düzeltilmez.',
    dnsOn: 'Açıkken Pi-hole veya NextDNS gibi DNS ayarların atlanır.',
  },
  advanced: {
    splitAt: 'Bölme konumu',
    splitAtChoices: {
      record1: ['TLS başlığı · 1 bayt', 'İlk segmentin ilk baytı ayrı gönderilir.'],
      record2: ['TLS başlığı · 2 bayt (önerilen)', 'İlk segmentin ilk iki baytı ayrı gönderilir.'],
      sni: [
        'SNI ortası',
        'Sunucu adının ortasından böler; ad ilk segmentte değilse 2. bayttan böler.',
      ],
    },
    order: 'Sıra',
    orderChoices: {
      normal: ['Normal sıra', 'Parçalar sırayla gönderilir.'],
      reverse: ['Ters sıra', 'Sonraki parça önce gönderilir.'],
    },
    reassembly: 'TCP yeniden birleştirme',
    reassemblyNote:
      'Parçalı TLS başlangıcı için 120 ms bekleme hedefi. 64 akış / 2 MiB paket tamponu sınırı.',
    reassemblyCost:
      'Bu modda giden TCP/443 veri paketleri motordan geçer; CPU maliyeti artabilir. Tamamlanamayan başlangıçlar ilk segmentten bölünerek iletilir.',
    fakeMode: 'Sahte paket yöntemi',
    fakeModeChoices: {
      off: ['Kapalı', 'Yalnızca gerçek TLS başlangıcını böl. Ek paket gönderilmez.'],
      wrong_sequence: [
        'Sahte paket · sıra numarası',
        'Gerçek başlangıçtan önce, TCP penceresi dışında sıra numarası taşıyan bir örnek ClientHello gönder.',
      ],
      ttl: [
        'Sahte paket · TTL fooling',
        'Sahte pakete düşük TTL / IPv6 hop limit uygula. Ek olarak sıra numarası koruması kullanılır.',
      ],
      wrong_checksum: [
        'Sahte paket · hatalı checksum',
        'Geçerli sıra numarası, kasıtlı hatalı TCP checksum. Uç sistemin sahte veriyi reddetmesine dayanır.',
      ],
      sequence_and_checksum: [
        'Sahte paket · iki yöntem',
        'Önce checksum, ardından sıra numarası yöntemiyle iki ayrı sahte paket gönderir. 1024 paket/sn bütçesi iki paketi de sayar.',
      ],
    },
    ttl: 'Sahte paket TTL değeri',
    ttlNote: 'Gerçek paketlerin TTL değeri değişmez.',
    hops: (value) => `${value} atlama`,
    checksumNote:
      'Checksum modları deneyseldir: yönlendirici checksum’u düzeltirse bağlantı bozulabilir. Sorun halinde sahte paketi kapatın.',
    fakeNote:
      'Sahte içerik sabit bir örnek alan adı kullanır; gerçek SNI kopyalanmaz. Tekrarlanan başlangıçlar 5 saniye boyunca bastırılır; saniyelik bütçe 1024 pakettir. TTL elle seçilir; doğru değer ağ yoluna bağlıdır ve erişim başarısı garanti edilmez. Değişiklikler motor çalışırken hemen uygulanır.',
  },
  setup: {
    title: 'Kurulum',
    intro:
      'Arayüz normal kullanıcı olarak çalışır. Paket motorunun Windows hizmeti olarak kurulması için bir kez yönetici yetkisi gerekir.',
    steps: [
      {
        title: 'Windows paketini çıkart',
        text: 'TairaDPI ZIP paketini kalıcı bir klasöre çıkart. Microsoft WebView2 Runtime gerekir.',
      },
      {
        title: 'Yerel hizmeti kur',
        text: 'Yönetici PowerShell’de, aynı Windows hesabıyla çalıştır. Hizmet kurulur; DPI motoru kapalı kalır.',
        code: 'pwsh -File .\\install-service.ps1',
      },
      {
        title: 'Arayüzden başlat',
        text: 'TairaDPI.exe’yi normal kullanıcı olarak aç ve logoya tıkla.',
      },
    ],
    source:
      'Kaynak koddan kurulum için önce scripts/build.ps1 çalıştır. Ayrıntılar ve kaldırma adımları paketin GETTING-STARTED.txt dosyasında.',
    done: 'Anladım',
  },
  tuned: {
    selected: {
      title: 'Ayarlama tamamlandı',
      lines: ['Bu ağda çalışan yöntem bulundu ve kaydedildi.', later],
    },
    slow: {
      title: 'Ayarlama tamamlandı',
      lines: ['Bu ağda çalışan yöntem yeni bağlantıları biraz geciktirebilir.', later],
    },
    not_blocked: {
      title: 'Ayarlama tamamlandı',
      lines: ['Bu ağda Discord ve Roblox engeli görülmedi.', later],
    },
    not_found: {
      title: 'Çalışan yöntem bulunamadı',
      lines: ['Denenen yöntemler bu ağdaki engeli aşamadı. Önceki yöntem kullanılıyor.', retry],
    },
    unreachable: {
      title: 'Ayarlama yapılamadı',
      lines: [
        'Test sitelerine ulaşılamadı; hiçbir ayar değişmedi.',
        `İnternet bağlantını kontrol et. Sonra ${retry}`,
      ],
    },
    failed: { title: 'Ayarlama tamamlanamadı', lines: ['Hiçbir ayar değişmedi.', retry] },
  },
};
