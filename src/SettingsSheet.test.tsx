import { useState } from 'react';
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SettingsSheet } from './SettingsSheet';
import type { Profile, Settings, Snapshot } from './bridge';
import type { Engine, Pending } from './useEngine';

afterEach(cleanup);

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
const snapshot: Snapshot = {
  phase: 'stopped',
  uptimeSeconds: 0,
  captured: 1234,
  split: 2,
  firstSegment: 3,
  reassembled: 4,
  fakeSent: 5,
  errors: 6,
  pendingFlows: 3,
  bufferedBytes: 12800,
  settings,
  profile,
  dns: { state: 'off', answered: 0, fallback: 0, passed: 0 },
  tuning: { state: 'ready', step: 0, steps: 7, result: null },
  driverReady: true,
  message: null,
};

const isLocked = (control: Element) => control.getAttribute('aria-disabled') === 'true';

function fakeEngine(overrides: Partial<Engine> = {}): Engine {
  return {
    snapshot,
    connectionError: null,
    actionError: null,
    busy: false,
    pending: null,
    launchAtLogin: false,
    loginKnown: true,
    tuningResult: null,
    entries: [],
    refresh: vi.fn(async () => {}),
    toggle: vi.fn(async () => {}),
    configure: vi.fn(async () => {}),
    tune: vi.fn(async () => {}),
    setLogin: vi.fn(async () => {}),
    clearEntries: vi.fn(),
    dismissError: vi.fn(),
    dismissTuningResult: vi.fn(),
    ...overrides,
  };
}

function renderSheet(
  engine: Engine,
  extra: { onClose?: () => void; onOpenSetup?: () => void } = {},
) {
  const onClose = extra.onClose ?? vi.fn();
  const onOpenSetup = extra.onOpenSetup ?? vi.fn();
  render(
    <SettingsSheet engine={engine} version="0.4.0" onClose={onClose} onOpenSetup={onOpenSetup} />,
  );
  return { onClose, onOpenSetup };
}

// Like useEngine, configure() keeps the save pending (every control locked) until it settles.
// Returns a function that lets the save settle.
function renderSaving() {
  let finish!: () => void;
  const saved = new Promise<void>((resolve) => {
    finish = resolve;
  });
  const onClose = vi.fn();
  const onOpenSetup = vi.fn();
  function Harness() {
    const [pending, setPending] = useState<Pending>(null);
    const engine = fakeEngine({
      pending,
      configure: vi.fn(async () => {
        setPending('settings');
        await saved;
        setPending(null);
      }),
    });
    return (
      <SettingsSheet engine={engine} version="0.4.0" onClose={onClose} onOpenSetup={onOpenSetup} />
    );
  }
  render(<Harness />);
  return async () => {
    await act(async () => {
      finish();
      await saved;
    });
  };
}

