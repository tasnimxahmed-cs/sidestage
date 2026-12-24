import { scales } from "./scale";

/**
 * Draws the shape of the EQ using the standard textbook filters. The mixer's own
 * filters are not published, so this is a close guide and not a measurement.
 */

export interface Band {
  type: number;
  frequency: number;
  gain: number;
  q: number;
}

const SAMPLE_RATE = 48000;

type Coefficients = [b0: number, b1: number, b2: number, a0: number, a1: number, a2: number];

function coefficients({ type, frequency, gain, q }: Band): Coefficients {
  const a = 10 ** (gain / 40);
  const w = (2 * Math.PI * Math.min(frequency, SAMPLE_RATE * 0.49)) / SAMPLE_RATE;
  const cos = Math.cos(w);
  // Only bells use the width. Shelves and cuts are drawn at their neutral slope.
  const isBell = type === 2 || type === 3;
  const alpha = Math.sin(w) / (2 * (isBell ? q : Math.SQRT1_2));
  const slope = 2 * Math.sqrt(a) * alpha;
  switch (type) {
    case 0:
      return [(1 + cos) / 2, -(1 + cos), (1 + cos) / 2, 1 + alpha, -2 * cos, 1 - alpha];
    case 5:
      return [(1 - cos) / 2, 1 - cos, (1 - cos) / 2, 1 + alpha, -2 * cos, 1 - alpha];
    case 1:
      return [
        a * (a + 1 - (a - 1) * cos + slope),
        2 * a * (a - 1 - (a + 1) * cos),
        a * (a + 1 - (a - 1) * cos - slope),
        a + 1 + (a - 1) * cos + slope,
        -2 * (a - 1 + (a + 1) * cos),
        a + 1 + (a - 1) * cos - slope,
      ];
    case 4:
      return [
        a * (a + 1 + (a - 1) * cos + slope),
        -2 * a * (a - 1 + (a + 1) * cos),
        a * (a + 1 + (a - 1) * cos - slope),
        a + 1 - (a - 1) * cos + slope,
        2 * (a - 1 - (a + 1) * cos),
        a + 1 - (a - 1) * cos - slope,
      ];
    default:
      return [1 + alpha * a, -2 * cos, 1 - alpha * a, 1 + alpha / a, -2 * cos, 1 - alpha / a];
  }
}

/** Response in dB at each frequency. */
export function response(bands: Band[], frequencies: number[]): number[] {
  const filters = bands.map(coefficients);
  return frequencies.map((frequency) => {
    // Written with sin² so that low frequencies stay precise.
    const s = Math.sin((Math.PI * frequency) / SAMPLE_RATE) ** 2;
    const power = (x0: number, x1: number, x2: number) =>
      (x0 + x1 + x2) ** 2 - 4 * (x0 * x1 + 4 * x0 * x2 + x1 * x2) * s + 16 * x0 * x2 * s * s;
    return filters.reduce((total, [b0, b1, b2, a0, a1, a2]) => {
      const ratio = Math.max(power(b0, b1, b2), 1e-12) / Math.max(power(a0, a1, a2), 1e-12);
      return total + 10 * Math.log10(ratio);
    }, 0);
  });
}

export function curvePath(bands: Band[], width: number, height: number, points = 96): string {
  const positions = Array.from({ length: points + 1 }, (_, i) => i / points);
  const levels = response(bands, positions.map(scales.eqFrequency.toUnit));
  return positions
    .map((position, i) => {
      const y = height / 2 - ((levels[i] ?? 0) / 18) * (height / 2);
      return `${i ? "L" : "M"}${(position * width).toFixed(1)} ${Math.min(height + 20, Math.max(-20, y)).toFixed(1)}`;
    })
    .join("");
}
