import { fireEvent, render } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { Sheet } from './Sheet';

describe('Sheet', () => {
  it('closes on Escape after focus has fallen to the page body', () => {
    const onClose = vi.fn();
    render(
      <Sheet title="Settings" onClose={onClose}>
        <p>Content</p>
      </Sheet>,
    );
    // Chromium drops focus to the body when the focused control becomes disabled.
    (document.activeElement as HTMLElement).blur();
    expect(document.activeElement).toBe(document.body);
    fireEvent.keyDown(document.body, { key: 'Enter' });
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('leaves an Escape that another handler already took, and takes the ones it handles', () => {
    const onClose = vi.fn();
    const claim = (event: KeyboardEvent) => {
      if (event.key === 'Escape') event.preventDefault();
    };
    document.addEventListener('keydown', claim, true);
    try {
      render(
        <Sheet title="Settings" onClose={onClose}>
          <p>Content</p>
        </Sheet>,
      );
      fireEvent.keyDown(document.body, { key: 'Escape' });
      expect(onClose).not.toHaveBeenCalled();
    } finally {
      document.removeEventListener('keydown', claim, true);
    }
    // The handled key is marked taken, so a sheet below this one leaves it alone.
    expect(fireEvent.keyDown(document.body, { key: 'Escape' })).toBe(false);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('ignores Escape on the page body while it sits under an inert ancestor', () => {
    const onClose = vi.fn();
    render(
      <div inert>
        <Sheet title="Settings" onClose={onClose}>
          <p>Content</p>
        </Sheet>
      </div>,
    );
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(onClose).not.toHaveBeenCalled();
  });
});
