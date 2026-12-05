import { describe, expect, it } from 'vitest';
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
    expect(v.word).toBe('Önizleme');
    expect(v.detail).toBe('Motor denetimi TairaDPI.exe içinde çalışır.');
    expect(v.mark).toBe('off');
    expect(v.enabled).toBe(false);
    expect(values(v)).toEqual(['—', '—', '—']);
    expect(v.notice).toEqual({
      text: 'Geliştirme görünümü.',
      tone: 'hint',
      action: { label: 'Kurulum rehberi', kind: 'setup' },
    });
  });

  it('waits for the first status', () => {
    const v = view(input(null));
    expect(v.word).toBe('Bağlanıyor');
    expect(v.detail).toBe('Yerel hizmet aranıyor.');
    expect(v.mark).toBe('off');
    expect(values(v)).toEqual(['—', '—', '—']);
    expect(v.rows.every((row) => row.tone === 'plain')).toBe(true);
    expect(v.notice).toBeNull();
    expect(v.enabled).toBe(false);
  });

  it('explains a missing service', () => {
    const v = view(input(null, { connectionError: 'TairaDPI hizmeti kurulu değil.' }));
    expect(v.word).toBe('Hizmet yok');
    expect(v.detail).toBe('TairaDPI hizmeti kurulu değil.');
    expect(v.mark).toBe('problem');
    expect(v.enabled).toBe(false);
    expect(v.notice).toEqual({
      text: 'TairaDPI’ın çalışması için yerel hizmet gerekir.',
      tone: 'warn',
      action: { label: 'Kurulum rehberi', kind: 'setup' },
    });
  });

  it('offers start when stopped', () => {
    const v = view(input(snap('stopped')));
    expect(v.word).toBe('Kapalı');
    expect(v.detail).toBe('Açmak için işarete tıkla.');
    expect(v.mark).toBe('off');
    expect(v.enabled).toBe(true);
    expect(v.checked).toBe(false);
    expect(values(v)).toEqual(['Kapalı', 'Kapalı', 'Otomatik']);
    expect(v.notice).toBeNull();
  });

  it('blocks start without the driver', () => {
    const v = view(input(snap('stopped', { driverReady: false })));
    expect(v.word).toBe('Kapalı');
    expect(v.detail).toBe('Sürücü dosyaları doğrulanamadı.');
    expect(v.mark).toBe('problem');
    expect(v.enabled).toBe(false);
    expect(v.notice?.text).toBe('Hizmeti yeniden kurman gerekebilir.');
    expect(v.notice?.action?.kind).toBe('setup');
  });

  it('shows transitional words only for start and stop', () => {
    const starting = view(input(snap('stopped'), { pending: 'start' }));
    expect(starting.word).toBe('Açılıyor');
    expect(starting.detail).toBe('Birkaç saniye sürer.');
    expect(starting.busy).toBe(true);
    expect(starting.enabled).toBe(false);
    expect(starting.mark).toBe('busy');
    expect(starting.rows[0].value).toBe('Açılıyor');

    const stopping = view(input(snap('running'), { pending: 'stop' }));
    expect(stopping.word).toBe('Kapanıyor');
    expect(stopping.checked).toBe(true);
    expect(stopping.busy).toBe(true);
    expect(stopping.enabled).toBe(false);
    expect(stopping.mark).toBe('busy');

    const saving = view(input(snap('stopped'), { pending: 'settings' }));
    expect(saving.word).toBe('Kapalı');
    expect(saving.busy).toBe(false);
    expect(saving.enabled).toBe(false);
  });

  it('describes a running engine', () => {
    const v = view(input(snap('running', { uptimeSeconds: 5040 })));
    expect(v.word).toBe('Açık');
    expect(v.detail).toBe('1 sa 24 dk’dır çalışıyor');
    expect(v.mark).toBe('on');
    expect(v.checked).toBe(true);
    expect(v.enabled).toBe(true);
    expect(v.rows).toEqual([
      { label: 'Engel aşma', value: 'Çalışıyor', tone: 'good' },
      { label: 'DNS koruması', value: 'Cloudflare ile', tone: 'good' },
      { label: 'Yöntem', value: 'Otomatik', tone: 'plain' },
    ]);
    expect(v.notice).toBeNull();
  });

  it.each([
    [
      'fallback',
      'Yedek yolda',
      'warn',
      { text: 'Cloudflare şifresiz UDP ile soruluyor.', tone: 'warn', action: null },
    ],
    [
      'unprotected',
      'Korumasız',
      'warn',
      { text: 'Cloudflare yanıt vermiyor; ağının DNS’i kullanılıyor.', tone: 'warn', action: null },
    ],
    [
      'faulted',
      'Başlamadı',
      'warn',
      {
        text: 'DNS koruması başlatılamadı.',
        tone: 'warn',
        action: { label: 'Ayarlar', kind: 'settings' },
      },
    ],
    ['off', 'Kapalı', 'plain', null],
  ] as const)('maps running DNS state %s', (state, value, tone, notice) => {
    const v = view(
      input(
        snap('running', {
          uptimeSeconds: 600,
          dns: { state, answered: 0, fallback: 0, passed: 0 },
        }),
      ),
    );
    expect(v.rows[1]).toEqual({ label: 'DNS koruması', value, tone });
    expect(v.notice).toEqual(notice);
  });

  it('shows DNS as off when the setting is off', () => {
    const base = snap('running', { uptimeSeconds: 10 });
    const v = view(input({ ...base, settings: { ...base.settings, dns: 'off' } }));
    expect(v.rows[1]).toEqual({ label: 'DNS koruması', value: 'Kapalı', tone: 'plain' });
    expect(v.notice).toBeNull();
  });

  it('offers restart after a fault', () => {
    const v = view(input(snap('faulted', { message: 'Paket yakalama durdu.' })));
    expect(v.word).toBe('Hata');
    expect(v.detail).toBe('Motor durdu; paket yakalama kapalı.');
    expect(v.mark).toBe('problem');
    expect(v.enabled).toBe(true);
    expect(v.notice).toEqual({
      text: 'Paket yakalama durdu.',
      tone: 'warn',
      action: { label: 'Yeniden başlat', kind: 'restart' },
    });
    expect(view(input(snap('faulted'))).notice?.text).toBe('Motor bir hata bildirdi.');
  });

  it('puts an action error first', () => {
    const v = view(input(snap('faulted'), { actionError: 'Hizmet yanıtı zaman aşımına uğradı.' }));
    expect(v.notice).toEqual({
      text: 'Hizmet yanıtı zaman aşımına uğradı.',
      tone: 'warn',
      action: { label: 'Kapat', kind: 'dismissError' },
    });
  });

  it('shows the Discord hint for the first five minutes until dismissed', () => {
    expect(view(input(snap('running', { uptimeSeconds: 299 }))).notice).toEqual({
      text: 'Discord açıksa kapatıp yeniden aç.',
      tone: 'hint',
      action: { label: 'Tamam', kind: 'dismissHint' },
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
    expect(v.rows[2].value).toBe('Elle');
  });
});

describe('uptimeText', () => {
  it.each([
    [59, 'Az önce açıldı'],
    [60, '1 dk’dır çalışıyor'],
    [3599, '59 dk’dır çalışıyor'],
    [3600, '1 sa 0 dk’dır çalışıyor'],
    [5040, '1 sa 24 dk’dır çalışıyor'],
  ])('formats %i seconds of uptime', (seconds, text) => {
    expect(uptimeText(seconds)).toBe(text);
  });
});
