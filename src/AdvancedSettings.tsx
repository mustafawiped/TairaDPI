import { type Profile } from './bridge';
import { Icon } from './Icons';

export function AdvancedSettings({
  profile,
  disabled,
  onChange,
}: {
  profile: Profile | null;
  disabled: boolean;
  onChange: (profile: Profile) => void;
}) {
  const locked = disabled || !profile;
  return (
    <section className="content-panel">
      <div className="section-heading">
        <div>
          <span className="eyebrow">03 / GELİŞMİŞ MOTOR</span>
          <h2>Elle profil</h2>
        </div>
        <Icon name="code" />
      </div>
      <p className="fine-print">Bu ayarlar yalnızca Elle yönteminde kullanılır.</p>
      <fieldset disabled={locked}>
        <legend className="sr-only">Bölme konumu</legend>
        {(
          [
            ['record1', 'TLS başlığı · 1 bayt', 'İlk segmentin ilk baytı ayrı gönderilir.'],
            ['record2', 'TLS başlığı · 2 bayt', 'İlk segmentin ilk iki baytı ayrı gönderilir.'],
            [
              'sni',
              'SNI ortası',
              'Sunucu adının ortasından böler; ad ilk segmentte değilse 2. bayttan böler.',
            ],
          ] as const
        ).map(([value, title, description]) => (
          <label className="profile-option" key={value}>
            <input
              type="radio"
              name="splitAt"
              checked={(profile?.splitAt ?? 'record2') === value}
              onChange={() => !locked && profile && onChange({ ...profile, splitAt: value })}
            />
            <span>
              <strong>
                {title}
                {value === 'record2' && <span className="recommended">ÖNERİLEN</span>}
              </strong>
              <small>{description}</small>
            </span>
          </label>
        ))}
      </fieldset>
      <fieldset disabled={locked}>
        <legend className="sr-only">Sıra</legend>
        {(
          [
            ['normal', 'Normal sıra', 'Parçalar sırayla gönderilir.'],
            ['reverse', 'Ters sıra', 'Sonraki parça önce gönderilir.'],
          ] as const
        ).map(([value, title, description]) => (
          <label className="profile-option" key={value}>
            <input
              type="radio"
              name="order"
              checked={(profile?.order ?? 'normal') === value}
              onChange={() => !locked && profile && onChange({ ...profile, order: value })}
            />
            <span>
              <strong>{title}</strong>
              <small>{description}</small>
            </span>
          </label>
        ))}
      </fieldset>
      <label className={`toggle-row ${locked ? 'unavailable' : ''}`}>
        <span>
          <strong>TCP yeniden birleştirme</strong>
          <small>
            Parçalı TLS başlangıcı için 120 ms bekleme hedefi. 64 akış / 2 MiB paket tamponu sınırı.
          </small>
        </span>
        <input
          type="checkbox"
          role="switch"
          aria-label="TCP yeniden birleştirme"
          checked={profile?.tcpReassembly ?? false}
          disabled={locked}
          onChange={(event) =>
            !locked && profile && onChange({ ...profile, tcpReassembly: event.target.checked })
          }
        />
        <span className="switch-track" aria-hidden="true">
          <span />
        </span>
      </label>
      <p className="fine-print">
        Bu modda giden TCP/443 veri paketleri motordan geçer; CPU maliyeti artabilir. Tamamlanamayan
        başlangıçlar ilk segmentten bölünerek iletilir.
      </p>
      <fieldset disabled={locked}>
        <legend className="sr-only">Sahte paket yöntemi</legend>
        {(
          [
            ['off', 'Kapalı', 'Yalnızca gerçek TLS başlangıcını böl. Ek paket gönderilmez.'],
            [
              'wrong_sequence',
              'Sahte paket · sıra numarası',
              'Gerçek başlangıçtan önce, TCP penceresi dışında sıra numarası taşıyan bir örnek ClientHello gönder.',
            ],
            [
              'ttl',
              'Sahte paket · TTL fooling',
              'Sahte pakete düşük TTL / IPv6 hop limit uygula. Ek olarak sıra numarası koruması kullanılır.',
            ],
            [
              'wrong_checksum',
              'Sahte paket · hatalı checksum',
              'Geçerli sıra numarası, kasıtlı hatalı TCP checksum. Uç sistemin sahte veriyi reddetmesine dayanır.',
            ],
            [
              'sequence_and_checksum',
              'Sahte paket · iki yöntem',
              'Önce checksum, ardından sıra numarası yöntemiyle iki ayrı sahte paket gönderir. 1024 paket/sn bütçesi iki paketi de sayar.',
            ],
          ] as const
        ).map(([value, title, description]) => (
          <label className="profile-option" key={value}>
            <input
              type="radio"
              name="fakeMode"
              checked={(profile?.fakeMode ?? 'off') === value}
              onChange={() => !locked && profile && onChange({ ...profile, fakeMode: value })}
            />
            <span>
              <strong>{title}</strong>
              <small>{description}</small>
            </span>
          </label>
        ))}
      </fieldset>
      <label className="ttl-row">
        <span>
          <strong>Sahte paket TTL değeri</strong>
          <small>Gerçek paketlerin TTL değeri değişmez.</small>
        </span>
        <select
          aria-label="Sahte paket TTL değeri"
          value={profile?.fakeTtl ?? 3}
          disabled={locked || profile?.fakeMode !== 'ttl'}
          onChange={(event) =>
            !locked &&
            profile?.fakeMode === 'ttl' &&
            onChange({ ...profile, fakeTtl: Number(event.target.value) })
          }
        >
          {Array.from({ length: 32 }, (_, i) => (
            <option key={i + 1} value={i + 1}>
              {i + 1} atlama
            </option>
          ))}
        </select>
      </label>
      <p className="fine-print">
        Checksum modları deneyseldir: yönlendirici checksum’u düzeltirse bağlantı bozulabilir. Sorun
        halinde sahte paketi kapatın.
      </p>
      <p className="fine-print">
        Sahte içerik sabit bir örnek alan adı kullanır; gerçek SNI kopyalanmaz. Tekrarlanan
        başlangıçlar 5 saniye boyunca bastırılır; saniyelik bütçe 1024 pakettir. TTL elle seçilir;
        doğru değer ağ yoluna bağlıdır ve erişim başarısı garanti edilmez. Değişiklikler motor
        çalışırken hemen uygulanır.
      </p>
    </section>
  );
}
