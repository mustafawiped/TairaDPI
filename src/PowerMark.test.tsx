import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { PowerMark } from './PowerMark';

function renderMark() {
  const onToggle = vi.fn();
  render(<PowerMark state="off" checked={false} enabled busy={false} onToggle={onToggle} />);
  return { mark: screen.getByRole('switch', { name: 'DPI bypass' }), onToggle };
}

describe('PowerMark', () => {
  it('ignores the second click of a double-click', () => {
    const { mark, onToggle } = renderMark();
    fireEvent.click(mark, { detail: 2 });
    fireEvent.click(mark, { detail: 3 });
    expect(onToggle).not.toHaveBeenCalled();
  });

  it('toggles once for a single mouse click and once for keyboard activation', () => {
    const { mark, onToggle } = renderMark();
    fireEvent.click(mark, { detail: 1 });
    expect(onToggle).toHaveBeenCalledTimes(1);
    fireEvent.click(mark, { detail: 0 });
    expect(onToggle).toHaveBeenCalledTimes(2);
  });

  it('cancels a held Enter on key repeat but not the first press', () => {
    const { mark } = renderMark();
    expect(fireEvent.keyDown(mark, { key: 'Enter', repeat: true })).toBe(false);
    expect(fireEvent.keyDown(mark, { key: 'Enter' })).toBe(true);
  });
});
