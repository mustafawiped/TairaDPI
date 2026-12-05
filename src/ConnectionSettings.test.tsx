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
    render(<ConnectionSettings settings={settings} disabled={false} onChange={onChange} />);
    fireEvent.click(screen.getByRole('radio', { name: /Elle/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, method: 'manual' });
    fireEvent.click(screen.getByRole('radio', { name: /Quad9/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, dns: 'quad9' });
    fireEvent.click(screen.getByRole('radio', { name: /Kapalı/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, dns: 'off' });
    expect(screen.getByText('Açıkken Pi-hole/NextDNS gibi DNS ayarlarınız atlanır.')).toBeTruthy();
  });

  it.each([null, settings])('disables every radio while unavailable (%s)', (value) => {
    const onChange = vi.fn();
    render(<ConnectionSettings settings={value} disabled onChange={onChange} />);
    const radios = screen.getAllByRole('radio');
    expect(radios).toHaveLength(6);
    for (const radio of radios) expect(radio.matches(':disabled')).toBe(true);
  });
});
