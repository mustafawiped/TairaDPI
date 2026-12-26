import type { Snapshot } from './bridge';
import { en, type Text } from './i18n/en';
import { providerName } from './status';
import type { Pending } from './useEngine';

export type Tone = 'plain' | 'good' | 'warn';
export type MarkState = 'off' | 'busy' | 'on' | 'problem';
export type NoticeAction =
  'dismissError' | 'setup' | 'restart' | 'settings' | 'dismissHint' | 'tune';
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
  // The method being measured; step 0 is the first look at the network.
  progress: { step: number; steps: number } | null;
  rows: [Row, Row, Row];
  notice: Notice | null;
};

const HINT_SECONDS = 300;

export function uptimeText(seconds: number, { details }: Text): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return details.justStarted;
  if (minutes < 60) return details.minutes(minutes);
  return details.hours(Math.floor(minutes / 60), minutes % 60);
}

function tuningText({ step, steps }: Snapshot['tuning'], { details }: Text): string {
  return step === 0 ? details.measuring : details.trying(step, steps);
}

type Headline = Pick<View, 'word' | 'detail' | 'mark'>;

function headline(input: ViewInput, text: Text): Headline {
  const { words, details } = text;
  const { desktop, snapshot, connectionError, pending } = input;
  if (!desktop)
    return {
      word: words.preview,
      detail: details.preview,
      mark: 'off',
    };
  if (pending === 'start' || pending === 'tune')
    return { word: words.starting, detail: details.moment, mark: 'busy' };
  if (pending === 'stop') return { word: words.stopping, detail: details.moment, mark: 'busy' };
  if (!snapshot) {
    if (connectionError)
      return { word: words.noService, detail: text.message(connectionError), mark: 'problem' };
    return { word: words.connecting, detail: details.connecting, mark: 'off' };
  }
  if (snapshot.phase === 'faulted')
    return { word: words.error, detail: details.faulted, mark: 'problem' };
  if (snapshot.phase === 'running' && snapshot.tuning.state === 'running')
    return { word: words.tuning, detail: tuningText(snapshot.tuning, text), mark: 'busy' };
  if (snapshot.phase === 'running')
    return { word: words.on, detail: uptimeText(snapshot.uptimeSeconds, text), mark: 'on' };
  if (!snapshot.driverReady) return { word: words.off, detail: details.driver, mark: 'problem' };
  return { word: words.off, detail: details.off, mark: 'off' };
}

function rows(input: ViewInput, { rows: text }: Text): [Row, Row, Row] {
  const { snapshot, pending } = input;
  const labels = [text.bypass, text.dns, text.method] as const;
  if (!snapshot) {
    return labels.map((label) => ({ label, value: '—', tone: 'plain' as const })) as [
      Row,
      Row,
      Row,
    ];
  }
  const running = snapshot.phase === 'running';

  let engine: Row;
  if (running) engine = { label: labels[0], value: text.running, tone: 'good' };
  else if (pending === 'start') engine = { label: labels[0], value: text.starting, tone: 'plain' };
  else engine = { label: labels[0], value: text.off, tone: 'plain' };

  let dns: Row = { label: labels[1], value: text.off, tone: 'plain' };
  if (running && snapshot.settings.dns !== 'off') {
    switch (snapshot.dns.state) {
      case 'protected':
        dns = {
          label: labels[1],
          value: text.via(providerName(snapshot.settings.dns)),
          tone: 'good',
        };
        break;
      case 'fallback':
        dns = { label: labels[1], value: text.fallback, tone: 'warn' };
        break;
      case 'unprotected':
        dns = { label: labels[1], value: text.unprotected, tone: 'warn' };
        break;
      case 'faulted':
        dns = { label: labels[1], value: text.faulted, tone: 'warn' };
        break;
      case 'off':
        break;
    }
  }

  const method: Row = {
    label: labels[2],
    value: snapshot.settings.method === 'manual' ? text.manual : text.auto,
    tone: 'plain',
  };
  return [engine, dns, method];
}

/** The engine started with Windows, or a measurement found nothing: Auto runs the default. */
function needsTuning({ phase, settings, tuning }: Snapshot): boolean {
  return phase === 'running' && settings.method === 'auto' && tuning.state === 'needed';
}

function notice(input: ViewInput, text: Text): Notice | null {
  const { notices, actions } = text;
  const setup = { label: actions.setup, kind: 'setup' } as const;
  const { desktop, snapshot, connectionError, actionError, hintDismissed } = input;
  const warn = (message: string, action: Notice['action'] = null): Notice => ({
    text: message,
    tone: 'warn',
    action,
  });

  if (actionError)
    return warn(text.message(actionError), { label: actions.close, kind: 'dismissError' });
  if (desktop && !snapshot && connectionError) return warn(notices.service, setup);
  if (snapshot && !snapshot.driverReady && snapshot.phase !== 'running')
    return warn(notices.reinstall, setup);
  if (snapshot?.phase === 'faulted')
    return warn(snapshot.message ? text.message(snapshot.message) : notices.faulted, {
      label: actions.restart,
      kind: 'restart',
    });

  // Restarting Discord makes sense once the method is settled.
  const tuning = snapshot?.phase === 'running' && snapshot.tuning.state === 'running';
  if (snapshot?.phase === 'running' && snapshot.settings.dns !== 'off') {
    const provider = providerName(snapshot.settings.dns);
    switch (snapshot.dns.state) {
      case 'faulted':
        return warn(notices.dnsFaulted, { label: actions.settings, kind: 'settings' });
      case 'unprotected':
        return warn(notices.dnsUnprotected(provider));
      case 'fallback':
        return warn(notices.dnsFallback(provider));
      case 'protected':
        if (needsTuning(snapshot) || tuning) break;
        if (snapshot.uptimeSeconds < HINT_SECONDS && !hintDismissed)
          return {
            text: notices.discord,
            tone: 'hint',
            action: { label: actions.ok, kind: 'dismissHint' },
          };
        break;
      case 'off':
        break;
    }
  }

  if (snapshot && needsTuning(snapshot))
    return {
      text: notices.untuned,
      tone: 'hint',
      action: { label: actions.tune, kind: 'tune' },
    };
  if (snapshot?.phase === 'stopped' && snapshot.message)
    return { text: text.message(snapshot.message), tone: 'hint', action: null };
  if (!desktop) return { text: notices.development, tone: 'hint', action: setup };
  return null;
}

export function view(input: ViewInput, text: Text = en): View {
  const { desktop, snapshot, pending } = input;
  return {
    ...headline(input, text),
    checked: snapshot?.phase === 'running',
    enabled:
      desktop &&
      snapshot !== null &&
      pending === null &&
      (snapshot.phase === 'running' || snapshot.driverReady),
    busy: pending === 'start' || pending === 'stop' || pending === 'tune',
    progress:
      snapshot?.phase === 'running' && snapshot.tuning.state === 'running'
        ? { step: snapshot.tuning.step, steps: snapshot.tuning.steps }
        : null,
    rows: rows(input, text),
    notice: notice(input, text),
  };
}
