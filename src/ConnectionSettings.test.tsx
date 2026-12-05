import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ConnectionSettings } from './ConnectionSettings';
import type { Profile, Settings } from './bridge';

const profile: Profile = {
  splitAt: 'record2',
  order: 'normal',
  fakeMode: 'off',
  fakeTtl: 3,
  tcpReassembly: false,
};
const settings: Settings = {
  autoConnect: false,
  method: 'auto',
  manual: profile,
  dns: 'cloudflare',
};

describe('connection settings', () => {
  it('changes method and DNS provider', () => {
    const onChange = vi.fn();
    const { rerender } = render(
      <ConnectionSettings settings={settings} disabled={false} onChange={onChange} />,
    );
    expect(screen.getByRole('button', { name: 'Otomatik' }).getAttribute('aria-pressed')).toBe(
      'true',
    );
    expect(screen.getByRole('button', { name: 'Elle' }).getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(screen.getByRole('button', { name: 'Elle' }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, method: 'manual' });
    const select = screen.getByRole('combobox', { name: 'DNS koruması' });
    fireEvent.change(select, { target: { value: 'quad9' } });
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, dns: 'quad9' });
    fireEvent.change(select, { target: { value: 'off' } });
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, dns: 'off' });
    expect(
      screen.getByText('Açıkken Pi-hole veya NextDNS gibi DNS ayarların atlanır.'),
    ).toBeTruthy();
    rerender(
      <ConnectionSettings
        settings={{ ...settings, dns: 'off' }}
        disabled={false}
        onChange={onChange}
      />,
    );
    expect(
      screen.getByText('Sorgular ağının DNS’ine gider; zehirli yanıtlar düzeltilmez.'),
    ).toBeTruthy();
  });

  it('does not save when the selected method is clicked again', () => {
    const onChange = vi.fn();
    const { rerender } = render(
      <ConnectionSettings settings={settings} disabled={false} onChange={onChange} />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Otomatik' }));
    expect(onChange).not.toHaveBeenCalled();

    const manual = { ...settings, method: 'manual' as const };
    rerender(<ConnectionSettings settings={manual} disabled={false} onChange={onChange} />);
    fireEvent.click(screen.getByRole('button', { name: 'Elle' }));
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Otomatik' }));
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenLastCalledWith(settings);
  });

  it.each([null, settings])('disables every control while unavailable (%s)', (value) => {
    const onChange = vi.fn();
    render(<ConnectionSettings settings={value} disabled onChange={onChange} />);
    expect(screen.getByRole('button', { name: 'Otomatik' }).matches(':disabled')).toBe(true);
    expect(screen.getByRole('button', { name: 'Elle' }).matches(':disabled')).toBe(true);
    expect(screen.getByRole('combobox', { name: 'DNS koruması' }).matches(':disabled')).toBe(true);
  });
});
