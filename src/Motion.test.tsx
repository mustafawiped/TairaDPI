import { act, fireEvent, render, renderHook, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ConnectionCore, SpatialPage, useMotion } from './Motion';

function mediaQuery(reduced: boolean) {
  const query = Object.assign(new EventTarget(), { matches: reduced });
  vi.spyOn(window, 'matchMedia').mockReturnValue(query as MediaQueryList);
  return query;
}

function animationSpy() {
  const cancel = vi.fn();
  const animate = vi.fn<Element['animate']>(() => ({ cancel }) as unknown as Animation);
  Object.defineProperty(Element.prototype, 'animate', {
    configurable: true,
    writable: true,
    value: animate,
  });
  return { cancel, animate };
}

// jsdom does not implement matchMedia or the Web Animations API.
Object.defineProperty(window, 'matchMedia', {
  configurable: true,
  writable: true,
  value: () => Object.assign(new EventTarget(), { matches: false }),
});

describe('motion accessibility and idle cost', () => {
  it('respects changes to system reduced motion and the user override', () => {
    const query = mediaQuery(true);
    const removeListener = vi.spyOn(query, 'removeEventListener');
    const { result, unmount } = renderHook(useMotion);
    expect(result.current.enabled).toBe(false);
    act(() => {
      query.matches = false;
      query.dispatchEvent(new Event('change'));
    });
    expect(result.current.enabled).toBe(true);
    act(() => {
      result.current.setAllowed(false);
    });
    act(() => {
      query.matches = true;
      query.dispatchEvent(new Event('change'));
      query.matches = false;
      query.dispatchEvent(new Event('change'));
    });
    expect(result.current.enabled).toBe(false);
    unmount();
    expect(removeListener).toHaveBeenCalledWith('change', expect.any(Function));
  });

  it('creates a finite transition and cancels it when hidden or unmounted', () => {
    const { cancel, animate } = animationSpy();
    const { rerender, unmount } = render(
      <SpatialPage pageKey="overview" enabled>
        Overview
      </SpatialPage>,
    );
    expect(animate).toHaveBeenCalledTimes(1);
    const options = animate.mock.calls[0][1] as KeyframeAnimationOptions;
    expect(Number.isFinite(options.duration)).toBe(true);
    expect(options.iterations ?? 1).toBe(1);
    Object.defineProperty(document, 'hidden', { configurable: true, value: true });
    fireEvent(document, new Event('visibilitychange'));
    expect(cancel).toHaveBeenCalledTimes(1);
    rerender(
      <SpatialPage pageKey="settings" enabled>
        Settings
      </SpatialPage>,
    );
    expect(animate).toHaveBeenCalledTimes(1);
    Object.defineProperty(document, 'hidden', { configurable: true, value: false });
    rerender(
      <SpatialPage pageKey="privacy" enabled>
        Privacy
      </SpatialPage>,
    );
    expect(animate).toHaveBeenCalledTimes(2);
    unmount();
    expect(cancel).toHaveBeenCalledTimes(3);
  });

  it('does not animate with reduced motion, and disables the 3D interaction', () => {
    const { animate } = animationSpy();
    const { rerender } = render(
      <>
        <SpatialPage pageKey="overview" enabled={false}>
          Overview
        </SpatialPage>
        <ConnectionCore phase="stopped" enabled />
      </>,
    );
    const model = screen.getByRole('button', { name: '3D bağlantı modelinin katmanlarını incele' });
    fireEvent.click(model);
    expect(model.getAttribute('aria-pressed')).toBe('true');
    rerender(
      <>
        <SpatialPage pageKey="settings" enabled={false}>
          Settings
        </SpatialPage>
        <ConnectionCore phase="stopped" enabled={false} />
      </>,
    );
    expect(animate).not.toHaveBeenCalled();
    expect((model as HTMLButtonElement).disabled).toBe(true);
    expect(model.getAttribute('aria-pressed')).toBe('false');
  });
});
