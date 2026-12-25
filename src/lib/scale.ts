/** Converts between the mixer's 0..1 positions and the units people read. */

export const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

/** The mixer's fader law: four straight segments from -90 dB to +10 dB. */
export function faderToDb(position: number): number {
  const p = clamp(position, 0, 1);
  if (p >= 0.5) return 40 * p - 30;
  if (p >= 0.25) return 80 * p - 50;
  if (p >= 0.0625) return 160 * p - 70;
  return 480 * p - 90;
}

export function dbToFader(db: number): number {
  if (db >= 10) return 1;
  if (db >= -10) return (db + 30) / 40;
  if (db >= -30) return (db + 50) / 80;
  if (db >= -60) return (db + 70) / 160;
  if (db > -90) return (db + 90) / 480;
  return 0;
}

export function formatDb(db: number): string {
  if (db <= -90) return "-∞";
  const rounded = Math.abs(db) < 0.05 ? 0 : db;
  // Half steps such as -10.5 have to stay visible.
  const text = rounded >= -60 ? rounded.toFixed(1) : rounded.toFixed(0);
  return rounded > 0 ? `+${text}` : text;
}

/** Accepts "-6", "+3 dB", "-7,5", "off" and "-inf". Returns undefined for anything else. */
export function parseDb(text: string): number | undefined {
  const cleaned = text.trim().toLowerCase().replace(/\s*db$/, "").replace("−", "-").replace(",", ".");
  if (["off", "-inf", "-∞", "inf"].includes(cleaned)) return -90;
  if (!/^[+-]?\d+(\.\d+)?$/.test(cleaned)) return undefined;
  return clamp(Number(cleaned), -90, 10);
}

export interface Scale {
  toUnit(position: number): number;
  toPosition(unit: number): number;
  format(unit: number): string;
  /** The unit of a time, so that both "1.5 s" and "1500 ms" can be typed. */
  time?: "ms" | "s";
  /** How far one key press or step button moves, in the scale's own unit. */
  step?: number;
  /** How many positions the mixer has. It rounds anything in between. */
  steps?: number;
}

/**
 * The position for a typed value: "2.5k", "2k5", "300 ms", "1.5 s", "-7,5". Anything out of range
 * goes to the nearest end. Undefined if it is not a number.
 */
export function parseUnit(scale: Scale, text: string): number | undefined {
  const cleaned = text.trim().toLowerCase().replaceAll("−", "-").replaceAll(",", ".").replace(/\s+/g, "");
  if (["off", "-inf", "-∞"].includes(cleaned)) return scale.toPosition(-Infinity) || 0;
  // The mixer's own files write 2.5 kHz as 2k5.
  const [, whole, tail, unit = ""] = /^([+-]?\d*\.?\d+)(?:k(\d+))?([a-z%°×:]*)$/.exec(cleaned) ?? [];
  if (whole === undefined) return undefined;
  const number = Number(tail ? `${whole}.${tail}` : whole);
  if (!Number.isFinite(number)) return undefined;
  const ends = [scale.toUnit(0), scale.toUnit(1)];
  const [min, max] = [Math.min(...ends), Math.max(...ends)];
  let factor = 1;
  if (tail || unit.startsWith("k") || (unit === "s" && scale.time === "ms")) factor = 1000;
  else if (unit === "ms" && scale.time === "s") factor = 0.001;
  // "6" typed over "5.74 kHz" means 6 kHz, not 6 Hz.
  else if (!unit && number > 0 && number < min && number * 1000 <= max) factor = 1000;
  return snap(scale, scale.toPosition(number * factor));
}

/** The nearest position the mixer has. */
export const snap = ({ steps }: Scale, position: number) =>
  steps ? Math.round(position * (steps - 1)) / (steps - 1) : position;

/** Tas mixes in steps of 1.5 dB, so every gain and level uses them. */
export const DB_STEP = 1.5;
const FINE_DB_STEP = 0.5;
/** The mixer rounds levels, so -9.0 may come back as -8.97. */
const ROUNDING_DB = 0.1;

function nextMultiple(value: number, step: number, direction: 1 | -1, slack: number) {
  const steps = value / step;
  const near = slack / step;
  return (direction > 0 ? Math.floor(steps + near) + 1 : Math.ceil(steps - near) - 1) * step;
}

/**
 * Moves to the next multiple of the step instead of adding to the current value,
 * so a fader at -4.2 dB goes to -3, then -1.5, then 0.
 */
