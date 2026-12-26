import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Snapshot } from './bridge';
import { MainScreen } from './MainScreen';
import { view, type ViewInput } from './view';

function snap(phase: Snapshot['phase'], overrides: Partial<Snapshot> = {}): Snapshot {
  const profile = {
    splitAt: 'record2',
    order: 'normal',
    fakeMode: 'off',
    fakeTtl: 3,
    tcpReassembly: false,
  } as const;
  return {
    phase,
    uptimeSeconds: 0,
    captured: 0,
    split: 0,
    firstSegment: 0,
    reassembled: 0,
    fakeSent: 0,
    errors: 0,
    pendingFlows: 0,
    bufferedBytes: 0,
    settings: { autoConnect: false, method: 'auto', manual: profile, dns: 'cloudflare' },
    profile,
    dns: { state: 'protected', answered: 0, fallback: 0, passed: 0 },
    tuning: { state: 'ready', step: 0, steps: 7, result: null },
    driverReady: true,
    message: null,
    ...overrides,
  };
}

function input(snapshot: Snapshot | null, overrides: Partial<ViewInput> = {}): ViewInput {
  return {
    desktop: true,
    snapshot,
    connectionError: null,
    actionError: null,
    pending: null,
    hintDismissed: false,
    ...overrides,
  };
}

function setup(v: ReturnType<typeof view>) {
  const onToggle = vi.fn();
  const onOpenSettings = vi.fn();
  const onAction = vi.fn();
  render(
    <MainScreen view={v} onToggle={onToggle} onOpenSettings={onOpenSettings} onAction={onAction} />,
  );
  return { onToggle, onOpenSettings, onAction };
}

afterEach(cleanup);

describe('MainScreen', () => {
  it('renders a running engine as a checked switch and toggles it', () => {
    const { onToggle } = setup(view(input(snap('running', { uptimeSeconds: 5040 }))));
    const mark = screen.getByRole('switch', { name: 'DPI bypass' });
    expect(mark.getAttribute('aria-checked')).toBe('true');
    expect(mark.getAttribute('data-state')).toBe('on');
    fireEvent.click(mark);
    expect(onToggle).toHaveBeenCalledTimes(1);
    expect(screen.getByText('On')).toBeTruthy();
    expect(screen.getByText('Running')).toBeTruthy();
    expect(screen.getByText('Via Cloudflare')).toBeTruthy();
    expect(screen.getByText('Automatic')).toBeTruthy();
  });

  it('ignores activation while busy or unavailable but stays focusable', () => {
    const busy = setup(view(input(snap('stopped'), { pending: 'start' })));
    const mark = screen.getByRole('switch', { name: 'DPI bypass' });
    expect(mark.getAttribute('aria-busy')).toBe('true');
    expect(mark.getAttribute('aria-disabled')).toBe('true');
    expect(mark.hasAttribute('disabled')).toBe(false);
    expect(mark.matches(':disabled')).toBe(false);
    fireEvent.click(mark);
    expect(busy.onToggle).not.toHaveBeenCalled();
    cleanup();

    const missing = setup(view(input(null, { connectionError: 'The service was not found.' })));
    const gone = screen.getByRole('switch', { name: 'DPI bypass' });
    expect(gone.getAttribute('aria-disabled')).toBe('true');
    expect(gone.hasAttribute('aria-busy')).toBe(false);
    fireEvent.click(gone);
    expect(missing.onToggle).not.toHaveBeenCalled();
  });

  it('runs the notice action', () => {
    const { onAction } = setup(
      view(input(null, { connectionError: 'The service was not found.' })),
    );
    expect(screen.getByText('TairaDPI needs its local service to work.')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Setup guide' }));
    expect(onAction).toHaveBeenCalledWith('setup');
  });

  it('keeps the notice slot in the page as the live region, with or without a notice', () => {
    const props = { onToggle: vi.fn(), onOpenSettings: vi.fn(), onAction: vi.fn() };
    const { rerender } = render(<MainScreen view={view(input(snap('stopped')))} {...props} />);
    const find = () => document.querySelector<HTMLElement>('.notice-slot')!;
    const slot = find();
    expect(slot.getAttribute('role')).toBe('status');
    expect(slot.querySelector('.notice')).toBeNull();
    expect(slot.textContent).toBe('');

    rerender(
      <MainScreen
        view={view(input(null, { connectionError: 'The service was not found.' }))}
        {...props}
      />,
    );
    expect(find()).toBe(slot);
    const notice = within(slot)
      .getByText('TairaDPI needs its local service to work.')
      .closest('.notice');
    expect(notice).toBeTruthy();
    expect(notice?.hasAttribute('role')).toBe(false);
  });

  it('opens settings from the gear', () => {
    const { onOpenSettings } = setup(view(input(snap('stopped'))));
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
  });
});
