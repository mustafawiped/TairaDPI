import { act, renderHook } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Snapshot } from './bridge';
import { useEngine } from './useEngine';

const { call } = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('./bridge', () => ({
  desktop: true,
  call,
  errorText: (error: unknown) => (error instanceof Error ? error.message : String(error)),
}));

function snapshot(phase: Snapshot['phase']): Snapshot {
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
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((accept, fail) => {
    resolve = accept;
    reject = fail;
  });
  return { promise, resolve, reject };
}

const statusCalls = () => call.mock.calls.filter(([command]) => command === 'get_snapshot');

async function settle() {
  await act(async () => {});
}

async function visibility(hidden: boolean) {
  await act(async () => {
    Object.defineProperty(document, 'hidden', { configurable: true, value: hidden });
    document.dispatchEvent(new Event('visibilitychange'));
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  call.mockReset();
  call.mockImplementation(async (command: string) => {
    if (command === 'get_launch_at_login') return false;
    if (command === 'get_snapshot') return snapshot('stopped');
    throw new Error(`Unexpected command: ${command}`);
  });
});

describe('useEngine service state', () => {
  it.each([
    { initial: 'stopped', changed: 'running', command: 'start_engine' },
    { initial: 'running', changed: 'stopped', command: 'stop_engine' },
  ] as const)(
    'ignores an older status response after $command succeeds',
    async ({ initial, changed, command }) => {
      const stale = deferred<Snapshot>();
      let calls = 0;
      call.mockImplementation(async (requested: string) => {
        if (requested === 'get_launch_at_login') return false;
        if (requested === command) return snapshot(changed);
        if (requested === 'get_snapshot') return ++calls === 2 ? stale.promise : snapshot(initial);
        throw new Error(`Unexpected command: ${requested}`);
      });
      const { result } = renderHook(useEngine);
      await settle();
      expect(result.current.snapshot?.phase).toBe(initial);

      let polling!: Promise<void>;
      act(() => {
        polling = result.current.refresh();
      });
      await act(async () => {
        await result.current.toggle();
      });
      expect(result.current.snapshot?.phase).toBe(changed);
      expect(result.current.busy).toBe(false);
      await act(async () => {
        stale.resolve(snapshot(initial));
        await polling;
      });
      expect(result.current.snapshot?.phase).toBe(changed);
      expect(call).toHaveBeenCalledWith(command, undefined);
    },
  );

  it('discards an older polling failure after starting the engine', async () => {
    const stale = deferred<Snapshot>();
    call.mockImplementation(async (command: string) => {
      if (command === 'get_launch_at_login') return false;
      if (command === 'start_engine') return snapshot('running');
      return stale.promise;
    });
    const { result } = renderHook(useEngine);
    await settle();
    await act(async () => {
      await result.current.toggle();
    });
    await act(async () => {
      stale.reject(new Error('Old request timed out'));
    });
    expect(result.current.snapshot?.phase).toBe('running');
    expect(result.current.connectionError).toBeNull();
  });

  it('clears a running snapshot on disconnect and recovers on a later status', async () => {
    let available = true;
    call.mockImplementation(async (command: string) => {
      if (command === 'get_launch_at_login') return false;
      if (!available) throw new Error('Service disconnected');
      return snapshot('running');
    });
    const { result } = renderHook(useEngine);
    await settle();
    expect(result.current.snapshot?.phase).toBe('running');
    available = false;
    await act(async () => {
      await result.current.refresh();
    });
    expect(result.current.snapshot).toBeNull();
    expect(result.current.connectionError).toBe('Service disconnected');
    await act(async () => {
      await result.current.refresh();
    });
    expect(
      result.current.entries.filter((entry) => entry.message === 'Service disconnected'),
    ).toHaveLength(1);
    available = true;
    await act(async () => {
      await result.current.refresh();
    });
    expect(result.current.snapshot?.phase).toBe('running');
    expect(result.current.connectionError).toBeNull();
  });

  it('resets busy after a rejected action and allows a later retry', async () => {
    const rejected = deferred<Snapshot>();
    let attempts = 0;
    let state = snapshot('stopped');
    call.mockImplementation(async (command: string) => {
      if (command === 'get_launch_at_login') return false;
      if (command === 'start_engine') {
        if (++attempts === 1) return rejected.promise;
        state = snapshot('running');
      }
      return state;
    });
    const { result } = renderHook(useEngine);
    await settle();
    let action!: Promise<void>;
    act(() => {
      action = result.current.toggle();
    });
    expect(result.current.busy).toBe(true);
    // A second click while the operation is pending must not duplicate IPC.
    await act(async () => {
      await result.current.toggle();
    });
    expect(attempts).toBe(1);
    await act(async () => {
      rejected.reject(new Error('Driver unavailable'));
      await action;
    });
    expect(result.current.busy).toBe(false);
    expect(result.current.actionError).toBe('Driver unavailable');
    await act(async () => {
      await result.current.toggle();
    });
    expect(attempts).toBe(2);
    expect(result.current.snapshot?.phase).toBe('running');
    expect(result.current.actionError).toBeNull();
  });
});

describe('useEngine pending action', () => {
  it('reports the pending start and clears it when it settles', async () => {
    const start = deferred<Snapshot>();
    call.mockImplementation(async (command: string) => {
      if (command === 'get_launch_at_login') return false;
      if (command === 'start_engine') return start.promise;
      return snapshot('stopped');
    });
    const { result } = renderHook(useEngine);
    await settle();
    expect(result.current.pending).toBeNull();
    let done!: Promise<void>;
    act(() => {
      done = result.current.toggle();
    });
    expect(result.current.pending).toBe('start');
    expect(result.current.busy).toBe(true);
    await act(async () => {
      start.resolve(snapshot('running'));
      await done;
    });
    expect(result.current.pending).toBeNull();
    expect(result.current.busy).toBe(false);
  });

  it('reports a pending stop for a running engine', async () => {
    const stop = deferred<Snapshot>();
    call.mockImplementation(async (command: string) => {
      if (command === 'get_launch_at_login') return false;
      if (command === 'stop_engine') return stop.promise;
      return snapshot('running');
    });
    const { result } = renderHook(useEngine);
    await settle();
    let done!: Promise<void>;
    act(() => {
      done = result.current.toggle();
    });
    expect(result.current.pending).toBe('stop');
    await act(async () => {
      stop.reject(new Error('x'));
      await done;
    });
    expect(result.current.pending).toBeNull();
  });

  it.each([
    ['configure', 'save_settings', 'settings'],
    ['setLogin', 'set_launch_at_login', 'login'],
  ] as const)('marks %s as pending while %s runs', async (method, command, pending) => {
    const running = deferred<unknown>();
    call.mockImplementation(async (requested: string) => {
      if (requested === 'get_launch_at_login') return false;
      if (requested === command) return running.promise;
      return snapshot('stopped');
    });
    const { result } = renderHook(useEngine);
    await settle();
    let done!: Promise<void>;
    act(() => {
      done =
        method === 'configure'
          ? result.current.configure(snapshot('stopped').settings)
          : result.current.setLogin(true);
    });
    expect(result.current.pending).toBe(pending);
    await act(async () => {
      running.resolve(method === 'configure' ? snapshot('stopped') : true);
      await done;
    });
    expect(result.current.pending).toBeNull();
  });
});

describe('useEngine polling budget', () => {
  it('pauses while hidden, resumes immediately and stops after unmount', async () => {
    const { unmount } = renderHook(useEngine);
    await settle();
    expect(statusCalls()).toHaveLength(1);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2500);
    });
    expect(statusCalls()).toHaveLength(2);
    await visibility(true);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(30_000);
    });
    expect(statusCalls()).toHaveLength(2);
    await visibility(false);
    expect(statusCalls()).toHaveLength(3);
    unmount();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(30_000);
    });
    expect(statusCalls()).toHaveLength(3);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('does not poll when launched into the tray until the window becomes visible', async () => {
    Object.defineProperty(document, 'hidden', { configurable: true, value: true });
    renderHook(useEngine);
    await settle();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(30_000);
    });
    expect(statusCalls()).toHaveLength(0);
    await visibility(false);
    expect(statusCalls()).toHaveLength(1);
  });

  it('does not overlap a slow poll when visibility repeatedly changes', async () => {
    const slow = deferred<Snapshot>();
    let calls = 0;
    call.mockImplementation(async (command: string) => {
      if (command === 'get_launch_at_login') return false;
      return ++calls === 1 ? slow.promise : snapshot('stopped');
    });
    renderHook(useEngine);
    await visibility(true);
    await visibility(false);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(30_000);
    });
    expect(statusCalls()).toHaveLength(1);
    await act(async () => {
      slow.resolve(snapshot('stopped'));
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2500);
    });
    expect(statusCalls()).toHaveLength(2);
  });
});
