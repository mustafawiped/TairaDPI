import { useEffect, useRef, type RefObject } from 'react';
import { AdvancedSettings } from './AdvancedSettings';
import { ConnectionSettings } from './ConnectionSettings';
import { linux } from './platform';
import { Sheet } from './Sheet';
import type { Engine } from './useEngine';

const number = (value: number | undefined) =>
  value === undefined ? '—' : value.toLocaleString('tr-TR');

export function SettingsSheet({
  engine,
  version,
  onClose,
  onOpenSetup,
  fallbackFocus,
}: {
  engine: Engine;
  version: string;
  onClose: () => void;
  onOpenSetup: () => void;
  fallbackFocus?: RefObject<HTMLElement | null>;
}) {
  const { snapshot, entries } = engine;
  // A save disables every control, and Chromium then drops focus to <body>. When the save
  // settles, focus goes back to the control the user was on, so keyboard users keep their place.
  // Focus that went anywhere else meanwhile stays there.
  const lastFocused = useRef<HTMLElement | null>(null);
  useEffect(() => {
    const control = lastFocused.current;
    if (engine.pending !== null || !control) return;
    if (document.activeElement && document.activeElement !== document.body) return;
    if (control.isConnected && !control.matches(':disabled')) control.focus();
  }, [engine.pending]);
  const settings = snapshot?.settings ?? null;
  const locked = snapshot === null || engine.pending !== null;
  const loginLocked = !engine.loginKnown || engine.pending !== null;
  const manualLocked = locked || settings?.method !== 'manual';
  const buffer = snapshot
    ? `${number(snapshot.pendingFlows)} / ${(snapshot.bufferedBytes / 1024).toLocaleString(
        'tr-TR',
        {
          minimumFractionDigits: 1,
          maximumFractionDigits: 1,
        },
      )} KiB`
    : '—';
  const counters: readonly (readonly [string, string])[] = [
    ['İşlenen aday', number(snapshot?.captured)],
    ['Bölünen paket', number(snapshot?.split)],
    ['İlk segmentte bölünen', number(snapshot?.firstSegment)],
    ['Birleştirilen başlangıç', number(snapshot?.reassembled)],
    ['Gönderilen sahte paket', number(snapshot?.fakeSent)],
    ['Paket hatası', number(snapshot?.errors)],
    ['Bekleyen akış / tampon', buffer],
  ];
  return (
    <Sheet
      title="Ayarlar"
      onClose={onClose}
      fallbackFocus={fallbackFocus}
      onFocus={(event) => {
        if (event.target instanceof HTMLElement) lastFocused.current = event.target;
      }}
    >
      {/* Always in the sheet so a failed save is announced. It sticks under the header, so the
          notice shows wherever the sheet is scrolled; with no error it takes no space. */}
      <div className="sheet-status" role="status">
        {engine.actionError && (
          <div className="notice" data-tone="warn">
            <span className="notice-text">{engine.actionError}</span>
            <button type="button" className="text-button" onClick={engine.dismissError}>
              Kapat
            </button>
          </div>
        )}
      </div>
      {snapshot === null && <p className="note">Yerel hizmet bağlı değil; ayarlar kilitli.</p>}
      <section className="group">
        <h3>Başlangıç</h3>
        <label className="switch-row">
          {linux ? 'Bilgisayar açılınca DPI’ı başlat' : 'Windows açılınca DPI’ı başlat'}
          <input
            type="checkbox"
            role="switch"
            className="switch"
            checked={settings?.autoConnect ?? false}
            disabled={locked}
            onChange={(event) =>
              settings && void engine.configure({ ...settings, autoConnect: event.target.checked })
            }
          />
        </label>
        <label className="switch-row">
          Oturum açılınca tepside başlat
          <input
            type="checkbox"
            role="switch"
            className="switch"
            checked={engine.launchAtLogin}
            disabled={loginLocked}
            onChange={(event) => void engine.setLogin(event.target.checked)}
          />
        </label>
        <p className="note">Pencereyi kapatınca TairaDPI tepside çalışmaya devam eder.</p>
      </section>
      <section className="group">
        <h3>Bağlantı</h3>
        <ConnectionSettings
          settings={settings}
          disabled={locked}
          onChange={(next) => void engine.configure(next)}
        />
      </section>
      <details className="details">
        <summary>Gelişmiş</summary>
        <h4>Elle profil</h4>
        {settings?.method !== 'manual' && (
          <p className="note">Bu alanlar yalnız Elle yönteminde düzenlenir.</p>
        )}
        <AdvancedSettings
          profile={settings?.manual ?? null}
          disabled={manualLocked}
          onChange={(manual) => settings && void engine.configure({ ...settings, manual })}
        />
        <h4>Sayaçlar</h4>
        <dl className="counters">
          {counters.map(([label, value]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
        <h4>Son olaylar</h4>
        {entries.length === 0 ? (
          <p className="note">Henüz olay yok.</p>
        ) : (
          <ol className="events">
            {entries.map((entry) => (
              <li key={entry.id} data-kind={entry.kind}>
                <time>{entry.time.toLocaleTimeString('tr-TR')}</time>
                <span>{entry.message}</span>
              </li>
            ))}
          </ol>
        )}
        <button
          type="button"
          className="button"
          disabled={entries.length === 0}
          onClick={engine.clearEntries}
        >
          Listeyi temizle
        </button>
        <p className="note">IP adresleri, alan adları ve paket içerikleri kaydedilmez.</p>
      </details>
      <details className="details">
        <summary>Hakkında</summary>
        <p>TairaDPI {version}</p>
        <p>
          {snapshot
            ? 'Yerel hizmet bağlı.'
            : (engine.connectionError ?? 'Yerel hizmet bağlı değil.')}
        </p>
        <ul className="privacy">
          <li>Trafik kaydı, analiz veya hesap yok.</li>
          <li>DNS koruması açıkken sorgular seçtiğin sağlayıcıya şifreli gider.</li>
          <li>TairaDPI bir VPN değildir; IP adresini gizlemez.</li>
        </ul>
        <button type="button" className="button" onClick={onOpenSetup}>
          Kurulum rehberi
        </button>
      </details>
    </Sheet>
  );
}
