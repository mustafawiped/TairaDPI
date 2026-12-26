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
    tuning: { state: 'ready', step: 0, steps: 7, result: null },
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
    // The status list also reads "Off"; the state word is the one under test.
    expect(screen.getByText('Off', { selector: '.state-word' })).toBeTruthy();
    const gear = screen.getByRole('button', { name: 'Settings' });
    gear.focus();
    fireEvent.click(gear);
    const dialog = screen.getByRole('dialog', { name: 'Settings' });
    expect(dialog.closest('[inert]')).toBeNull();
    expect(
      screen.getByRole('switch', { name: 'DPI bypass', hidden: true }).closest('[inert]'),
    ).toBeTruthy();
    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(gear);
    expect(gear.closest('[inert]')).toBeNull();
  });

  it('stacks the setup guide over settings and closes only the guide', async () => {
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    const settings = screen.getByRole('dialog', { name: 'Settings' });
    const guide = within(settings).getByRole('button', { name: 'Setup guide' });
    guide.focus();
    fireEvent.click(guide);
    const setup = screen.getByRole('dialog', { name: 'Setup' });
    expect(guide.closest('[inert]')).toBeTruthy();
    fireEvent.keyDown(setup, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: 'Setup' })).toBeNull();
    expect(screen.getByRole('dialog', { name: 'Settings' })).toBeTruthy();
    expect(document.activeElement).toBe(guide);
  });

  it('closes only the topmost sheet when Escape reaches the page body', async () => {
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    const settings = screen.getByRole('dialog', { name: 'Settings' });
    fireEvent.click(within(settings).getByRole('button', { name: 'Setup guide' }));
    expect(screen.getByRole('dialog', { name: 'Setup' })).toBeTruthy();

    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: 'Setup' })).toBeNull();
    expect(screen.getByRole('dialog', { name: 'Settings' }).closest('[inert]')).toBeNull();

    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: 'Settings' })).toBeNull();
  });

  it('returns focus to the gear when the control that opened a sheet is gone', async () => {
    status = async () => snapshot('stopped', { driverReady: false });
    await renderApp();
    const action = screen.getByRole('button', { name: 'Setup guide' });
    action.focus();
    fireEvent.click(action);
    expect(screen.getByRole('dialog', { name: 'Setup' })).toBeTruthy();

    // The next poll clears the notice, and its action button with it.
    status = async () => snapshot('stopped');
    await nextPoll();
    expect(action.isConnected).toBe(false);

    const done = screen.getByRole('button', { name: 'Got it' });
    done.focus();
    fireEvent.click(done);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Settings' }));
  });

  it('locks and unlocks settings when the service goes away and comes back', async () => {
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    const autoConnect = () => screen.getByRole('switch', { name: 'Start the bypass with Windows' });
    expect(autoConnect().getAttribute('aria-disabled')).toBeNull();

    status = async () => {
      throw new Error('The TairaDPI service could not be reached. Check that it is installed.');
    };
    await nextPoll();
    expect(autoConnect().getAttribute('aria-disabled')).toBe('true');
    expect(screen.getByRole('dialog', { name: 'Settings' })).toBeTruthy();

    status = async () => snapshot('stopped');
    await nextPoll();
    expect(autoConnect().getAttribute('aria-disabled')).toBeNull();
  });

  it('hides the Discord hint for the session after Tamam', async () => {
    status = async () => snapshot('running', { uptimeSeconds: 10 });
    await renderApp();
    expect(screen.getByText('If Discord is open, close and reopen it.')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    expect(screen.queryByText('If Discord is open, close and reopen it.')).toBeNull();
    await nextPoll();
    expect(screen.queryByText('If Discord is open, close and reopen it.')).toBeNull();
  });

  it('restarts after a fault from the notice', async () => {
    status = async () => snapshot('faulted');
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Restart' }));
    await settle();
    expect(call).toHaveBeenCalledWith('start_engine', undefined);
  });

  describe('measuring the network', () => {
    const tuning = (
      state: Snapshot['tuning']['state'],
      result: Snapshot['tuning']['result'] = null,
    ): Partial<Snapshot> => ({ tuning: { state, step: 0, steps: 7, result } });
    const LATER =
      'If you move to another network and the bypass stops working, you can reconfigure it in Settings.';

    it('measures on the first start and explains reconfiguring once it is done', async () => {
      await renderApp();
      status = async () => snapshot('running', tuning('running'));
      call.mockImplementationOnce(async () => snapshot('running', tuning('running')));
      fireEvent.click(screen.getByRole('switch', { name: 'DPI bypass' }));
      await settle();
      expect(screen.getByText('Tuning')).toBeTruthy();
      expect(screen.queryByRole('alertdialog')).toBeNull();

      status = async () => snapshot('running', tuning('ready', 'selected'));
      await nextPoll();
      const box = screen.getByRole('alertdialog', { name: 'Tuning complete' });
      expect(within(box).getByText(LATER)).toBeTruthy();
      const done = within(box).getByRole('button', { name: 'OK' });
      expect(document.activeElement).toBe(done);
      fireEvent.click(done);
      expect(screen.queryByRole('alertdialog')).toBeNull();
      expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Settings' }));
      await nextPoll();
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });

    it('says nothing about a measurement this window never saw', async () => {
      status = async () => snapshot('running', tuning('ready', 'selected'));
      await renderApp();
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });

    it('stays silent when the measurement is canceled', async () => {
      status = async () => snapshot('running', tuning('running'));
      await renderApp();
      status = async () => snapshot('stopped', tuning('needed'));
      await nextPoll();
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });

    it('starts again from settings, returns to the main screen and reports a failure', async () => {
      status = async () => snapshot('running');
      await renderApp();
      fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
      call.mockImplementationOnce(async () => snapshot('running', tuning('running')));
      status = async () => snapshot('running', tuning('running'));
      fireEvent.click(screen.getByRole('button', { name: 'Reconfigure' }));
      await settle();
      expect(call).toHaveBeenCalledWith('tune_engine', undefined);
      expect(screen.queryByRole('dialog')).toBeNull();
      expect(screen.getByText('Tuning')).toBeTruthy();

      status = async () => snapshot('running', tuning('ready', 'not_found'));
      await nextPoll();
      expect(screen.getByRole('alertdialog', { name: 'No working method found' })).toBeTruthy();
      fireEvent.keyDown(document.body, { key: 'Escape' });
      expect(screen.queryByRole('alertdialog')).toBeNull();
    });
  });
});
