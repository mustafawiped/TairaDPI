import { useEffect, useId, useRef, type RefObject } from 'react';
import { Button } from '@astryxdesign/core/Button';
import type { TuningResult } from './bridge';
import { useText } from './i18n/Language';

/** Says how a measurement ended, over the main screen. */
export function TuningNotice({
  result,
  onClose,
  returnFocus,
}: {
  result: TuningResult;
  onClose: () => void;
  returnFocus?: RefObject<HTMLElement | null>;
}) {
  const id = useId();
  const done = useRef<HTMLButtonElement>(null);
  const { tuned, actions } = useText();
  const { title, lines } = tuned[result];
  useEffect(() => {
    done.current?.focus();
    // Passive cleanup: the covered screen's `inert` is already gone when focus returns.
    return () => returnFocus?.current?.focus();
  }, [returnFocus]);
  useEffect(() => {
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      onClose();
    };
    document.addEventListener('keydown', escape);
    return () => document.removeEventListener('keydown', escape);
  }, [onClose]);
  return (
    <div className="notice-layer">
      <section
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby={`${id}-title`}
        aria-describedby={`${id}-text`}
      >
        <h2 id={`${id}-title`}>{title}</h2>
        <div id={`${id}-text`}>
          {lines.map((line) => (
            <p key={line}>{line}</p>
          ))}
        </div>
        <Button variant="primary" size="lg" label={actions.ok} ref={done} onClick={onClose} />
      </section>
    </div>
  );
}
