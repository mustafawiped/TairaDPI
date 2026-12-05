import type { MarkState } from './view';

type Props = {
  state: MarkState;
  checked: boolean;
  enabled: boolean;
  busy: boolean;
  onToggle: () => void;
};

// The four faces carry no fill: the stylesheet colors them by data-state.
export function PowerMark({ state, checked, enabled, busy, onToggle }: Props) {
  return (
    <button
      type="button"
      role="switch"
      className="power-mark"
      data-state={state}
      aria-checked={checked}
      aria-label="DPI aşma"
      aria-disabled={enabled ? undefined : 'true'}
      aria-busy={busy ? 'true' : undefined}
      // A start settles in tens of milliseconds, so a later click of a double-click would send
      // the opposite command. detail is 1 for a single click and 0 for keyboard activation.
      onClick={(event) => {
        if (enabled && event.detail <= 1) onToggle();
      }}
      // Chromium clicks the button again on every Enter key repeat; a held Enter toggles once.
      onKeyDown={(event) => {
        if (event.repeat && event.key === 'Enter') event.preventDefault();
      }}
    >
      <svg viewBox="0 0 64 64" aria-hidden="true">
        <path className="face-main" d="M4 10h56L32 58z" />
        <path className="face-left" d="m4 10 28 48V27z" />
        <path className="face-right" d="m32 27 28-17-28 48z" />
        <path className="face-t" d="M17 19h30l-4 7h-7v20l-8-14v-6h-7z" />
      </svg>
    </button>
  );
}
