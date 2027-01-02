/**
 * Currency and financial number formatters (Indian Numbering System)
 */

const currencyFormatterCache = new Map<string, Intl.NumberFormat>();

/**
 * Cached integer-paise currency formatter shared across all components.
 */
export function fmtMoney(paise: number, currency = 'INR', zenMode = false): string {
  if (zenMode) return '••••••';
  const code = currency || 'INR';
  let nf = currencyFormatterCache.get(code);
  if (!nf) {
    nf = new Intl.NumberFormat('en-IN', {
      style: 'currency',
      currency: code,
      maximumFractionDigits: 0
    });
    currencyFormatterCache.set(code, nf);
  }
  return nf.format(Math.round(paise) / 100);
}

export function formatINR(val: number | null | undefined, quietMode = false): string {
  if (quietMode) return '••••••••';
  if (val === null || val === undefined || isNaN(val)) return '₹ 0';
  const isNeg = val < 0;
  const absVal = Math.round(Math.abs(val));
  const str = absVal.toString();

  if (str.length <= 3) {
    return `${isNeg ? '-' : ''}₹ ${str}`;
  }

  const lastThree = str.substring(str.length - 3);
  const otherNumbers = str.substring(0, str.length - 3);
  const formattedOther = otherNumbers.replace(/\B(?=(\d{2})+(?!\d))/g, ',');

  return `${isNeg ? '-' : ''}₹ ${formattedOther},${lastThree}`;
}

export function formatPercent(val: number | null | undefined, decimals = 1): string {
  if (val === null || val === undefined || isNaN(val)) return '--%';
  const prefix = val > 0 ? '+' : '';
  return `${prefix}${val.toFixed(decimals)}%`;
}

export function formatCompactINR(val: number | null | undefined, quietMode = false): string {
  if (quietMode) return '••••••••';
  if (val === null || val === undefined || isNaN(val)) return '₹ 0';
  const abs = Math.abs(val);
  const sign = val < 0 ? '-' : '';

  if (abs >= 10000000) {
    return `${sign}₹ ${(abs / 10000000).toFixed(2)} Cr`;
  }
  if (abs >= 100000) {
    return `${sign}₹ ${(abs / 100000).toFixed(2)} L`;
  }
  if (abs >= 1000) {
    return `${sign}₹ ${(abs / 1000).toFixed(1)} K`;
  }
  return formatINR(val, quietMode);
}

export function fmtUnits(micros: number, zenMode = false): string {
  if (zenMode) return '••••';
  return (micros / 1_000_000).toFixed(3);
}

export function fmtPct(bps: number): string {
  return `${(bps / 100).toFixed(1)}%`;
}
