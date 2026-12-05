import type { DnsProvider, Method, Settings } from './bridge';

const methods: readonly (readonly [Method, string])[] = [
  ['auto', 'Otomatik'],
  ['manual', 'Elle'],
];

const providers: readonly (readonly [DnsProvider, string])[] = [
  ['cloudflare', 'Cloudflare (varsayılan)'],
  ['quad9', 'Quad9'],
  ['google', 'Google'],
  ['off', 'Kapalı'],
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
      <div className="segmented" role="group" aria-label="Yöntem">
        {methods.map(([value, title]) => (
          <button
            type="button"
            key={value}
            aria-pressed={settings?.method === value}
            disabled={locked}
            // The selected method is already saved; clicking it again saves nothing.
            onClick={() =>
              !locked && settings.method !== value && onChange({ ...settings, method: value })
            }
          >
            {title}
          </button>
        ))}
      </div>
      <label className="field">
        DNS koruması
        <select
          value={settings?.dns ?? 'cloudflare'}
          disabled={locked}
          onChange={(event) =>
            !locked && onChange({ ...settings, dns: event.target.value as DnsProvider })
          }
        >
          {providers.map(([value, title]) => (
            <option key={value} value={value}>
              {title}
            </option>
          ))}
        </select>
      </label>
      <p className="note">
        {settings?.dns === 'off'
          ? 'Sorgular ağının DNS’ine gider; zehirli yanıtlar düzeltilmez.'
          : 'Açıkken Pi-hole veya NextDNS gibi DNS ayarların atlanır.'}
      </p>
    </>
  );
}
