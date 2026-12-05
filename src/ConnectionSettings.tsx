import type { DnsProvider, Method, Settings } from './bridge';

const methods: readonly (readonly [Method, string, string])[] = [
  [
    'auto',
    'Otomatik',
    'Önerilen yöntem: TLS başlığı ilk segmentte 2 bayttan bölünür; bekleme ve sahte paket yok.',
  ],
  ['manual', 'Elle', 'Gelişmiş bölümünde seçtiğiniz profil kullanılır.'],
];

const providers: readonly (readonly [DnsProvider, string, string | null])[] = [
  ['cloudflare', 'Cloudflare', null],
  ['quad9', 'Quad9', null],
  ['google', 'Google', null],
  ['off', 'Kapalı', 'Sorgular ağınızın DNS sunucusuna gider; zehirli yanıtlar düzeltilmez.'],
];

export function ConnectionSettings({
  settings,
  disabled,
  onChange,
}: {
  settings: Settings | null;
  disabled: boolean;
  onChange: (settings: Settings) => void;
}) {
  const locked = disabled || !settings;
  return (
    <>
      <fieldset disabled={locked}>
        <legend className="sr-only">Yöntem</legend>
        {methods.map(([value, title, description]) => (
          <label className="profile-option" key={value}>
            <input
              type="radio"
              name="method"
              checked={settings?.method === value}
              onChange={() => !locked && settings && onChange({ ...settings, method: value })}
            />
            <span>
              <strong>{title}</strong>
              <small>{description}</small>
            </span>
          </label>
        ))}
      </fieldset>
      <fieldset disabled={locked}>
        <legend className="sr-only">DNS koruması</legend>
        {providers.map(([value, title, description]) => (
          <label className="profile-option" key={value}>
            <input
              type="radio"
              name="dns"
              checked={settings?.dns === value}
              onChange={() => !locked && settings && onChange({ ...settings, dns: value })}
            />
            <span>
              <strong>
                {title}
                {value === 'cloudflare' && <span className="recommended">VARSAYILAN</span>}
              </strong>
              {description && <small>{description}</small>}
            </span>
          </label>
        ))}
      </fieldset>
      <p className="fine-print">Açıkken Pi-hole/NextDNS gibi DNS ayarlarınız atlanır.</p>
      <p className="fine-print">
        Sorgular şifreli DoH ile seçilen sağlayıcıya gider. Ulaşılamazsa düz UDP, o da olmazsa
        ağınızın DNS’i kullanılır.
      </p>
    </>
  );
}
