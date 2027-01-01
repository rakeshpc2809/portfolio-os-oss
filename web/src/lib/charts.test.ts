import { describe, expect, it } from 'vitest';
import { createLinearScale, monotoneLinePath } from './charts';

describe('createLinearScale', () => {
  it('maps domain to range linearly and inverts accurately', () => {
    const s = createLinearScale([0, 10], [100, 300]);
    expect(s(0)).toBe(100);
    expect(s(5)).toBe(200);
    expect(s(10)).toBe(300);
    expect(s.invert(100)).toBe(0);
    expect(s.invert(200)).toBe(5);
    expect(s.invert(300)).toBe(10);
  });

  it('handles inverted SVG y-ranges', () => {
    const y = createLinearScale([0, 100], [212, 18]);
    expect(y(0)).toBe(212);
    expect(y(100)).toBe(18);
    expect(y(50)).toBe(115);
    expect(y.invert(115)).toBe(50);
  });

  it('handles degenerate zero-span domains and ranges without NaN', () => {
    const s = createLinearScale([5, 5], [10, 30]);
    expect(s(5)).toBe(20);
    expect(s.ticks(4)).toEqual([]);
    expect(s.nice(4).domain()).toEqual([5, 5]);

    const r = createLinearScale([0, 10], [42, 42]);
    expect(r.invert(42)).toBe(5);
  });

  it('produces nice rounded domains and clean ticks', () => {
    const y = createLinearScale([0, 93], [200, 0]).nice(4);
    expect(y.domain()).toEqual([0, 100]);
    expect(y.ticks(4)).toEqual([0, 20, 40, 60, 80, 100]);

    const x = createLinearScale([0, 15], [56, 660]);
    const ticks = x.ticks(6);
    expect(ticks).toEqual([0, 2, 4, 6, 8, 10, 12, 14]);
  });
});

describe('monotoneLinePath', () => {
  it('handles 0, 1, and 2 points', () => {
    expect(monotoneLinePath([])).toBe('');
    expect(monotoneLinePath([{ x: 10, y: 20 }])).toBe('M10,20');
    expect(
      monotoneLinePath([
        { x: 10, y: 20 },
        { x: 30, y: 40 }
      ])
    ).toBe('M10,20L30,40');
  });

  it('generates smooth cubic bezier segments without NaN', () => {
    const d = monotoneLinePath([
      { x: 0, y: 100 },
      { x: 50, y: 80 },
      { x: 100, y: 30 },
      { x: 150, y: 10 }
    ]);
    expect(d.startsWith('M0,100C')).toBe(true);
    expect(d).toContain(',150,10');
    expect(d).not.toContain('NaN');
    expect(d).not.toContain('Infinity');
  });

  it('handles duplicate x values and flat extrema gracefully', () => {
    const d = monotoneLinePath([
      { x: 0, y: 10 },
      { x: 10, y: 50 },
      { x: 10, y: 50 },
      { x: 20, y: 10 }
    ]);
    expect(d).not.toContain('NaN');
    expect(d).not.toContain('Infinity');
  });
});
