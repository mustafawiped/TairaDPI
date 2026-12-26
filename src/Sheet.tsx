import {
  useEffect,
  useId,
  useRef,
  useState,
  type FocusEventHandler,
  type ReactNode,
  type RefObject,
} from 'react';
import { IconButton } from '@astryxdesign/core/IconButton';
import { useText } from './i18n/Language';
import { Icon } from './Icons';

export function Sheet({
  title,
  onClose,
  fallbackFocus,
  onFocus,
  status,
  children,
}: {
  title: string;
  onClose: () => void;
  // Takes focus on close when the control that opened the sheet is no longer in the page.
  fallbackFocus?: RefObject<HTMLElement | null>;
  // Runs whenever focus moves to the sheet or to anything inside it.
  onFocus?: FocusEventHandler<HTMLElement>;
  // Stays between the header and the scrolling part.
  status?: ReactNode;
  children: ReactNode;
}) {
  const id = useId();
  const { actions } = useText();
  const dialog = useRef<HTMLElement>(null);
  const back = useRef<HTMLButtonElement>(null);
  // Captured during the first render, before the sheet's own autofocus can move focus.
  const [opener] = useState(() => document.activeElement as HTMLElement | null);
  useEffect(() => {
    back.current?.focus();
    // Passive cleanup: the covered screen's `inert` is already gone when focus returns.
    // The opener can be gone by then, such as a notice action whose notice went away.
    return () => {
      const target = opener?.isConnected ? opener : fallbackFocus?.current;
      target?.focus();
    };
  }, [opener, fallbackFocus]);
  // Listen on the document: focus falls to <body> when the focused control becomes disabled.
  // A sheet under an inert layer ignores the key, so one Escape closes only the topmost sheet.
  // The sheet that closes marks the key as taken, so a sheet below never closes on it too,
  // whatever order the listeners run in.
  useEffect(() => {
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      if (dialog.current?.closest('[inert]')) return;
      event.preventDefault();
      onClose();
    };
    document.addEventListener('keydown', escape);
    return () => document.removeEventListener('keydown', escape);
  }, [onClose]);
  return (
    <section
      ref={dialog}
      className="sheet"
      role="dialog"
      aria-modal="true"
      aria-labelledby={id}
      tabIndex={-1}
      onFocus={onFocus}
    >
      <header className="sheet-head">
        <IconButton
          variant="ghost"
          size="lg"
          label={actions.back}
          icon={<Icon name="back" />}
          ref={back}
          onClick={onClose}
        />
        <h2 className="sheet-title" id={id}>
          {title}
        </h2>
      </header>
      {status}
      <div className="sheet-body">{children}</div>
    </section>
  );
}
