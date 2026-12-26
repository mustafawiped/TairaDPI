import { describe, expect, it } from 'vitest';
import { flowOf } from './useFlow';

describe('packet speed in the scene', () => {
  it('rests while no connection starts, and after the counter begins again', () => {
    expect(flowOf(0, 2.5)).toBe(0.2);
    expect(flowOf(-40, 2.5)).toBe(0.2);
    expect(flowOf(5, 0)).toBe(0.2);
  });
  it('rises with the rate and stops at full speed', () => {
    const slow = flowOf(1, 2.5);
    const busy = flowOf(12, 2.5);
    expect(slow).toBeGreaterThan(0.2);
    expect(busy).toBeGreaterThan(slow);
    expect(flowOf(12 * 2.5, 2.5)).toBeCloseTo(1);
    expect(flowOf(100000, 2.5)).toBe(1);
  });
});
