# TairaDPI — constellation interface

17 Eylül 2026. Kullanıcının sağladığı DESIGN.md görsel referans olarak uygulandı; belgedeki Dala metinleri ve pazarlama sayfaları ürüne taşınmadı. Masaüstü işlevleri, gerçek motor durumu ve güvenlik sınırları korunur.

- Saf siyah `#000000` zemin; panel dolgusu, gölge ve dekoratif çerçeve yok.
- Beyaz ana metin; `#9a9a9a` ikincil, `#bdbdbd` açıklama metni.
- `#8052ff` mor ana eylem, `#ffb829` amber durum/açıklama vurgusu.
- Yerel Inter variable: başlıklar 400, büyük açıklamalar 200, küçük kontrol etiketleri 400–600. Büyük başlıklarda sıkı harf aralığı; sayaçlarda tabular numerals.
- Üst gezinme, asimetrik iki sütun, boşlukla ayrılan ayarlar. 1180 × 820 varsayılan ve 780 × 640 minimum masaüstü boyutları hedeflenir. Küçük önizlemelerde tek sütuna geçilir.
- Tek ana başlat/durdur eylemi. Diğer işlemler yalın metin düğmeleri. Motor çalışırken paket profili kilitleri ve tüm hata durumları korunur.

Parçacık görseli TairaDPI için bağımsız olarak üretilmiş 1760 üçgenden oluşur. `scripts/generate-constellation.mjs` yalnızca geliştirme sırasında üç sabit SVG üretir; uygulama üç image öğesi gösterir. Canvas, WebGL, zamanlayıcı veya sürekli kare döngüsü yok. 3D derinlik yalnızca etkileşimle CSS transform üzerinden değişir; sayfa geçişi 320 ms ile sınırlı. Windows azaltılmış hareket tercihi ve oturum hareket anahtarı korunur. Sayaçlar dekoratif bileşeni yeniden render etmez.

Font ve SVG dosyaları uygulamada yereldir; yeni uzaktan kaynak, analitik veya çalışma anı bağımlılığı eklenmedi. Üretim CSP ve hizmet IPC izinleri genişletilmedi. İletişim/hizmet/paket motoru kodu bu tasarım değişikliğinin kapsamında değildir.

Logo kaynağı `public/mark.svg` dosyasıdır. Arayüz bu dosyayı doğrudan kullanır; Windows EXE, pencere ve tepsi simgeleri aynı mor-beyaz işaretten üretilir. Tauri CLI ile yeniden üretim: `node node_modules/@tauri-apps/cli/tauri.js icon public/mark.svg --output .artifacts/generated-icons`. Üretilen dosyaların yalnızca `src-tauri/icons` içindeki mevcut masaüstü karşılıkları projeye kopyalanır. Üçgen yüzeylerinde `#8052ff`, `#a789ff`, `#5431b3`; T harfinde beyaz kullanılır.

17 Eylül 2026 yerel tarayıcı kontrolünde 1180 × 820 ve 780 × 640 boyutlarında yatay taşma görülmedi. Üst menü, ayarlar, etkinlik, gizlilik ve rehber diyaloğu kontrol edildi. Escape diyaloğu kapatıp odağı açan düğmeye döndürdü. Hareket anahtarı kapalıyken parçacık etkileşimi devre dışı kaldı; açıkken derinlik düğmesinin durumu değişti. Yerel font ve üç SVG yüklendi; konsolda hata veya uyarı görülmedi. Bu kontrol native WebView2 piksel doğrulamasının yerine geçmez.

Tekrar kontrol: `npm run test:frontend`, `npm run build`. Yeni WebView paketi için `scripts/build.ps1 -SkipTests` mevcut derleme/paketleme yolunu kullanır; hizmet kurulumu veya yeniden başlatma yapmaz.
