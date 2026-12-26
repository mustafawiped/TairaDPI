import { describe, expect, it } from 'vitest';
import { en } from './i18n/en';
import { tr } from './i18n/tr';
import type { Snapshot } from './bridge';
import { uptimeText, view, type ViewInput } from './view';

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

const values = (v: ReturnType<typeof view>) => v.rows.map((row) => row.value);

describe('view', () => {
  it('shows the preview outside the desktop app', () => {
    const v = view(input(null, { desktop: false }));
    expect(v.word).toBe('Preview');
    expect(v.detail).toBe('The engine is controlled inside TairaDPI.exe.');
    expect(v.mark).toBe('off');
    expect(v.enabled).toBe(false);
    expect(values(v)).toEqual(['—', '—', '—']);
    expect(v.notice).toEqual({
      text: 'Development view.',
      tone: 'hint',
      action: { label: 'Setup guide', kind: 'setup' },
    });
  });

  it('waits for the first status', () => {
    const v = view(input(null));
    expect(v.word).toBe('Connecting');
    expect(v.detail).toBe('Looking for the local service.');
    expect(v.mark).toBe('off');
    expect(values(v)).toEqual(['—', '—', '—']);
    expect(v.rows.every((row) => row.tone === 'plain')).toBe(true);
    expect(v.notice).toBeNull();
    expect(v.enabled).toBe(false);
  });

  it('explains a missing service', () => {
    const v = view(input(null, { connectionError: 'The TairaDPI service is not installed.' }));
    expect(v.word).toBe('No service');
    expect(v.detail).toBe('The TairaDPI service is not installed.');
    expect(v.mark).toBe('problem');
    expect(v.enabled).toBe(false);
    expect(v.notice).toEqual({
      text: 'TairaDPI needs its local service to work.',
      tone: 'warn',
      action: { label: 'Setup guide', kind: 'setup' },
    });
  });

  it('offers start when stopped', () => {
    const v = view(input(snap('stopped')));
    expect(v.word).toBe('Off');
    expect(v.detail).toBe('Click the mark to turn it on.');
    expect(v.mark).toBe('off');
    expect(v.enabled).toBe(true);
    expect(v.checked).toBe(false);
    expect(values(v)).toEqual(['Off', 'Off', 'Automatic']);
    expect(v.notice).toBeNull();
  });

  it('blocks start without the driver', () => {
    const v = view(input(snap('stopped', { driverReady: false })));
    expect(v.word).toBe('Off');
    expect(v.detail).toBe('The driver files could not be verified.');
    expect(v.mark).toBe('problem');
    expect(v.enabled).toBe(false);
    expect(v.notice?.text).toBe('You may need to reinstall the service.');
    expect(v.notice?.action?.kind).toBe('setup');
  });

  it('shows transitional words only for start and stop', () => {
    const starting = view(input(snap('stopped'), { pending: 'start' }));
    expect(starting.word).toBe('Starting');
    expect(starting.detail).toBe('This takes a few seconds.');
    expect(starting.busy).toBe(true);
    expect(starting.enabled).toBe(false);
    expect(starting.mark).toBe('busy');
    expect(starting.rows[0].value).toBe('Starting');

    const stopping = view(input(snap('running'), { pending: 'stop' }));
    expect(stopping.word).toBe('Stopping');
    expect(stopping.checked).toBe(true);
    expect(stopping.busy).toBe(true);
    expect(stopping.enabled).toBe(false);
    expect(stopping.mark).toBe('busy');

    const saving = view(input(snap('stopped'), { pending: 'settings' }));
    expect(saving.word).toBe('Off');
    expect(saving.busy).toBe(false);
    expect(saving.enabled).toBe(false);
  });

  it('describes a running engine', () => {
    const v = view(input(snap('running', { uptimeSeconds: 5040 })));
    expect(v.word).toBe('On');
    expect(v.detail).toBe('On for 1 h 24 min');
    expect(v.mark).toBe('on');
    expect(v.checked).toBe(true);
    expect(v.enabled).toBe(true);
    expect(v.rows).toEqual([
      { label: 'Bypass', value: 'Running', tone: 'good' },
      { label: 'DNS protection', value: 'Via Cloudflare', tone: 'good' },
      { label: 'Method', value: 'Automatic', tone: 'plain' },
    ]);
    expect(v.notice).toBeNull();
  });

  it.each([
    [
      'fallback',
      'On fallback',
      'warn',
      { text: 'Cloudflare is asked over unencrypted UDP.', tone: 'warn', action: null },
    ],
    [
      'unprotected',
      'Unprotected',
      'warn',
      {
        text: 'Cloudflare is not answering; your network’s DNS is in use.',
        tone: 'warn',
        action: null,
      },
    ],
    [
      'faulted',
      'Did not start',
      'warn',
      {
        text: 'DNS protection could not start.',
        tone: 'warn',
        action: { label: 'Settings', kind: 'settings' },
      },
    ],
    ['off', 'Off', 'plain', null],
  ] as const)('maps running DNS state %s', (state, value, tone, notice) => {
    const v = view(
      input(
        snap('running', {
          uptimeSeconds: 600,
          dns: { state, answered: 0, fallback: 0, passed: 0 },
        }),
      ),
    );
    expect(v.rows[1]).toEqual({ label: 'DNS protection', value, tone });
    expect(v.notice).toEqual(notice);
  });

  it('shows DNS as off when the setting is off', () => {
    const base = snap('running', { uptimeSeconds: 10 });
    const v = view(input({ ...base, settings: { ...base.settings, dns: 'off' } }));
    expect(v.rows[1]).toEqual({ label: 'DNS protection', value: 'Off', tone: 'plain' });
    expect(v.notice).toBeNull();
  });

  it('offers restart after a fault', () => {
    const v = view(input(snap('faulted', { message: 'Paket yakalama durdu.' })));
    expect(v.word).toBe('Error');
    expect(v.detail).toBe('The engine stopped; packet capture is off.');
    expect(v.mark).toBe('problem');
    expect(v.enabled).toBe(true);
    expect(v.notice).toEqual({
      text: 'Paket yakalama durdu.',
      tone: 'warn',
      action: { label: 'Restart', kind: 'restart' },
    });
    expect(view(input(snap('faulted'))).notice?.text).toBe('The engine reported an error.');
  });

  it('puts an action error first', () => {
    const v = view(input(snap('faulted'), { actionError: 'The service did not answer in time.' }));
    expect(v.notice).toEqual({
      text: 'The service did not answer in time.',
      tone: 'warn',
      action: { label: 'Close', kind: 'dismissError' },
    });
  });

  it('shows the Discord hint for the first five minutes until dismissed', () => {
    expect(view(input(snap('running', { uptimeSeconds: 299 }))).notice).toEqual({
      text: 'If Discord is open, close and reopen it.',
      tone: 'hint',
      action: { label: 'OK', kind: 'dismissHint' },
    });
    expect(view(input(snap('running', { uptimeSeconds: 300 }))).notice).toBeNull();
    expect(
      view(input(snap('running', { uptimeSeconds: 10 }), { hintDismissed: true })).notice,
    ).toBeNull();
  });

  it('passes a stopped service message as a hint', () => {
    expect(view(input(snap('stopped', { message: 'Ayarlar kaydedildi.' }))).notice).toEqual({
      text: 'Ayarlar kaydedildi.',
      tone: 'hint',
      action: null,
    });
  });

  it('names the manual method', () => {
    const base = snap('stopped');
    const v = view(input({ ...base, settings: { ...base.settings, method: 'manual' } }));
    expect(v.rows[2].value).toBe('Manual');
  });
});

