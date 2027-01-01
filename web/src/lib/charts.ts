export interface LinearScale {
  (value: number): number;
  invert(value: number): number;
  ticks(count?: number): number[];
  nice(count?: number): LinearScale;
  domain(): [number, number];
  range(): [number, number];
}

function niceStep(span: number, count: number): number {
  if (count <= 0 || span === 0 || !Number.isFinite(span)) return 0;
  const raw = Math.abs(span) / Math.max(1, count);
  const power = Math.floor(Math.log10(raw));
  const unit = 10 ** power;
  const err = raw / unit;
  let factor = 1;
  if (err >= Math.SQRT2 * 5) factor = 10;
  else if (err >= Math.sqrt(10)) factor = 5;
  else if (err >= Math.SQRT2) factor = 2;
  return factor * unit;
}

export function createLinearScale(
  domain: readonly [number, number],
  range: readonly [number, number]
): LinearScale {
  const [d0, d1] = domain;
  const [r0, r1] = range;
  const dSpan = d1 - d0;
  const rSpan = r1 - r0;

  const scale = ((value: number): number => {
    if (dSpan === 0) return (r0 + r1) / 2;
    return r0 + ((value - d0) / dSpan) * rSpan;
  }) as LinearScale;

  scale.invert = (value: number): number => {
    if (rSpan === 0) return (d0 + d1) / 2;
    return d0 + ((value - r0) / rSpan) * dSpan;
  };

  scale.ticks = (count = 5): number[] => {
    if (count <= 0 || d0 === d1 || !Number.isFinite(dSpan)) return [];
    const reverse = d1 < d0;
    const min = reverse ? d1 : d0;
    const max = reverse ? d0 : d1;
    const step = niceStep(max - min, count);
    if (step === 0 || !Number.isFinite(step)) return [];
    const start = Math.ceil(min / step);
    const stop = Math.floor(max / step);
    const n = stop - start + 1;
    if (n <= 0) return [];
    const out: number[] = new Array(n);
    for (let i = 0; i < n; i++) {
      // Round away tiny IEEE-754 artifacts like 0.30000000000000004.
      const v = (start + i) * step;
      out[reverse ? n - 1 - i : i] = Math.abs(v) < step * 1e-12 ? 0 : Number(v.toPrecision(12));
    }
    return out;
  };

  scale.nice = (count = 5): LinearScale => {
    if (d0 === d1 || !Number.isFinite(dSpan)) return createLinearScale([d0, d1], [r0, r1]);
    let lo = d0;
    let hi = d1;
    const reverse = hi < lo;
    if (reverse) [lo, hi] = [hi, lo];
    const step = niceStep(hi - lo, count);
    if (step > 0 && Number.isFinite(step)) {
      lo = Math.floor(lo / step) * step;
      hi = Math.ceil(hi / step) * step;
    }
    return createLinearScale(reverse ? [hi, lo] : [lo, hi], [r0, r1]);
  };

  scale.domain = (): [number, number] => [d0, d1];
  scale.range = (): [number, number] => [r0, r1];

  return scale;
}

export interface Point2D {
  x: number;
  y: number;
}

function fmt(n: number): string {
  return Number.isFinite(n) ? `${Math.round(n * 100) / 100}` : '0';
}

/**
 * Generates an SVG path string using monotone cubic Hermite interpolation in X
 * (Fritsch-Carlson / Steffen tangents, matching d3-shape's curveMonotoneX).
 * Implemented with pure functions and no prototype mutation so it works under
 * `Object.freeze(Object.prototype)` (Tauri `freezePrototype: true`).
 */
export function monotoneLinePath(points: readonly Point2D[]): string {
  const n = points.length;
  if (n === 0) return '';
  if (n === 1) return `M${fmt(points[0].x)},${fmt(points[0].y)}`;
  if (n === 2) {
    return `M${fmt(points[0].x)},${fmt(points[0].y)}L${fmt(points[1].x)},${fmt(points[1].y)}`;
  }

  const h = new Array<number>(n - 1);
  const s = new Array<number>(n - 1);
  for (let i = 0; i < n - 1; i++) {
    const dx = points[i + 1].x - points[i].x;
    h[i] = dx;
    s[i] = dx === 0 ? 0 : (points[i + 1].y - points[i].y) / dx;
  }

  const t = new Array<number>(n);
  for (let i = 1; i < n - 1; i++) {
    const s0 = s[i - 1];
    const s1 = s[i];
    if (s0 * s1 <= 0) {
      t[i] = 0;
    } else {
      const h0 = h[i - 1];
      const h1 = h[i];
      const p = (s0 * h1 + s1 * h0) / (h0 + h1);
      t[i] =
        (Math.sign(s0) + Math.sign(s1)) *
        Math.min(Math.abs(s0), Math.abs(s1), 0.5 * Math.abs(p));
    }
  }
  t[0] = h[0] ? (3 * s[0] - t[1]) / 2 : t[1];
  t[n - 1] = h[n - 2] ? (3 * s[n - 2] - t[n - 2]) / 2 : t[n - 2];

  const parts: string[] = [`M${fmt(points[0].x)},${fmt(points[0].y)}`];
  for (let i = 0; i < n - 1; i++) {
    const p0 = points[i];
    const p1 = points[i + 1];
    const dx = h[i] / 3;
    const c1x = p0.x + dx;
    const c1y = p0.y + dx * t[i];
    const c2x = p1.x - dx;
    const c2y = p1.y - dx * t[i + 1];
    parts.push(`C${fmt(c1x)},${fmt(c1y)},${fmt(c2x)},${fmt(c2y)},${fmt(p1.x)},${fmt(p1.y)}`);
  }
  return parts.join('');
}
