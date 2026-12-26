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
    fireEvent.click(screen.getByRole('radio', { name: /Fake packet · wrong checksum/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, fakeMode: 'wrong_checksum' });
    fireEvent.click(screen.getByRole('radio', { name: /Fake packet · both methods/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, fakeMode: 'sequence_and_checksum' });
  });
  it.each([null, profile])('locks controls while unavailable or not manual (%s)', (value) => {
    const onChange = vi.fn();
    const { container } = render(<AdvancedSettings profile={value} disabled onChange={onChange} />);
    const controls = container.querySelectorAll('input, [role="slider"]');
    expect(controls.length).toBe(12);
    for (const control of controls) expect(control.getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(screen.getByRole('switch'));
    expect(onChange).not.toHaveBeenCalled();
  });
  it('updates split position, order, reassembly and fake mode without losing other settings', () => {
    const onChange = vi.fn();
    render(<AdvancedSettings profile={profile} disabled={false} onChange={onChange} />);
    fireEvent.click(screen.getByRole('radio', { name: /TLS header · 1 byte/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, splitAt: 'record1' });
    fireEvent.click(screen.getByRole('radio', { name: /Reverse order/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, order: 'reverse' });
    fireEvent.click(screen.getByRole('switch'));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, tcpReassembly: true });
    fireEvent.click(screen.getByRole('radio', { name: /TTL fooling/ }));
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, fakeMode: 'ttl' });
    expect(screen.getByRole('slider').getAttribute('aria-disabled')).toBe('true');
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
    const ttl = screen.getByRole('slider', { name: 'Fake packet TTL' });
    expect(ttl.getAttribute('aria-disabled')).toBeNull();
    expect(ttl.getAttribute('aria-valuemin')).toBe('1');
    expect(ttl.getAttribute('aria-valuemax')).toBe('32');
    fireEvent.keyDown(ttl, { key: 'End' });
    fireEvent.keyUp(ttl, { key: 'End' });
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenLastCalledWith({ ...profile, fakeMode: 'ttl', fakeTtl: 32 });
  });
});
