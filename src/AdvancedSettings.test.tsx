import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { AdvancedSettings } from './AdvancedSettings';
import type { Settings } from './bridge';

const settings: Settings = {
  autoConnect: true,
  strategy: 'sni_split',
  tcpReassembly: false,
  fakeMode: 'off',
  fakeTtl: 3,
};

describe('advanced engine settings', () => {
  it('selects independent checksum and combined modes without changing other settings', () => {
    const onChange = vi.fn();
    render(<AdvancedSettings settings={settings} disabled={false} onChange={onChange} />);
    fireEvent.click(screen.getByRole('radio', { name: /Sahte paket · hatalı checksum/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, fakeMode: 'wrong_checksum' });
    fireEvent.click(screen.getByRole('radio', { name: /Sahte paket · iki yöntem/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, fakeMode: 'sequence_and_checksum' });
  });
  it.each([null, settings])('locks controls while unavailable or running (%s)', (value) => {
    const onChange = vi.fn();
    const { container } = render(
      <AdvancedSettings settings={value} disabled onChange={onChange} />,
    );
    for (const control of container.querySelectorAll('input, select'))
      expect(control.matches(':disabled')).toBe(true);
    fireEvent.click(screen.getByRole('switch'));
    expect(onChange).not.toHaveBeenCalled();
  });
  it('updates reassembly and fake mode without losing other settings', () => {
    const onChange = vi.fn();
    render(<AdvancedSettings settings={settings} disabled={false} onChange={onChange} />);
    fireEvent.click(screen.getByRole('switch'));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, tcpReassembly: true });
    fireEvent.click(screen.getByRole('radio', { name: /TTL fooling/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, fakeMode: 'ttl' });
    expect((screen.getByRole('combobox') as HTMLSelectElement).disabled).toBe(true);
  });
  it('exposes the bounded TTL range only in TTL mode', () => {
    const onChange = vi.fn();
    render(
      <AdvancedSettings
        settings={{ ...settings, fakeMode: 'ttl' }}
        disabled={false}
        onChange={onChange}
      />,
    );
    const ttl = screen.getByRole('combobox') as HTMLSelectElement;
    expect(ttl.disabled).toBe(false);
    expect(Array.from(ttl.options, (option) => Number(option.value))).toEqual(
      Array.from({ length: 32 }, (_, i) => i + 1),
    );
    fireEvent.change(ttl, { target: { value: '32' } });
    expect(onChange).toHaveBeenLastCalledWith({ ...settings, fakeMode: 'ttl', fakeTtl: 32 });
  });
});
