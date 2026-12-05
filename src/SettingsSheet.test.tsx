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
  driverReady: true,
  message: null,
};

function fakeEngine(overrides: Partial<Engine> = {}): Engine {
  return {
    snapshot,
    connectionError: null,
    actionError: null,
    busy: false,
    pending: null,
    launchAtLogin: false,
    loginKnown: true,
    entries: [],
    refresh: vi.fn(async () => {}),
    toggle: vi.fn(async () => {}),
    configure: vi.fn(async () => {}),
    setLogin: vi.fn(async () => {}),
    clearEntries: vi.fn(),
    dismissError: vi.fn(),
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
// A button outside the sheet stands for the rest of the page. Returns a function that lets the
// save settle.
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
      <>
        <button type="button">Dışarıda</button>
        <SettingsSheet
          engine={engine}
          version="0.4.0"
          onClose={onClose}
          onOpenSetup={onOpenSetup}
        />
      </>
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

// Chromium moves focus to <body> when the focused control becomes disabled. jsdom does not, and
// its blur() ignores a disabled control, so focus leaves through the button outside the sheet.
function dropFocusToBody() {
  const outside = screen.getByRole('button', { name: 'Dışarıda' });
  outside.focus();
  outside.blur();
}

describe('settings sheet', () => {
  it('moves focus in, closes on Escape and returns focus to the opener', () => {
    const onClose = vi.fn();
    function Harness() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <button type="button" onClick={() => setOpen(true)}>
            Aç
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
    const opener = screen.getByRole('button', { name: 'Aç' });
    opener.focus();
    fireEvent.click(opener);
    const back = screen.getByRole('button', { name: 'Geri' });
    expect(document.activeElement).toBe(back);
    fireEvent.keyDown(screen.getByRole('dialog', { name: 'Ayarlar' }), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(opener);
    opener.focus();
    fireEvent.click(opener);
    fireEvent.click(screen.getByRole('button', { name: 'Geri' }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it('shows a failed save inside the sheet', () => {
    const engine = fakeEngine({ actionError: 'Hizmet yanıtı zaman aşımına uğradı.' });
    renderSheet(engine);
    const dialog = screen.getByRole('dialog', { name: 'Ayarlar' });
    const region = within(dialog).getByRole('status');
    expect(within(region).getByText('Hizmet yanıtı zaman aşımına uğradı.')).toBeTruthy();
    fireEvent.click(within(region).getByRole('button', { name: 'Kapat' }));
    expect(engine.dismissError).toHaveBeenCalledTimes(1);
  });

  it('keeps the save-error region in the sheet while there is no error', () => {
    const props = { version: '0.4.0', onClose: vi.fn(), onOpenSetup: vi.fn() };
    const { rerender } = render(<SettingsSheet engine={fakeEngine()} {...props} />);
    const region = screen.getByRole('status');
    expect(region.textContent).toBe('');

    const failed = fakeEngine({ actionError: 'Hizmet yanıtı zaman aşımına uğradı.' });
    rerender(<SettingsSheet engine={failed} {...props} />);
    expect(screen.getByRole('status')).toBe(region);
    expect(within(region).getByText('Hizmet yanıtı zaman aşımına uğradı.')).toBeTruthy();
    expect(within(region).getByRole('button', { name: 'Kapat' })).toBeTruthy();
  });

  it('says why the settings are locked while the service is not connected', () => {
    const note = 'Yerel hizmet bağlı değil; ayarlar kilitli.';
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
    fireEvent.click(screen.getByRole('switch', { name: 'Windows açılınca DPI’ı başlat' }));
    expect(engine.configure).toHaveBeenLastCalledWith({ ...settings, autoConnect: true });
    fireEvent.click(screen.getByRole('button', { name: 'Elle' }));
    expect(engine.configure).toHaveBeenLastCalledWith({ ...settings, method: 'manual' });
    fireEvent.change(screen.getByRole('combobox', { name: 'DNS koruması' }), {
      target: { value: 'quad9' },
    });
    expect(engine.configure).toHaveBeenLastCalledWith({ ...settings, dns: 'quad9' });
    fireEvent.click(screen.getByRole('switch', { name: 'Oturum açılınca tepside başlat' }));
    expect(engine.setLogin).toHaveBeenLastCalledWith(true);
  });

  it('returns focus to the control after a save that disabled it', async () => {
    const settle = renderSaving();
    const autoConnect = screen.getByRole('switch', { name: 'Windows açılınca DPI’ı başlat' });
    autoConnect.focus();
    fireEvent.click(autoConnect);
    expect(autoConnect.matches(':disabled')).toBe(true);
    dropFocusToBody();
    expect(document.activeElement).toBe(document.body);
    await settle();
    expect(autoConnect.matches(':disabled')).toBe(false);
    expect(document.activeElement).toBe(autoConnect);
  });

  it('leaves focus alone after a save when it is not on the page body', async () => {
    const settle = renderSaving();
    const autoConnect = screen.getByRole('switch', { name: 'Windows açılınca DPI’ı başlat' });
    autoConnect.focus();
    fireEvent.click(autoConnect);
    const outside = screen.getByRole('button', { name: 'Dışarıda' });
    outside.focus();
    await settle();
    expect(document.activeElement).toBe(outside);
  });

  it.each([
    ['pending', { pending: 'settings' }],
    ['offline', { snapshot: null }],
  ] as const)('locks settings while %s', (_, overrides) => {
    renderSheet(fakeEngine(overrides));
    expect(
      screen.getByRole('switch', { name: 'Windows açılınca DPI’ı başlat' }).matches(':disabled'),
    ).toBe(true);
    expect(screen.getByRole('button', { name: 'Otomatik' }).matches(':disabled')).toBe(true);
    expect(screen.getByRole('button', { name: 'Elle' }).matches(':disabled')).toBe(true);
    expect(screen.getByRole('combobox', { name: 'DNS koruması' }).matches(':disabled')).toBe(true);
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
    expect(screen.getByText('Bu alanlar yalnız Elle yönteminde düzenlenir.')).toBeTruthy();
    expect(
      screen.getByRole('switch', { name: 'TCP yeniden birleştirme' }).matches(':disabled'),
    ).toBe(true);
    unmount();
    const manual = { ...snapshot, settings: { ...settings, method: 'manual' as const } };
    renderSheet(fakeEngine({ snapshot: manual }));
    expect(screen.queryByText('Bu alanlar yalnız Elle yönteminde düzenlenir.')).toBeNull();
    expect(
      screen.getByRole('switch', { name: 'TCP yeniden birleştirme' }).matches(':disabled'),
    ).toBe(false);
  });

  it('shows counters and formats the buffer in KiB', () => {
    renderSheet(fakeEngine());
    expect(screen.getByText('3 / 12,5 KiB')).toBeTruthy();
  });

  it('opens the setup guide and clears the log', () => {
    const engine = fakeEngine({
      entries: [{ id: 1, time: new Date(2026, 0, 1, 10, 0, 0), message: 'Merhaba', kind: 'info' }],
    });
    const { onOpenSetup } = renderSheet(engine);
    fireEvent.click(screen.getByRole('button', { name: 'Kurulum rehberi' }));
    expect(onOpenSetup).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: 'Listeyi temizle' }));
    expect(engine.clearEntries).toHaveBeenCalledTimes(1);
  });
});
