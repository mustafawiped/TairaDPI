import type { Snapshot } from './bridge';
import { providerName } from './status';
import type { Pending } from './useEngine';

export type Tone = 'plain' | 'good' | 'warn';
export type MarkState = 'off' | 'busy' | 'on' | 'problem';
export type NoticeAction = 'dismissError' | 'setup' | 'restart' | 'settings' | 'dismissHint';
export type Notice = {
  text: string;
  tone: 'warn' | 'hint';
  action: { label: string; kind: NoticeAction } | null;
};
export type Row = { label: string; value: string; tone: Tone };
export type ViewInput = {
  desktop: boolean;
  snapshot: Snapshot | null;
  connectionError: string | null;
  actionError: string | null;
  pending: Pending;
  hintDismissed: boolean;
};
export type View = {
  word: string;
  detail: string;
  mark: MarkState;
  checked: boolean; // aria-checked
  enabled: boolean; // whether the logo button can be clicked
  busy: boolean; // true only while pending is start or stop
  rows: [Row, Row, Row];
  notice: Notice | null;
};

const HINT_SECONDS = 300;
const SETUP = { label: 'Kurulum rehberi', kind: 'setup' } as const;

export function uptimeText(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return 'Az önce açıldı';
  if (minutes < 60) return `${minutes} dk’dır çalışıyor`;
  return `${Math.floor(minutes / 60)} sa ${minutes % 60} dk’dır çalışıyor`;
}

type Headline = Pick<View, 'word' | 'detail' | 'mark'>;

function headline(input: ViewInput): Headline {
  const { desktop, snapshot, connectionError, pending } = input;
  if (!desktop)
    return {
      word: 'Önizleme',
      detail: 'Motor denetimi TairaDPI.exe içinde çalışır.',
      mark: 'off',
    };
  if (pending === 'start')
    return { word: 'Açılıyor', detail: 'Birkaç saniye sürer.', mark: 'busy' };
  if (pending === 'stop')
    return { word: 'Kapanıyor', detail: 'Birkaç saniye sürer.', mark: 'busy' };
  if (!snapshot) {
    if (connectionError) return { word: 'Hizmet yok', detail: connectionError, mark: 'problem' };
    return { word: 'Bağlanıyor', detail: 'Yerel hizmet aranıyor.', mark: 'off' };
  }
  if (snapshot.phase === 'faulted')
    return { word: 'Hata', detail: 'Motor durdu; paket yakalama kapalı.', mark: 'problem' };
  if (snapshot.phase === 'running')
    return { word: 'Açık', detail: uptimeText(snapshot.uptimeSeconds), mark: 'on' };
  if (!snapshot.driverReady)
    return { word: 'Kapalı', detail: 'Sürücü dosyaları doğrulanamadı.', mark: 'problem' };
  return { word: 'Kapalı', detail: 'Açmak için işarete tıkla.', mark: 'off' };
}

function rows(input: ViewInput): [Row, Row, Row] {
  const { snapshot, pending } = input;
  const labels = ['Engel aşma', 'DNS koruması', 'Yöntem'] as const;
  if (!snapshot) {
    return labels.map((label) => ({ label, value: '—', tone: 'plain' as const })) as [
      Row,
      Row,
      Row,
    ];
  }
  const running = snapshot.phase === 'running';

  let engine: Row;
  if (running) engine = { label: labels[0], value: 'Çalışıyor', tone: 'good' };
  else if (pending === 'start') engine = { label: labels[0], value: 'Açılıyor', tone: 'plain' };
  else engine = { label: labels[0], value: 'Kapalı', tone: 'plain' };

  let dns: Row = { label: labels[1], value: 'Kapalı', tone: 'plain' };
  if (running && snapshot.settings.dns !== 'off') {
    switch (snapshot.dns.state) {
      case 'protected':
        dns = {
          label: labels[1],
          value: `${providerName(snapshot.settings.dns)} ile`,
          tone: 'good',
        };
        break;
      case 'fallback':
        dns = { label: labels[1], value: 'Yedek yolda', tone: 'warn' };
        break;
      case 'unprotected':
        dns = { label: labels[1], value: 'Korumasız', tone: 'warn' };
        break;
      case 'faulted':
        dns = { label: labels[1], value: 'Başlamadı', tone: 'warn' };
        break;
      case 'off':
        break;
    }
  }

  const method: Row = {
    label: labels[2],
    value: snapshot.settings.method === 'manual' ? 'Elle' : 'Otomatik',
    tone: 'plain',
  };
  return [engine, dns, method];
}

function notice(input: ViewInput): Notice | null {
  const { desktop, snapshot, connectionError, actionError, hintDismissed } = input;
  const warn = (text: string, action: Notice['action'] = null): Notice => ({
    text,
    tone: 'warn',
    action,
  });

  if (actionError) return warn(actionError, { label: 'Kapat', kind: 'dismissError' });
  if (desktop && !snapshot && connectionError)
    return warn('TairaDPI’ın çalışması için yerel hizmet gerekir.', SETUP);
  if (snapshot && !snapshot.driverReady && snapshot.phase !== 'running')
    return warn('Hizmeti yeniden kurman gerekebilir.', SETUP);
  if (snapshot?.phase === 'faulted')
    return warn(snapshot.message ?? 'Motor bir hata bildirdi.', {
      label: 'Yeniden başlat',
      kind: 'restart',
    });

  if (snapshot?.phase === 'running' && snapshot.settings.dns !== 'off') {
    const provider = providerName(snapshot.settings.dns);
    switch (snapshot.dns.state) {
      case 'faulted':
        return warn('DNS koruması başlatılamadı.', { label: 'Ayarlar', kind: 'settings' });
      case 'unprotected':
        return warn(`${provider} yanıt vermiyor; ağının DNS’i kullanılıyor.`);
      case 'fallback':
        return warn(`${provider} şifresiz UDP ile soruluyor.`);
      case 'protected':
        if (snapshot.uptimeSeconds < HINT_SECONDS && !hintDismissed)
          return {
            text: 'Discord açıksa kapatıp yeniden aç.',
            tone: 'hint',
            action: { label: 'Tamam', kind: 'dismissHint' },
          };
        break;
      case 'off':
        break;
    }
  }

  if (snapshot?.phase === 'stopped' && snapshot.message)
    return { text: snapshot.message, tone: 'hint', action: null };
  if (!desktop) return { text: 'Geliştirme görünümü.', tone: 'hint', action: SETUP };
  return null;
}

export function view(input: ViewInput): View {
  const { desktop, snapshot, pending } = input;
  return {
    ...headline(input),
    checked: snapshot?.phase === 'running',
    enabled:
      desktop &&
      snapshot !== null &&
      pending === null &&
      (snapshot.phase === 'running' || snapshot.driverReady),
    busy: pending === 'start' || pending === 'stop',
    rows: rows(input),
    notice: notice(input),
  };
}