export function nudge(scale: Scale, position: number, direction: 1 | -1, fine = false): number {
  if (!scale.step) {
    // Less than one of the mixer's steps would be rounded away again.
    const step = Math.max(fine ? 0.002 : 0.01, scale.steps ? 1 / (scale.steps - 1) : 0);
    return snap(scale, clamp(position + direction * step, 0, 1));
  }
  const step = fine ? Math.min(FINE_DB_STEP, scale.step) : scale.step;
  return scale.toPosition(nextMultiple(scale.toUnit(position), step, direction, ROUNDING_DB));
}

const compact = (value: number) =>
  Math.abs(value) >= 100 ? value.toFixed(0) : Math.abs(value) >= 10 ? value.toFixed(1) : value.toFixed(2);

export function linear(min: number, max: number, format: (unit: number) => string): Scale {
  return {
    toUnit: (position) => min + (max - min) * position,
    toPosition: (unit) => clamp((unit - min) / (max - min), 0, 1),
    format,
  };
}

export function logarithmic(min: number, max: number, format: (unit: number) => string): Scale {
  return {
    toUnit: (position) => min * Math.exp(Math.log(max / min) * position),
    toPosition: (unit) => clamp(Math.log(unit / min) / Math.log(max / min), 0, 1),
    format,
  };
}

export const formatHz = (hz: number) =>
  hz >= 1000 ? `${(hz / 1000).toFixed(hz >= 10000 ? 1 : 2)} kHz` : `${hz.toFixed(0)} Hz`;
const signedDb = (db: number) => `${db > 0.04 ? "+" : ""}${Math.abs(db) < 0.05 ? "0.0" : db.toFixed(1)} dB`;
const ms = (value: number) => (value >= 1000 ? `${(value / 1000).toFixed(2)} s` : `${compact(value)} ms`);

const inMs = (scale: Scale): Scale => ({ ...scale, time: "ms" });
const inSteps = (scale: Scale): Scale => ({ ...scale, step: DB_STEP });

/** Below -60 dB single steps are pointless, so they jump to and from silence. */
const level: Scale = {
  toUnit: (position) => {
    const db = faderToDb(position);
    return db < -60 ? -60 - DB_STEP : db;
  },
  toPosition: (db) => (db < -60 ? 0 : dbToFader(db)),
  format: (db) => (db < -60 ? "-∞" : formatDb(db)),
  step: DB_STEP,
};

export const scales = {
  level,
  micGain: inSteps(linear(-12, 60, signedDb)),
  lineGain: inSteps(linear(-12, 20, signedDb)),
  usbTrim: inSteps(linear(-18, 18, signedDb)),
  lowCut: logarithmic(20, 400, formatHz),
  eqFrequency: logarithmic(20, 20000, formatHz),
  eqGain: inSteps(linear(-15, 15, signedDb)),
  eqQ: logarithmic(10, 0.3, (q) => q.toFixed(q < 1 ? 2 : 1)),
  gateThreshold: linear(-80, 0, signedDb),
  gateRange: linear(3, 60, (db) => `${db.toFixed(0)} dB`),
  compThreshold: linear(-60, 0, signedDb),
  compKnee: linear(0, 5, (value) => value.toFixed(0)),
  compMakeup: inSteps(linear(0, 24, signedDb)),
  attack: inMs(linear(0, 120, (value) => `${value.toFixed(0)} ms`)),
  hold: inMs(logarithmic(0.02, 2000, ms)),
  release: inMs(logarithmic(5, 4000, ms)),
  percent: linear(0, 100, (value) => `${value.toFixed(0)}%`),
  pan: linear(-100, 100, (value) =>
    Math.abs(value) < 1 ? "Center" : `${Math.abs(value).toFixed(0)}% ${value < 0 ? "left" : "right"}`,
  ),
} satisfies Record<string, Scale>;

export const COMP_RATIOS = ["1.1", "1.3", "1.5", "2", "2.5", "3", "4", "5", "7", "10", "20", "100"];
export const GATE_MODES = ["Expand 2:1", "Expand 3:1", "Expand 4:1", "Gate", "Duck"];
export const EQ_TYPES = ["Low Cut", "Low Shelf", "Bell", "Vintage Bell", "High Shelf", "High Cut"];

/** Raw meter value (1/256 dB) to a 0..1 bar length covering -60..0 dBFS. */
export const meterLength = (raw: number) => clamp(raw / 256 / 60 + 1, 0, 1);
