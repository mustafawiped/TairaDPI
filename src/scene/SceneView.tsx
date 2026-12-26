import { useEffect, useRef, useState, type RefObject } from 'react';
import { createScene, type Scene, type SceneState } from './scene';

/** The prism's side and its middle, as parts of the logo's square drawing. */
const SIDE = 56 / 64;
const MIDDLE = 26 / 64;
/** Where the prism waits while a sheet is open: on the line under the sheet's header. */
const DOCK = { right: 34, top: 58, side: 30 };
/** New canvases to try after the graphics driver restarts. */
const RETRIES = 3;

type Props = SceneState & {
  /** The logo button. The prism stands where the button is. */
  anchor: RefObject<HTMLElement | null>;
  docked: boolean;
  /** Whether the scene draws the logo; otherwise the button shows its own. */
  onLive: (live: boolean) => void;
};

/** The light behind the whole window. It repeats what the text says, so it has no name. */
export function SceneView({ mark, step, flow, anchor, docked, onLive }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const scene = useRef<Scene | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    const made =
      attempt <= RETRIES
        ? createScene(canvas.current!, () => setAttempt((value) => value + 1))
        : null;
    scene.current = made;
    onLive(made !== null);
    return () => {
      made?.dispose();
      scene.current = null;
    };
  }, [attempt, onLive]);

  useEffect(() => {
    scene.current?.show({ mark, step, flow });
  }, [mark, step, flow, attempt]);

  useEffect(() => {
    const button = anchor.current;
    if (!button) return;
    const place = () => {
      if (docked) {
        scene.current?.place(window.innerWidth - DOCK.right, DOCK.top, DOCK.side, true);
        return;
      }
      // The layout position: the layer around the button may still be growing back.
      let left = -window.scrollX;
      let top = -window.scrollY;
      for (let at: Element | null = button; at instanceof HTMLElement; at = at.offsetParent) {
        left += at.offsetLeft;
        top += at.offsetTop;
      }
      scene.current?.place(
        left + button.offsetWidth / 2,
        top + button.offsetHeight * MIDDLE,
        button.offsetWidth * SIDE,
        false,
      );
    };
    const point = (event: PointerEvent) =>
      scene.current?.point(
        (event.clientX / window.innerWidth) * 2 - 1,
        (event.clientY / window.innerHeight) * 2 - 1,
      );
    const enter = () => scene.current?.hover(true);
    const leave = () => {
      scene.current?.hover(false);
      scene.current?.press(false);
    };
    const down = () => scene.current?.press(true);
    const up = () => scene.current?.press(false);
    place();
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, { passive: true });
    window.addEventListener('pointermove', point, { passive: true });
    button.addEventListener('pointerenter', enter);
    button.addEventListener('pointerleave', leave);
    button.addEventListener('pointerdown', down);
    button.addEventListener('pointerup', up);
    return () => {
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', place);
      window.removeEventListener('pointermove', point);
      button.removeEventListener('pointerenter', enter);
      button.removeEventListener('pointerleave', leave);
      button.removeEventListener('pointerdown', down);
      button.removeEventListener('pointerup', up);
    };
  }, [anchor, docked, attempt]);

  return <canvas key={attempt} ref={canvas} className="scene" aria-hidden="true" />;
}
