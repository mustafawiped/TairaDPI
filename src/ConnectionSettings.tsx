import { Button } from '@astryxdesign/core/Button';
import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';
import { useText } from './i18n/Language';
import type { DnsProvider, Method, Settings } from './bridge';
import { providerName } from './status';

const methods: readonly Method[] = ['auto', 'manual'];
const providers: readonly DnsProvider[] = ['cloudflare', 'quad9', 'google', 'off'];

export function ConnectionSettings({
  settings,
  disabled,
  tuning,
  onChange,
  onTune,
}: {
  settings: Settings | null;
  disabled: boolean;
  // Whether the network is being measured right now.
  tuning: boolean;
  onChange: (settings: Settings) => void;
  onTune: () => void;
}) {
  const text = useText().connection;
  const locked = disabled || !settings;
  return (
    <>
      <SegmentedControl
        label={text.method}
        layout="fill"
        value={settings?.method ?? ''}
        isDisabled={locked}
        // The selected method is already saved; choosing it again saves nothing.
        onChange={(value) =>
          !locked && settings.method !== value && onChange({ ...settings, method: value as Method })
        }
      >
        {methods.map((value) => (
          <SegmentedControlItem key={value} value={value} label={text[value]} />
        ))}
      </SegmentedControl>
      {settings?.method === 'auto' && (
        <>
          <p className="note">{text.tuneNote}</p>
          <Button
            label={tuning ? text.tuning : text.tune}
            isDisabled={locked || tuning}
            onClick={onTune}
          />
        </>
      )}
      <h4>{text.dns}</h4>
      <SegmentedControl
        label={text.dns}
        layout="fill"
        size="sm"
        value={settings?.dns ?? ''}
        isDisabled={locked}
        onChange={(value) =>
          !locked && settings.dns !== value && onChange({ ...settings, dns: value as DnsProvider })
        }
      >
        {providers.map((value) => (
          <SegmentedControlItem
            key={value}
            value={value}
            label={value === 'off' ? text.off : providerName(value)}
          />
        ))}
      </SegmentedControl>
      <p className="note">{settings?.dns === 'off' ? text.dnsOff : text.dnsOn}</p>
    </>
  );
}
