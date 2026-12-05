import type { RefObject } from 'react';
import { Icon } from './Icons';
import { PowerMark } from './PowerMark';
import type { NoticeAction, View } from './view';

type Props = {
  view: View;
  onToggle: () => void;
  onOpenSettings: () => void;
  onAction: (kind: NoticeAction) => void;
  // The gear: a sheet returns focus here when the control that opened it is gone.
  gearRef?: RefObject<HTMLButtonElement | null>;
};

export function MainScreen({ view, onToggle, onOpenSettings, onAction, gearRef }: Props) {
  const { notice } = view;
  return (
    <main className="main">
      <div className="main-top">
        <button
          type="button"
          className="icon-button"
          aria-label="Ayarlar"
          ref={gearRef}
          onClick={onOpenSettings}
        >
          <Icon name="gear" />
        </button>
      </div>
      <div className="hero">
        <PowerMark
          state={view.mark}
          checked={view.checked}
          enabled={view.enabled}
          busy={view.busy}
          onToggle={onToggle}
        />
        <p className="state-word" aria-live="polite">
          {view.word}
        </p>
        <p className="state-detail">{view.detail}</p>
      </div>
      <dl className="status-list">
        {view.rows.map((row) => (
          <div key={row.label} data-tone={row.tone}>
            <dt>{row.label}</dt>
            <dd>{row.value}</dd>
          </div>
        ))}
      </dl>
      {/* Always in the page: a live region announces what is put into it, and the slot keeps one
          notice line of room so a notice coming or going moves neither the logo nor the list. */}
      <div className="notice-slot" role="status">
        {notice && (
          <div className="notice" data-tone={notice.tone}>
            <span className="notice-text">{notice.text}</span>
            {notice.action && (
              <button
                type="button"
                className="text-button"
                onClick={() => onAction(notice.action!.kind)}
              >
                {notice.action.label}
              </button>
            )}
          </div>
        )}
      </div>
    </main>
  );
}
