import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Settings, Snapshot } from './bridge';
import { SettingsSheet } from './SettingsSheet';
import { SetupSheet } from './SetupSheet';
import type { Engine } from './useEngine';

// What a page built by `tauri build` on Linux sees.
vi.mock('./platform', () => ({ linux: true }));

afterEach(cleanup);

const profile = {
  splitAt: 'record2',
  order: 'normal',
  fakeMode: 'off',
  fakeTtl: 3,
  tcpReassembly: false,
} as const;
const settings: Settings = {
  autoConnect: false,
  method: 'auto',
  manual: profile,
  dns: 'cloudflare',
};
const snapshot: Snapshot = {
  phase: 'stopped',
  uptimeSeconds: 0,
  captured: 0,
  split: 0,
  firstSegment: 0,
  reassembled: 0,
  fakeSent: 0,
  errors: 0,
  pendingFlows: 0,
  bufferedBytes: 0,
  settings,
  profile,
  dns: { state: 'off', answered: 0, fallback: 0, passed: 0 },
  driverReady: true,
  message: null,
};
const engine: Engine = {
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
};

describe('Linux build', () => {
  it('shows the systemd setup steps instead of the Windows ones', () => {
    render(<SetupSheet onClose={() => {}} />);
    const setup = screen.getByRole('dialog', { name: 'Kurulum' });
    expect(setup.textContent).toContain('sudo ./install.sh');
    expect(setup.textContent).toContain('systemd');
    expect(setup.textContent).not.toContain('PowerShell');
    expect(setup.textContent).not.toContain('Windows');
  });

  it('names the computer, not Windows, on the start-up switch', () => {
    render(
      <SettingsSheet engine={engine} version="0.4.0" onClose={() => {}} onOpenSetup={() => {}} />,
    );
    expect(screen.getByRole('switch', { name: 'Bilgisayar açılınca DPI’ı başlat' })).toBeTruthy();
    expect(document.body.textContent).not.toContain('Windows');
  });

  it('can still show the Windows steps when asked', () => {
    render(<SetupSheet onClose={() => {}} linux={false} />);
    expect(screen.getByRole('dialog', { name: 'Kurulum' }).textContent).toContain('PowerShell');
  });
});
