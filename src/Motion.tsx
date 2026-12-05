import { memo, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Icon } from './Icons';

export function useMotion() {
  const [allowed, setAllowed] = useState(true);
  const [systemReduced, setSystemReduced] = useState(
    () => window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  );
  useEffect(() => {
    const query = window.matchMedia('(prefers-reduced-motion: reduce)');
    const changed = () => setSystemReduced(query.matches);
    query.addEventListener('change', changed);
    return () => query.removeEventListener('change', changed);
  }, []);
  return { allowed, setAllowed, systemReduced, enabled: allowed && !systemReduced };
}

export function SpatialPage({
  pageKey,
  enabled,
  children,
}: {
  pageKey: string;
  enabled: boolean;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!enabled || !element || document.hidden || !element.animate) return;
    const animation = element.animate(
      [
        { opacity: 0.35, transform: 'perspective(1400px) translate3d(0,12px,-26px) rotateX(2deg)' },
        { opacity: 1, transform: 'perspective(1400px) translate3d(0,0,0) rotateX(0)' },
      ],
      { duration: 320, easing: 'cubic-bezier(.2,.75,.2,1)' },
    );
    const hide = () => {
      if (document.hidden) animation.cancel();
    };
    document.addEventListener('visibilitychange', hide);
    return () => {
      animation.cancel();
      document.removeEventListener('visibilitychange', hide);
    };
  }, [pageKey, enabled]);
  return (
    <div ref={ref} className="page-content" data-page={pageKey}>
      {children}
    </div>
  );
}

// Status counters do not re-render the decorative model. No timers or render loops.
export const ConnectionCore = memo(function ConnectionCore({
  phase,
  enabled,
}: {
  phase: string;
  enabled: boolean;
}) {
  const [expanded, setExpanded] = useState(false);
  useEffect(() => {
    if (!enabled) setExpanded(false);
  }, [enabled]);
  return (
    <div className={`core-scene ${phase} ${expanded ? 'expanded' : ''}`}>
      <span className="core-coordinate">TAIRA / BAĞLANTI ALANI</span>

      <button
        className="core-interaction"
        type="button"
        aria-label="Bağlantı görselinin derinliğini değiştir"
        aria-pressed={expanded}
        disabled={!enabled}
        onClick={() => setExpanded((value) => !value)}
        title="Parçacık katmanlarını açmak için tıklayın"
      >
        <div className="constellation" aria-hidden="true">
          {[0, 1, 2].map((layer) => (
            <div className={`constellation-layer depth-${layer}`} key={layer}>
              <img
                src={`/constellation/layer-${layer}.svg`}
                width="600"
                height="540"
                alt=""
                draggable={false}
              />
            </div>
          ))}
        </div>
      </button>
      <div className="core-caption">
        <span className={`core-led ${phase === 'running' ? 'active' : ''}`} />
        {phase === 'running'
          ? 'MOTOR AKTİF'
          : phase === 'faulted'
            ? 'MOTOR HATASI'
            : 'MOTOR BEKLEMEDE'}
        <span className="core-caption-divider" />
        <Icon name="layers" size={12} />
        <span>{enabled ? 'Derinliği keşfet' : 'Hareket kapalı'}</span>
      </div>
    </div>
  );
});
