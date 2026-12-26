import type { RefObject } from 'react';
import { Button } from '@astryxdesign/core/Button';
import { useText } from './i18n/Language';
import { Sheet } from './Sheet';

export function SetupSheet({
  onClose,
  fallbackFocus,
}: {
  onClose: () => void;
  fallbackFocus?: RefObject<HTMLElement | null>;
}) {
  const text = useText().setup;
  return (
    <Sheet title={text.title} onClose={onClose} fallbackFocus={fallbackFocus}>
      <p>{text.intro}</p>
      <ol className="steps">
        {text.steps.map((step) => (
          <li key={step.title}>
            <strong>{step.title}</strong>
            <p>{step.text}</p>
            {step.code && <code>{step.code}</code>}
          </li>
        ))}
      </ol>
      <p className="note">{text.source}</p>
      <Button variant="primary" label={text.done} onClick={onClose} />
    </Sheet>
  );
}
