// @refresh reset
import { useCallback, useEffect, useRef, useState } from 'react';
import { call, desktop, errorText, type Settings, type Snapshot } from './bridge';

export type Entry = { id: number; time: Date; message: string; kind: 'info' | 'success' | 'error' };
export type Pending = 'start' | 'stop' | 'settings' | 'login' | null;
const PENDING_BY_COMMAND: Record<string, Exclude<Pending, null>> = {
  start_engine: 'start',
  stop_engine: 'stop',
  save_settings: 'settings',
  set_launch_at_login: 'login',
};
export function useEngine() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [connectionError, setConnectionError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<Pending>(null);
  const [launchAtLogin, setLaunchAtLogin] = useState(false);
  const [loginKnown, setLoginKnown] = useState(false);
  const [entries, setEntries] = useState<Entry[]>([]);
  const serial = useRef(0);
  const operation = useRef(false);
  const pollingRequest = useRef(false);
  const generation = useRef(0);
  const lastPhase = useRef<string | null>(null);
  const log = useCallback((message: string, kind: Entry['kind'] = 'info') => {
    const entry = { id: ++serial.current, time: new Date(), message, kind };
    setEntries((previous) => [entry, ...previous].slice(0, 50));
  }, []);

  const accept = useCallback(
    (value: Snapshot) => {
      setSnapshot(value);
      setConnectionError(null);
      if (lastPhase.current !== value.phase) {
        const message =
          value.phase === 'running'
            ? 'DPI motoru çalışıyor.'
            : value.phase === 'faulted'
              ? 'Motor bir hata bildirdi; paket yakalama kapatıldı.'
              : 'Yerel hizmet bağlı. DPI motoru kapalı.';
        log(message, value.phase === 'faulted' ? 'error' : 'success');
        lastPhase.current = value.phase;
      }
    },
    [log],
  );

  const refresh = useCallback(async () => {
    if (!desktop || operation.current || pollingRequest.current) return;
    pollingRequest.current = true;
    const current = generation.current;
    try {
      const value = await call<Snapshot>('get_snapshot');
      if (current === generation.current) accept(value);
    } catch (error) {
      if (current !== generation.current) return;
      const message = errorText(error);
      setSnapshot(null);
      setConnectionError(message);
      if (lastPhase.current !== 'unavailable') {
        log(message, 'error');
        lastPhase.current = 'unavailable';
      }
    } finally {
      pollingRequest.current = false;
    }
  }, [accept, log]);

  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;
    let polling = false;
    let timer: ReturnType<typeof setTimeout>;
    // Recursive timeout prevents overlapping polls. Hidden windows do not poll.
    const poll = async () => {
      if (cancelled || polling || document.hidden) return;
      polling = true;
      try {
        await refresh();
      } finally {
        polling = false;
        if (!cancelled && !document.hidden) timer = setTimeout(poll, 2500);
      }
    };
    const visible = () => {
      clearTimeout(timer);
      if (!document.hidden) void poll();
    };
    void poll();
    document.addEventListener('visibilitychange', visible);
    void call<boolean>('get_launch_at_login')
      .then((value) => {
        if (!cancelled) {
          setLaunchAtLogin(value);
          setLoginKnown(true);
        }
      })
      .catch((error) => {
        if (!cancelled) setActionError(errorText(error));
      });
    return () => {
      cancelled = true;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', visible);
      generation.current++;
    };
  }, [refresh]);

  const act = async (command: string, args?: Record<string, unknown>, success?: string) => {
    if (operation.current) return;
    operation.current = true;
    generation.current++;
    setBusy(true);
    setPending(PENDING_BY_COMMAND[command] ?? null);
    setActionError(null);
    try {
      if (command === 'set_launch_at_login') {
        setLaunchAtLogin(await call<boolean>(command, args));
        setLoginKnown(true);
      } else {
        accept(await call<Snapshot>(command, args));
      }
      if (success) log(success, 'success');
    } catch (error) {
      const message = errorText(error);
      setActionError(message);
      log(message, 'error');
    } finally {
      operation.current = false;
      setBusy(false);
      setPending(null);
      await refresh();
    }
  };

  return {
    snapshot,
    connectionError,
    actionError,
    busy,
    pending,
    launchAtLogin,
    loginKnown,
    entries,
    refresh,
    toggle: () => act(snapshot?.phase === 'running' ? 'stop_engine' : 'start_engine'),
    configure: (settings: Settings) =>
      act('save_settings', { settings }, 'Motor ayarları kaydedildi.'),
    setLogin: (enabled: boolean) =>
      act(
        'set_launch_at_login',
        { enabled },
        enabled
          ? 'Arayüz oturum başlangıcına eklendi.'
          : 'Arayüz oturum başlangıcından kaldırıldı.',
      ),
    clearEntries: () => setEntries([]),
    dismissError: () => setActionError(null),
  };
}
export type Engine = ReturnType<typeof useEngine>;
