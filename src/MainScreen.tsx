import type { RefObject } from 'react';
import { Button } from '@astryxdesign/core/Button';
import { IconButton } from '@astryxdesign/core/IconButton';
import { useText } from './i18n/Language';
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
  // The logo button: the light scene draws the prism where it is.
  markRef?: RefObject<HTMLButtonElement | null>;
};

export function MainScreen({ view, onToggle, onOpenSettings, onAction, gearRef, markRef }: Props) {
  const { notice, progress } = view;
  const { actions } = useText();
  return (
    <main className="main">
      <div className="main-top">
        <IconButton
          variant="ghost"
          size="lg"
          label={actions.settings}
          icon={<Icon name="gear" />}
          ref={gearRef}
          onClick={onOpenSettings}
        />
      </div>
      <PowerMark
        ref={markRef}
        state={view.mark}
        checked={view.checked}
        enabled={view.enabled}
        busy={view.busy}
        onToggle={onToggle}
      />
      <div className="headline">
        <div aria-live="polite">
          {/* A new word is a new element, so each one plays its entrance. */}
          <p className="state-word" key={view.word} data-state={view.mark}>
            {view.word}
          </p>
        </div>
        <p className="state-detail">{view.detail}</p>
        {/* One mark for each method, like the prism's seven beams. The detail says the same. */}
        <div className="progress" aria-hidden="true" data-active={progress !== null}>
          {Array.from({ length: progress?.steps ?? 7 }, (_, index) => (
            <i
              key={index}
              data-step={
                !progress || index >= progress.step
                  ? 'next'
                  : index === progress.step - 1
                    ? 'now'
                    : 'done'
              }
            />
          ))}
        </div>
      </div>
      {/* Always in the page: a live region announces what is put into it, and the slot keeps one
          notice line of room so a notice coming or going moves neither the logo nor the list. */}
      <div className="notice-slot" role="status">
        {notice && (
          <div className="notice" data-tone={notice.tone}>
            <span className="notice-text">{notice.text}</span>
            {notice.action && (
              <Button
                variant="ghost"
                size="sm"
                label={notice.action.label}
                onClick={() => onAction(notice.action!.kind)}
              />
            )}
          </div>
        )}
      </div>
      <dl className="status-list">
        {view.rows.map((row) => (
          <div key={row.label} data-tone={row.tone}>
            <dt>{row.label}</dt>
            <dd key={row.value}>{row.value}</dd>
          </div>
        ))}
      </dl>
    </main>
  );
}
