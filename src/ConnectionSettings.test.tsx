import { fireEvent, render, screen, within } from '@testing-library/react';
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

const isLocked = (control: Element) => control.getAttribute('aria-disabled') === 'true';
const idle = { tuning: false, onTune: () => {} };

describe('connection settings', () => {
  it('changes method and DNS provider', () => {
    const onChange = vi.fn();
    const { rerender } = render(
      <ConnectionSettings settings={settings} disabled={false} {...idle} onChange={onChange} />,
    );
    expect(screen.getByRole('radio', { name: 'Automatic' }).getAttribute('aria-checked')).toBe(
      'true',
    );
    expect(screen.getByRole('radio', { name: 'Manual' }).getAttribute('aria-checked')).toBe(
      'false',
    );
    fireEvent.click(screen.getByRole('radio', { name: 'Manual' }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, method: 'manual' });
    const dns = screen.getByRole('radiogroup', { name: 'DNS protection' });
    fireEvent.click(within(dns).getByRole('radio', { name: 'Quad9' }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, dns: 'quad9' });
    fireEvent.click(within(dns).getByRole('radio', { name: 'Off' }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, dns: 'off' });
    expect(
      screen.getByText('While on, DNS setups such as Pi-hole or NextDNS are bypassed.'),
    ).toBeTruthy();
    rerender(
      <ConnectionSettings
        settings={{ ...settings, dns: 'off' }}
        disabled={false}
        {...idle}
        onChange={onChange}
      />,
    );
    expect(
      screen.getByText('Queries go to your network’s DNS; poisoned answers are not corrected.'),
    ).toBeTruthy();
  });

  it('does not save when the selected method is clicked again', () => {
    const onChange = vi.fn();
    const { rerender } = render(
      <ConnectionSettings settings={settings} disabled={false} {...idle} onChange={onChange} />,
    );
    fireEvent.click(screen.getByRole('radio', { name: 'Automatic' }));
    expect(onChange).not.toHaveBeenCalled();

    const manual = { ...settings, method: 'manual' as const };
    rerender(
      <ConnectionSettings settings={manual} disabled={false} {...idle} onChange={onChange} />,
    );
    fireEvent.click(screen.getByRole('radio', { name: 'Manual' }));
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('radio', { name: 'Automatic' }));
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenLastCalledWith(settings);
  });

  it.each([null, settings])('disables every control while unavailable (%s)', (value) => {
    const onChange = vi.fn();
    render(<ConnectionSettings settings={value} disabled {...idle} onChange={onChange} />);
    expect(isLocked(screen.getByRole('radio', { name: 'Automatic' }))).toBe(true);
    expect(isLocked(screen.getByRole('radio', { name: 'Manual' }))).toBe(true);
    expect(isLocked(screen.getByRole('radio', { name: 'Quad9' }))).toBe(true);
  });

  it('offers to measure the network again only for the Otomatik method', () => {
    const onTune = vi.fn();
    const props = { disabled: false, onChange: vi.fn(), onTune };
    const { rerender } = render(
      <ConnectionSettings settings={settings} tuning={false} {...props} />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Reconfigure' }));
    expect(onTune).toHaveBeenCalledTimes(1);

    rerender(<ConnectionSettings settings={settings} tuning {...props} />);
    expect(isLocked(screen.getByRole('button', { name: 'Reconfiguring' }))).toBe(true);

    const manual = { ...settings, method: 'manual' as const };
    rerender(<ConnectionSettings settings={manual} tuning={false} {...props} />);
    expect(screen.queryByRole('button', { name: 'Reconfigure' })).toBeNull();
  });
});
