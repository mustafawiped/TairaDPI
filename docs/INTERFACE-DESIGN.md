# TairaDPI — kompakt arayüz

5 Aralık 2026. Arayüz 360 × 600'lük tek bir ekrana indirildi. Tasarım kararları ve gerekçeleri [spesifikasyonda](superpowers/specs/2026-12-05-tairadpi-0.4-compact-ui-design.md) yazılıdır. Masaüstü işlevleri, gerçek motor durumu ve güvenlik sınırları korunur.

## Pencere ve renkler

- Pencerenin iç boyutu 360 × 600'dür. Pencere yeniden boyutlandırılamaz ve büyütülemez. Windows'un koyu başlık çubuğu kullanılır.
- Zemin saf siyah `#000000`. Metin `#ffffff`, ikincil metin `#9a9a9a`. Çizgiler `#1e1e1e`, güçlü çizgiler `#333333`.
- Mor `#8052ff` yalnız "açık" ve "seçili" durumları içindir. `#a789ff` açık mor ve odak halkasıdır, `#5431b3` koyu mordur. Amber `#ffb829` sorunları gösterir; uyarı metni `#ffd27a`, uyarı zemini `rgba(255,184,41,.12)`.
- Yerel Inter variable yazı tipi. Durum sözcüğü 54 px, ağırlık 200; gövde 14 px. Süre tabular rakamlarla yazılır.
- Kart, gölge ve degrade yoktur. Köşe yarıçapı 8 px, ayırıcılar 1 px çizgidir.

## Ana ekran

Ortada 148 px'lik logo düğmesi vardır. Düğme "DPI aşma" adlı bir anahtardır. Açıkken mor olur ve yüzleri 300 ms'de ayrılır. Açılırken ya da kapanırken soluk mordur; sorun varsa T harfi amber olur; kapalıyken gridir. Düğme, çift tıklamanın ikinci tıklamasını ve basılı tutulan Enter tuşunun tekrarlarını yok sayar.

Düğmenin altında durum sözcüğü ve tek satırlık ayrıntı bulunur. Sonra üç satırlık durum listesi gelir: Engel aşma, DNS koruması, Yöntem. En altta en çok bir uyarı ve o uyarının en çok bir eylemi görünür. Sağ üstteki dişli Ayarlar'ı açar.

## Ayarlar ve kurulum rehberi

- Ayarlar aynı pencerede, sağdan 240 ms'de kayarak açılır. Odak "Geri" düğmesine geçer.
- Sayfa kendi içinde kayar; "Geri" düğmesi ve başlık kayarken üstte kalır.
- Kaydetme başarısız olursa hata, sayfa nereye kaydırılmış olursa olsun başlığın hemen altında görünür.
- "Kurulum" rehberi Ayarlar'ın üzerinde açılabilir. En üstteki sayfanın altındaki katmanlar etkisizdir.
- Escape yalnız en üstteki sayfayı kapatır; odak sayfa gövdesine düşmüş olsa bile. Odak sayfayı açan denetime döner; o denetim artık yoksa (örneğin uyarısı kalktıysa) dişliye döner.

## Hareket ve erişilebilirlik

- Hareket yalnız kullanıcı eylemine ya da durum değişikliğine yanıt verir: logoda 300 ms, sayfa açılışında 240 ms. Windows'ta animasyonlar kapalıysa (`prefers-reduced-motion`) bütün animasyon ve geçişler kapanır.
- Arayüz tümüyle klavyeyle kullanılabilir. Odak halkası her zaman görünür: `#a789ff`, 2 px.
- Metin kontrastı en az 4.5:1'dir. Devre dışı denetimler de bu sınırın üstünde kalır: `#9a9a9a` metin, `#333` nötr durumlar, saydamlık yok.

## Kaynaklar ve kapsam

Font ve SVG dosyaları uygulamada yereldir; yeni uzaktan kaynak, analitik veya çalışma anı bağımlılığı eklenmedi. Üretim CSP ve hizmet IPC izinleri genişletilmedi. İletişim/hizmet/paket motoru kodu bu tasarım değişikliğinin kapsamında değildir.

Logo kaynağı `public/mark.svg` dosyasıdır. Logo düğmesi bu dosyadaki dört yolu satır içi SVG olarak çizer; sekme simgesi dosyayı doğrudan kullanır. Windows EXE, pencere ve tepsi simgeleri aynı mor-beyaz işaretten üretilir. Tauri CLI ile yeniden üretim: `node node_modules/@tauri-apps/cli/tauri.js icon public/mark.svg --output .artifacts/generated-icons`. Üretilen dosyaların yalnızca `src-tauri/icons` içindeki mevcut masaüstü karşılıkları projeye kopyalanır. Üçgen yüzeylerinde `#8052ff`, `#a789ff`, `#5431b3`; T harfinde beyaz kullanılır.

## Görsel kontrol

5 Aralık 2026'da Vite geliştirme sunucusuna karşı bir Chromium tarayıcı bölmesinde kontrol yapıldı.

- 360 × 600: her ana ekran durumu kaydırmadan ve yatay taşma olmadan sığdı. Kontrol edilenler: Bağlanıyor, Kapalı, Açılıyor, Açık ("1 sa 24 dk'dır çalışıyor" dahil), Kapanıyor, Hizmet yok (iki satırlık hata), Sürücü dosyaları doğrulanamadı, Hata, DNS yedeği, başarısız komut ve Önizleme.
- Ayarlar odak "Geri" düğmesindeyken açıldı; Gelişmiş ve Hakkında bölümleri açıldı. Kurulum Ayarlar'ın üzerinde açıldı. Escape en üstteki sayfayı kapattı; odak önce "Kurulum rehberi" düğmesine, sonra dişliye döndü ve odak halkası göründü. Ana ekranda Tab sırası: dişli, logo düğmesi, uyarı eylemi.
- 288 × 480 (Windows'ta %125 metin boyutunun karşılığı): ana ekranda ve iki bölümü açık Ayarlar'da yatay taşma yok. Dikey kaydırma uyarıya ulaştırır.
- Azaltılmış hareket kuralı var. Sayfa 240 ms'de kaydı, logo 300 ms'de geçti. Konsolda hata veya uyarı görülmedi.

Bu kontrol native WebView2 doğrulamasının yerine geçmez.

Tekrar kontrol: `npm run test:frontend`, `npm run build`. Yeni WebView paketi için `scripts/build.ps1 -SkipTests` mevcut derleme/paketleme yolunu kullanır; hizmet kurulumu veya yeniden başlatma yapmaz.
