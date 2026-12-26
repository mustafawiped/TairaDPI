import { useState, type RefObject } from 'react';
import { Button } from '@astryxdesign/core/Button';
import { Collapsible } from '@astryxdesign/core/Collapsible';
import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';
import { Switch } from '@astryxdesign/core/Switch';
import { AdvancedSettings } from './AdvancedSettings';
import { ConnectionSettings } from './ConnectionSettings';
import { useLanguage, type Language } from './i18n/Language';
import { Sheet } from './Sheet';
import type { Engine } from './useEngine';

// Each language is named in itself, so it is found from any other.
const languages: readonly (readonly [Language, string])[] = [
  ['en', 'English'],
  ['tr', 'Türkçe'],
];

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
  const { language, text: all, unsaved, choose } = useLanguage();
  const { settings: text, actions, locale } = all;
  const number = (value: number | undefined) =>
    value === undefined ? '—' : value.toLocaleString(locale);
  const { snapshot, entries } = engine;
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);
  const settings = snapshot?.settings ?? null;
  const locked = snapshot === null || engine.pending !== null;
  const loginLocked = !engine.loginKnown || engine.pending !== null;
  const manualLocked = locked || settings?.method !== 'manual';
  const buffer = snapshot
    ? `${number(snapshot.pendingFlows)} / ${(snapshot.bufferedBytes / 1024).toLocaleString(locale, {
        minimumFractionDigits: 1,
        maximumFractionDigits: 1,
      })} KiB`
    : '—';
  const counters: readonly (readonly [string, string])[] = [
    [text.captured, number(snapshot?.captured)],
    [text.split, number(snapshot?.split)],
    [text.firstSegment, number(snapshot?.firstSegment)],
    [text.reassembled, number(snapshot?.reassembled)],
    [text.fakeSent, number(snapshot?.fakeSent)],
    [text.errors, number(snapshot?.errors)],
    [text.pending, buffer],
  ];
  return (
    <Sheet
      title={text.title}
      onClose={onClose}
      fallbackFocus={fallbackFocus}
      status={
        // Always in the sheet so a failed save is announced. It stays under the header, so the
        // notice shows wherever the sheet is scrolled; with no error it takes no space.
        <div className="sheet-status" role="status">
          {engine.actionError && (
            <div className="notice" data-tone="warn">
              <span className="notice-text">{all.message(engine.actionError)}</span>
              <Button
                variant="ghost"
                size="sm"
                label={actions.close}
                onClick={engine.dismissError}
              />
            </div>
          )}
        </div>
      }
    >
      {snapshot === null && <p className="note">{text.locked}</p>}
      <section className="group">
        <h3>{text.startup}</h3>
        <Switch
          label={text.autoConnect}
          labelPosition="start"
          labelSpacing="spread"
          value={settings?.autoConnect ?? false}
          isDisabled={locked}
          onChange={(autoConnect) =>
            settings && void engine.configure({ ...settings, autoConnect })
          }
        />
        <Switch
          label={text.launchAtLogin}
          labelPosition="start"
          labelSpacing="spread"
          value={engine.launchAtLogin}
          isDisabled={loginLocked}
          onChange={(enabled) => void engine.setLogin(enabled)}
        />
        <p className="note">{text.tray}</p>
      </section>
      <section className="group">
        <h3>{text.connection}</h3>
        <ConnectionSettings
          settings={settings}
          disabled={locked}
          tuning={snapshot?.tuning.state === 'running'}
          onChange={(next) => void engine.configure(next)}
          onTune={() => {
            // Progress and the result show on the main screen.
            void engine.tune();
            onClose();
          }}
        />
      </section>
      <section className="group">
        <h3>{text.language}</h3>
        <SegmentedControl
          label={text.language}
          layout="fill"
          value={language}
          onChange={(value) => value !== language && choose(value as Language)}
        >
          {languages.map(([value, name]) => (
            <SegmentedControlItem key={value} value={value} label={name} />
          ))}
        </SegmentedControl>
        {unsaved && (
          <p className="note" role="status">
            {text.languageNotSaved}
          </p>
        )}
      </section>
      <Collapsible trigger={text.advanced} isOpen={advancedOpen} onOpenChange={setAdvancedOpen}>
        <div className="fold">
          <h4>{text.manualProfile}</h4>
          {settings?.method !== 'manual' && <p className="note">{text.manualOnly}</p>}
          <AdvancedSettings
            profile={settings?.manual ?? null}
            disabled={manualLocked}
            onChange={(manual) => settings && void engine.configure({ ...settings, manual })}
          />
          <h4>{text.counters}</h4>
          <dl className="counters">
            {counters.map(([label, value]) => (
              <div key={label}>
                <dt>{label}</dt>
                <dd>{value}</dd>
              </div>
            ))}
          </dl>
          <h4>{text.events}</h4>
          {entries.length === 0 ? (
            <p className="note">{text.noEvents}</p>
          ) : (
            <ol className="events">
              {entries.map((entry) => (
                <li key={entry.id} data-kind={entry.kind}>
                  <time>{entry.time.toLocaleTimeString(locale)}</time>
                  <span>{all.message(entry.message)}</span>
                </li>
              ))}
            </ol>
          )}
          <Button
            label={text.clear}
            isDisabled={entries.length === 0}
            onClick={engine.clearEntries}
          />
          <p className="note">{text.eventPrivacy}</p>
        </div>
      </Collapsible>
      <Collapsible trigger={text.about} isOpen={aboutOpen} onOpenChange={setAboutOpen}>
        <div className="fold">
          <p>TairaDPI {version}</p>
          <p>
            {snapshot
              ? text.connected
              : engine.connectionError
                ? all.message(engine.connectionError)
                : text.disconnected}
          </p>
          <ul className="privacy">
            {text.privacy.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
          <Button label={actions.setup} onClick={onOpenSetup} />
        </div>
      </Collapsible>
    </Sheet>
  );
}