describe('settings sheet', () => {
  it('moves focus in, closes on Escape and returns focus to the opener', () => {
    const onClose = vi.fn();
    function Harness() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <button type="button" onClick={() => setOpen(true)}>
            Open
          </button>
          {open && (
            <SettingsSheet
              engine={fakeEngine()}
              version="0.4.0"
              onClose={() => {
                onClose();
                setOpen(false);
              }}
              onOpenSetup={vi.fn()}
            />
          )}
        </>
      );
    }
    render(<Harness />);
    const opener = screen.getByRole('button', { name: 'Open' });
    opener.focus();
    fireEvent.click(opener);
    const back = screen.getByRole('button', { name: 'Back' });
    expect(document.activeElement).toBe(back);
    fireEvent.keyDown(screen.getByRole('dialog', { name: 'Settings' }), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(opener);
    opener.focus();
    fireEvent.click(opener);
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it('shows a failed save inside the sheet', () => {
    const engine = fakeEngine({ actionError: 'The service did not answer in time.' });
    renderSheet(engine);
    const dialog = screen.getByRole('dialog', { name: 'Settings' });
    const region = dialog.querySelector<HTMLElement>('.sheet-status')!;
    expect(region.getAttribute('role')).toBe('status');
    expect(within(region).getByText('The service did not answer in time.')).toBeTruthy();
    fireEvent.click(within(region).getByRole('button', { name: 'Close' }));
    expect(engine.dismissError).toHaveBeenCalledTimes(1);
  });

  it('keeps the save-error region in the sheet while there is no error', () => {
    const props = { version: '0.4.0', onClose: vi.fn(), onOpenSetup: vi.fn() };
    const { rerender } = render(<SettingsSheet engine={fakeEngine()} {...props} />);
    const slot = () => document.querySelector<HTMLElement>('.sheet-status')!;
    const region = slot();
    expect(region.getAttribute('role')).toBe('status');
    expect(region.textContent).toBe('');

    const failed = fakeEngine({ actionError: 'The service did not answer in time.' });
    rerender(<SettingsSheet engine={failed} {...props} />);
    expect(slot()).toBe(region);
    expect(within(region).getByText('The service did not answer in time.')).toBeTruthy();
    expect(within(region).getByRole('button', { name: 'Close' })).toBeTruthy();
  });

  it('says why the settings are locked while the service is not connected', () => {
    const note = 'The local service is not connected; settings are locked.';
    const { unmount } = render(
      <SettingsSheet
        engine={fakeEngine({ snapshot: null })}
        version="0.4.0"
        onClose={vi.fn()}
        onOpenSetup={vi.fn()}
      />,
    );
    expect(screen.getByText(note)).toBeTruthy();
    unmount();
    renderSheet(fakeEngine());
    expect(screen.queryByText(note)).toBeNull();
  });

  it('saves start-up, method and DNS changes', () => {
    const engine = fakeEngine();
    renderSheet(engine);
    fireEvent.click(screen.getByRole('switch', { name: 'Start the bypass with Windows' }));
    expect(engine.configure).toHaveBeenLastCalledWith({ ...settings, autoConnect: true });
    fireEvent.click(screen.getByRole('radio', { name: 'Manual' }));
    expect(engine.configure).toHaveBeenLastCalledWith({ ...settings, method: 'manual' });
    fireEvent.click(screen.getByRole('radio', { name: 'Quad9' }));
    expect(engine.configure).toHaveBeenLastCalledWith({ ...settings, dns: 'quad9' });
    fireEvent.click(screen.getByRole('switch', { name: 'Start in the tray at sign-in' }));
    expect(engine.setLogin).toHaveBeenLastCalledWith(true);
  });

  it('keeps focus on the control through a save that locks it', async () => {
    const settle = renderSaving();
    const autoConnect = screen.getByRole('switch', { name: 'Start the bypass with Windows' });
    autoConnect.focus();
    fireEvent.click(autoConnect);
    expect(isLocked(autoConnect)).toBe(true);
    expect(document.activeElement).toBe(autoConnect);
    await settle();
    expect(isLocked(autoConnect)).toBe(false);
    expect(document.activeElement).toBe(autoConnect);
  });

  it.each([
    ['pending', { pending: 'settings' }],
    ['offline', { snapshot: null }],
  ] as const)('locks settings while %s', (_, overrides) => {
    renderSheet(fakeEngine(overrides));
    expect(isLocked(screen.getByRole('switch', { name: 'Start the bypass with Windows' }))).toBe(
      true,
    );
    expect(isLocked(screen.getByRole('radio', { name: 'Automatic' }))).toBe(true);
    expect(isLocked(screen.getByRole('radio', { name: 'Manual' }))).toBe(true);
    expect(isLocked(screen.getByRole('radio', { name: 'Quad9' }))).toBe(true);
  });

  it('locks the manual profile unless the method is manual', () => {
    const { unmount } = render(
      <SettingsSheet
        engine={fakeEngine()}
        version="0.4.0"
        onClose={vi.fn()}
        onOpenSetup={vi.fn()}
      />,
    );
    expect(screen.getByText('These can be edited only with the Manual method.')).toBeTruthy();
    expect(isLocked(screen.getByRole('switch', { name: 'TCP reassembly' }))).toBe(true);
    unmount();
    const manual = { ...snapshot, settings: { ...settings, method: 'manual' as const } };
    renderSheet(fakeEngine({ snapshot: manual }));
    expect(screen.queryByText('These can be edited only with the Manual method.')).toBeNull();
    expect(isLocked(screen.getByRole('switch', { name: 'TCP reassembly' }))).toBe(false);
  });

  it('shows counters and formats the buffer in KiB', () => {
    renderSheet(fakeEngine());
    expect(screen.getByText('3 / 12.5 KiB')).toBeTruthy();
  });

  it('opens the setup guide and clears the log', () => {
    const engine = fakeEngine({
      entries: [{ id: 1, time: new Date(2026, 0, 1, 10, 0, 0), message: 'Merhaba', kind: 'info' }],
    });
    const { onOpenSetup } = renderSheet(engine);
    fireEvent.click(screen.getByRole('button', { name: 'Setup guide' }));
    expect(onOpenSetup).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: 'Clear the list' }));
    expect(engine.clearEntries).toHaveBeenCalledTimes(1);
  });
});