describe('uptimeText', () => {
  it.each([
    [59, 'Just turned on'],
    [60, 'On for 1 min'],
    [3599, 'On for 59 min'],
    [3600, 'On for 1 h 0 min'],
    [5040, 'On for 1 h 24 min'],
  ])('formats %i seconds of uptime', (seconds, text) => {
    expect(uptimeText(seconds, en)).toBe(text);
  });

  it('follows a measurement and lets it be stopped', () => {
    const tuning = { state: 'running', step: 0, steps: 7, result: null } as const;
    const measuring = view(input(snap('running', { tuning })));
    expect(measuring.word).toBe('Tuning');
    expect(measuring.detail).toBe('Measuring your network; 30 s at most.');
    expect(measuring.mark).toBe('busy');
    expect(measuring.enabled).toBe(true);
    // No advice to restart Discord while the method is still open.
    expect(measuring.notice).toBeNull();
    const trying = view(input(snap('running', { tuning: { ...tuning, step: 3 } })));
    expect(trying.detail).toBe('Trying method 3 of 7.');
  });

  it('offers a measurement when the engine runs without one', () => {
    const tuning = { state: 'needed', step: 0, steps: 7, result: null } as const;
    const snapshot = snap('running', { tuning });
    expect(view(input(snapshot)).notice).toEqual({
      text: 'The method is not tuned to this network.',
      tone: 'hint',
      action: { label: 'Tune', kind: 'tune' },
    });
    const manual = { ...snapshot, settings: { ...snapshot.settings, method: 'manual' as const } };
    expect(view(input(manual)).notice?.action?.kind).toBe('dismissHint');
    expect(view(input(snap('stopped', { tuning }))).notice).toBeNull();
  });
});

describe('in Turkish', () => {
  it('translates its own words and the messages of the service', () => {
    const missing = view(
      input(null, { connectionError: 'The TairaDPI service is not installed.' }),
      tr,
    );
    expect(missing.word).toBe('Hizmet yok');
    expect(missing.detail).toBe('TairaDPI hizmeti kurulu değil.');
    expect(missing.notice?.action?.label).toBe('Kurulum rehberi');
    expect(view(input(snap('running', { uptimeSeconds: 5040 })), tr).detail).toBe(
      '1 sa 24 dk’dır çalışıyor',
    );
  });
});
