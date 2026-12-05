import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import App from './App';
import type { Snapshot } from './bridge';

const { call } = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('./bridge', () => ({
  desktop: true,
  call,
  errorText: (error: unknown) => (error instanceof Error ? error.message : String(error)),
}));

function snapshot(phase: Snapshot['phase'], overrides: Partial<Snapshot> = {}): Snapshot {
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
    driverReady: true,
    message: null,
    ...overrides,
  };
}

// Every get_snapshot call asks this, so a test can take the service away and bring it back.
let status: () => Promise<Snapshot>;

async function settle() {
  await act(async () => {});
}

async function nextPoll() {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(2500);
  });
}

async function renderApp() {
  render(<App />);
  await settle();
}

beforeEach(() => {
  vi.useFakeTimers();
  status = async () => snapshot('stopped');
  call.mockReset();
  call.mockImplementation(async (command: string) => {
    if (command === 'get_launch_at_login') return false;
    if (command === 'get_snapshot') return status();
    if (command === 'start_engine') return snapshot('running');
    throw new Error(`Unexpected command: ${command}`);
  });
});

describe('App', () => {
  it('opens settings over an inert main screen and closes it with Escape', async () => {
    await renderApp();
    // The status list also reads "Kapalı"; the state word is the one under test.
    expect(screen.getByText('Kapalı', { selector: '.state-word' })).toBeTruthy();
    const gear = screen.getByRole('button', { name: 'Ayarlar' });
    gear.focus();
    fireEvent.click(gear);
    const dialog = screen.getByRole('dialog', { name: 'Ayarlar' });
    expect(dialog.closest('[inert]')).toBeNull();
    expect(
      screen.getByRole('switch', { name: 'DPI aşma', hidden: true }).closest('[inert]'),
    ).toBeTruthy();
    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(gear);
    expect(gear.closest('[inert]')).toBeNull();
  });

  it('stacks the setup guide over settings and closes only the guide', async () => {
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Ayarlar' }));
    const settings = screen.getByRole('dialog', { name: 'Ayarlar' });
    const guide = within(settings).getByRole('button', { name: 'Kurulum rehberi' });
    guide.focus();
    fireEvent.click(guide);
    const setup = screen.getByRole('dialog', { name: 'Kurulum' });
    expect(guide.closest('[inert]')).toBeTruthy();
    fireEvent.keyDown(setup, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: 'Kurulum' })).toBeNull();
    expect(screen.getByRole('dialog', { name: 'Ayarlar' })).toBeTruthy();
    expect(document.activeElement).toBe(guide);
  });

  it('closes only the topmost sheet when Escape reaches the page body', async () => {
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Ayarlar' }));
    const settings = screen.getByRole('dialog', { name: 'Ayarlar' });
    fireEvent.click(within(settings).getByRole('button', { name: 'Kurulum rehberi' }));
    expect(screen.getByRole('dialog', { name: 'Kurulum' })).toBeTruthy();

    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: 'Kurulum' })).toBeNull();
    expect(screen.getByRole('dialog', { name: 'Ayarlar' }).closest('[inert]')).toBeNull();

    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: 'Ayarlar' })).toBeNull();
  });

  it('returns focus to the gear when the control that opened a sheet is gone', async () => {
    status = async () => snapshot('stopped', { driverReady: false });
    await renderApp();
    const action = screen.getByRole('button', { name: 'Kurulum rehberi' });
    action.focus();
    fireEvent.click(action);
    expect(screen.getByRole('dialog', { name: 'Kurulum' })).toBeTruthy();

    // The next poll clears the notice, and its action button with it.
    status = async () => snapshot('stopped');
    await nextPoll();
    expect(action.isConnected).toBe(false);

    const done = screen.getByRole('button', { name: 'Anladım' });
    done.focus();
    fireEvent.click(done);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Ayarlar' }));
  });

  it('locks and unlocks settings when the service goes away and comes back', async () => {
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Ayarlar' }));
    const autoConnect = () => screen.getByRole('switch', { name: 'Windows açılınca DPI’ı başlat' });
    expect(autoConnect().matches(':disabled')).toBe(false);

    status = async () => {
      throw new Error('TairaDPI hizmetine ulaşılamadı. Hizmet kurulumunu kontrol edin.');
    };
    await nextPoll();
    expect(autoConnect().matches(':disabled')).toBe(true);
    expect(screen.getByRole('dialog', { name: 'Ayarlar' })).toBeTruthy();

    status = async () => snapshot('stopped');
    await nextPoll();
    expect(autoConnect().matches(':disabled')).toBe(false);
  });

  it('hides the Discord hint for the session after Tamam', async () => {
    status = async () => snapshot('running', { uptimeSeconds: 10 });
    await renderApp();
    expect(screen.getByText('Discord açıksa kapatıp yeniden aç.')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Tamam' }));
    expect(screen.queryByText('Discord açıksa kapatıp yeniden aç.')).toBeNull();
    await nextPoll();
    expect(screen.queryByText('Discord açıksa kapatıp yeniden aç.')).toBeNull();
  });

  it('restarts after a fault from the notice', async () => {
    status = async () => snapshot('faulted');
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Yeniden başlat' }));
    await settle();
    expect(call).toHaveBeenCalledWith('start_engine', undefined);
  });
});
