import { useEffect, useRef, useState } from 'react';
import type { Snapshot } from '../bridge';

const REST = 0.2;
/** Connection starts per second that count as full speed. */
const FULL = 12;

/** 0 to 1: how many starts the engine handled per second between two snapshots. */
export function flowOf(captured: number, seconds: number): number {
  if (captured <= 0 || seconds <= 0) return REST;
  const share = Math.log1p(captured / seconds) / Math.log1p(FULL);
  return Math.min(1, REST + (1 - REST) * share);
}

/** The live speed of the packets in the scene, from the engine's own counter. */
export function useFlow(snapshot: Snapshot | null): number {
  const last = useRef<{ captured: number; at: number } | null>(null);
  const [flow, setFlow] = useState(REST);
  useEffect(() => {
    const before = last.current;
    const at = performance.now();
    if (!snapshot) {
      last.current = null;
      setFlow(REST);
      return;
    }
    last.current = { captured: snapshot.captured, at };
    if (before) setFlow(flowOf(snapshot.captured - before.captured, (at - before.at) / 1000));
  }, [snapshot]);
  return flow;
}
