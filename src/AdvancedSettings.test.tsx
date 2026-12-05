import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { AdvancedSettings } from './AdvancedSettings';
import type { Profile } from './bridge';

const profile: Profile = {
  splitAt: 'record2',
  order: 'normal',
  fakeMode: 'off',
  fakeTtl: 3,
  tcpReassembly: false,
};

describe('advanced engine settings', () => {
  it('selects independent checksum and combined modes without changing other settings', () => {
    const onChange = vi.fn();
    render(<AdvancedSettings profile={profile} disabled={false} onChange={onChange} />);
    fireEvent.click(screen.getByRole('radio', { name: /Sahte paket · hatalı checksum/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, fakeMode: 'wrong_checksum' });
    fireEvent.click(screen.getByRole('radio', { name: /Sahte paket · iki yöntem/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, fakeMode: 'sequence_and_checksum' });
  });
  it.each([null, profile])('locks controls while unavailable or not manual (%s)', (value) => {
    const onChange = vi.fn();
    const { container } = render(<AdvancedSettings profile={value} disabled onChange={onChange} />);
    for (const control of container.querySelectorAll('input, select'))
      expect(control.matches(':disabled')).toBe(true);
    fireEvent.click(screen.getByRole('switch'));
    expect(onChange).not.toHaveBeenCalled();
  });
  it('updates split position, order, reassembly and fake mode without losing other settings', () => {
    const onChange = vi.fn();
    render(<AdvancedSettings profile={profile} disabled={false} onChange={onChange} />);
    fireEvent.click(screen.getByRole('radio', { name: /TLS başlığı · 1 bayt/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, splitAt: 'record1' });
    fireEvent.click(screen.getByRole('radio', { name: /Ters sıra/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, order: 'reverse' });
    fireEvent.click(screen.getByRole('switch'));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, tcpReassembly: true });
    fireEvent.click(screen.getByRole('radio', { name: /TTL fooling/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, fakeMode: 'ttl' });
    expect((screen.getByRole('combobox') as HTMLSelectElement).disabled).toBe(true);
  });
  it('exposes the bounded TTL range only in TTL mode', () => {
    const onChange = vi.fn();
    render(
      <AdvancedSettings
        profile={{ ...profile, fakeMode: 'ttl' }}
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
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, fakeMode: 'ttl', fakeTtl: 32 });
  });
});
