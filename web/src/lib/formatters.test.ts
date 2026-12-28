import { describe, expect, it } from 'vitest';
import { formatCompactINR, formatINR, formatPercent } from './formatters';

describe('formatters', () => {
  it('formats INR across zero, negative, thousands, lakhs, crores, and invalid values', () => {
    expect(formatINR(0)).toBe('₹ 0');
    expect(formatINR(950)).toBe('₹ 950');
    expect(formatINR(12345)).toBe('₹ 12,345');
    expect(formatINR(1234567)).toBe('₹ 12,34,567');
    expect(formatINR(-54321)).toBe('-₹ 54,321');
    expect(formatINR(null)).toBe('₹ 0');
    expect(formatINR(undefined)).toBe('₹ 0');
    expect(formatINR(Number.NaN)).toBe('₹ 0');
  });

  it('masks INR values when quietMode is true', () => {
    expect(formatINR(123456, true)).toBe('••••••••');
    expect(formatCompactINR(12345678, true)).toBe('••••••••');
  });

  it('formats compact INR cleanly', () => {
    expect(formatCompactINR(0)).toBe('₹ 0');
    expect(formatCompactINR(500)).toBe('₹ 500');
    expect(formatCompactINR(1500)).toBe('₹ 1.5 K');
    expect(formatCompactINR(250000)).toBe('₹ 2.50 L');
    expect(formatCompactINR(32500000)).toBe('₹ 3.25 Cr');
    expect(formatCompactINR(-250000)).toBe('-₹ 2.50 L');
    expect(formatCompactINR(null)).toBe('₹ 0');
    expect(formatCompactINR(Number.NaN)).toBe('₹ 0');
  });

  it('formats percentages with sign and fallback', () => {
    expect(formatPercent(12.34)).toBe('+12.3%');
    expect(formatPercent(-4.56, 2)).toBe('-4.56%');
    expect(formatPercent(0)).toBe('0.0%');
    expect(formatPercent(null)).toBe('--%');
    expect(formatPercent(undefined)).toBe('--%');
    expect(formatPercent(Number.NaN)).toBe('--%');
  });
});
