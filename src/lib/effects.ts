import { useCallback, useMemo, useSyncExternalStore } from "react";
import table from "./effects.json";
import { DB_STEP, linear, logarithmic, type Scale } from "./scale";
import { MixerStore, useDesk, useKnown, useNumber, useText } from "./store";
import { buses, channels, fxReturns, fxSends, main, type Strip } from "./strips";
import type { Value } from "./types";

/** The four effect slots, what is in them, and which strips use them. */

export type Side = "Both" | "A" | "B";

interface NumberSpec {
  min: number;
  max: number;
  steps: number;
  log: boolean;
  unit: string;
  decimals: number;
  kilo: number | null;
  signed: boolean;
}

export interface Setting {
  label: string;
  /** Heading it belongs under. Empty for the most important ones. */
  section: string;
  side: Side;
  /** Where it starts, in its own unit or as a place in the list. */
  start: number;
  number?: NumberSpec;
  /** `words` are how files spell them. */
  choice?: { words: string[]; names: string[] };
}

export interface Effect {
  code: string;
  name: string;
  group: string;
  about: string;
  settings: Setting[];
  /** The settings are there twice, once for each side. */
  twice: boolean;
}

/** Generated from crates/xr18-effects by `npm run fixture`. */
export const EFFECTS = table as Effect[];

export const GROUPS = [
  { id: "Reverb", label: "Reverbs" },
  { id: "Delay", label: "Delays" },
  { id: "Combined", label: "Two in One" },
  { id: "Modulation", label: "Chorus and Movement" },
  { id: "Pitch", label: "Pitch" },
  { id: "Eq", label: "EQs" },
  { id: "Dynamics", label: "Compressors and Dynamics" },
  { id: "Tone", label: "Tone and Width" },
  { id: "Drive", label: "Amps and Drive" },
];

const pad = (n: number) => String(n).padStart(2, "0");

/** One setting of a loaded effect, with its address. */
export interface Control extends Setting {
  address: string;
}

export function controlsOf(effect: Effect, slot: number): Control[] {
  const sides: (Side | undefined)[] = effect.twice ? ["A", "B"] : [undefined];
  return sides.flatMap((side, turn) =>
    effect.settings.map((setting, i) => ({
      ...setting,
      side: side ?? setting.side,
      address: `/fx/${slot}/par/${pad(turn * effect.settings.length + i + 1)}`,
    })),
  );
}

/** What another type of effect starts with, for the browser demo. */
export function initialSettings(slot: number, kind: number): [string, Value][] {
  const controls = EFFECTS[kind] ? controlsOf(EFFECTS[kind], slot) : [];
  return Array.from({ length: 64 }, (_, i) => {
    const control = controls[i];
    const value = !control ? 0 : control.number ? positionOf(control.number, control.start) : control.start;
    return [`/fx/${slot}/par/${pad(i + 1)}`, value];
  });
}

export const isGraphicEq = (effect: Effect) => ["GEQ", "GEQ2", "TEQ", "TEQ2"].includes(effect.code);

/** Off and On, so it is a button and not a list. */
export const isSwitch = (setting: Setting) => setting.choice?.names.join() === "Off,On";

/** How an effect is normally used. Undefined if both are common. */
export function usualUse(effect: Effect): "insert" | "send" | undefined {
  if (effect.code === "SUB" || ["Eq", "Dynamics", "Tone", "Drive"].includes(effect.group)) return "insert";
  if (["Reverb", "Delay", "Combined"].includes(effect.group)) return "send";
  return undefined;
}

export const sideName = (effect: Effect | undefined, side: "A" | "B") =>
  effect?.code === "FAC1M" ? (side === "A" ? "Mid" : "Side") : `Side ${side}`;

function format(spec: NumberSpec, unit: number) {
  const { decimals, signed } = spec;
  if (spec.unit === "Hz" && unit >= 1000) return `${Number((unit / 1000).toPrecision(3))} kHz`;
  if (spec.unit === "ms" && unit >= 1000) return `${(unit / 1000).toFixed(2)} s`;
  const plain = unit.toFixed(decimals);
  const zero = Number(plain) === 0;
  // Boosts and cuts read better with a sign, as they have everywhere else.
  const plus = !zero && unit > 0 && (signed || (spec.min < 0 && spec.unit === "dB"));
  const text = `${plus ? "+" : ""}${zero ? (0).toFixed(decimals) : plain}`;
  if (!spec.unit) return text;
  return ["%", "°", "×"].includes(spec.unit) ? `${text}${spec.unit}` : `${text} ${spec.unit}`;
}

/** `FX 2: Tone, Damping`, as in a list where the effect itself is not shown. */
export function settingName({ side, section, label }: Setting) {
  const where = [side === "Both" ? "" : `Side ${side}`, section].filter(Boolean).join(" ");
  return where ? `${where}, ${label}` : label;
}

/** A setting's value as a file spells it: `1k97` becomes `1.97 kHz`. */
export function readSetting(setting: Setting, text: string) {
  if (setting.choice) {
    const { words, names } = setting.choice;
    return names[words.findIndex((word) => word.split("|").includes(text))] ?? text;
  }
  const unit = text.includes("k") ? Number(text.replace("k", ".")) * 1000 : Number(text);
  return setting.number && Number.isFinite(unit) ? format(setting.number, unit) : text;
}

export function scaleOf(spec: NumberSpec): Scale {
  const make = spec.log ? logarithmic : linear;
  const scale = make(spec.min, spec.max, (unit) => format(spec, unit));
  return { ...scale, steps: spec.steps, time: spec.unit === "ms" || spec.unit === "s" ? spec.unit : undefined, step: spec.unit === "dB" && !spec.log ? DB_STEP : undefined };
}

export const positionOf = (spec: NumberSpec, unit: number) =>
  Math.round(scaleOf(spec).toPosition(unit) * (spec.steps - 1)) / (spec.steps - 1);

/* ---- Slots and inserts --------------------------------------------------- */

export const SLOTS = [1, 2, 3, 4];
export const sendStrip = (slot: number): Strip => fxSends[slot - 1]!;
export const returnStrip = (slot: number): Strip => fxReturns[slot - 1]!;
/** The slot an FX return belongs to. */
export const slotOfReturn = (strip: Strip) => fxReturns.indexOf(strip) + 1 || undefined;

/** Strips that can have an effect inserted. FX returns and 17/18 cannot. */
export const insertable: Strip[] = [...channels, ...buses, main];
export const canInsert = (strip: Strip) => insertable.includes(strip);
export const insertSlot = (strip: Strip) => `${strip.base}/insert/fxslot`;
export const insertOn = (strip: Strip) => `${strip.base}/insert/on`;

/** Where a strip's insert goes. Main is stereo, so it takes both sides of a slot. */
export interface Place {
  slot: number;
  side: Side;
}

export function placeOf(strip: Strip, value: number): Place | undefined {
  if (value < 1) return undefined;
  if (strip === main) return { slot: value, side: "Both" };
  return { slot: Math.ceil(value / 2), side: value % 2 ? "A" : "B" };
}

export const valueOf = (strip: Strip, { slot, side }: Place) => (strip === main ? slot : 2 * slot - (side === "B" ? 0 : 1));

export const placeLabel = ({ slot, side }: Place) => (side === "Both" ? `FX ${slot}` : `FX ${slot} ${side}`);

const overlap = (a: Place, b: Place) => a.slot === b.slot && (a.side === b.side || a.side === "Both" || b.side === "Both");

export function usersOf(desk: MixerStore, place: Place): Strip[] {
  return insertable.filter((strip) => {
    const used = placeOf(strip, Number(desk.get(insertSlot(strip)) ?? 0));
    return used && overlap(used, place);
  });
}

/** Points a strip at one side of an effect, or at none. Whoever was there gives it up first. */
export function assignInsert(desk: MixerStore, strip: Strip, place: Place | undefined) {
  if (place) {
    for (const user of usersOf(desk, place)) if (user !== strip) desk.set(insertSlot(user), 0);
    const mode = `/fx/${place.slot}/insert`;
    if (desk.get(mode) !== 1) desk.set(mode, 1);
  }
  desk.set(insertSlot(strip), place ? valueOf(strip, place) : 0);
}

const label = (desk: MixerStore, strip: Strip) => String(desk.get(`${strip.base}/config/name`) || strip.fallback);

/** What else would change, in sentences. Empty if nothing would. */
export function consequences(desk: MixerStore, strip: Strip, place: Place): string[] {
  const list = usersOf(desk, place)
    .filter((user) => user !== strip)
    .map((user) => `${label(desk, user)} uses ${placeLabel(place)} now, and loses it.`);
  const before = placeOf(strip, Number(desk.get(insertSlot(strip)) ?? 0));
  if (before && valueOf(strip, before) !== valueOf(strip, place)) {
    list.push(`${label(desk, strip)} uses ${placeLabel(before)} now. A strip can have one insert, so it moves.`);
  }
  if (desk.get(`/fx/${place.slot}/insert`) === 0) {
    const effect = EFFECTS[Number(desk.get(`/fx/${place.slot}/type`))];
    list.push(
      `FX ${place.slot}${effect ? ` (${effect.name})` : ""} is a send effect now. It becomes an insert, so nobody can be sent to it any more.`,
    );
  }
  return list;
}

/* ---- Hooks ----------------------------------------------------------------- */

/** The effect in a slot. Undefined until the mixer has said what it is. */
export function useEffectIn(slot: number): Effect | undefined {
  const address = `/fx/${slot}/type`;
  const kind = useNumber(address);
  return useKnown(address) ? EFFECTS[kind] : undefined;
}

/** The strips on each side of a slot. Main is on both. */
export function useUsers(slot: number): { A?: Strip; B?: Strip } {
  const desk = useDesk();
  const subscribe = useCallback(
    (listener: () => void) => {
      const stops = insertable.map((strip) => desk.subscribe(insertSlot(strip), listener));
      return () => stops.forEach((stop) => stop());
    },
    [desk],
  );
  const find = (side: Side) => insertable.indexOf(usersOf(desk, { slot, side })[0]!);
  // A string, because React compares what it gets with the last one.
  const found = useSyncExternalStore(subscribe, () => `${find("A")} ${find("B")}`);
  return useMemo(() => {
    const [a, b] = found.split(" ").map((i) => insertable[Number(i)]);
    return { A: a, B: b };
  }, [found]);
}

/** A slot's own name if it has one, or else the effect's. */
export function useSlotName(slot: number) {
  const own = useText(`${sendStrip(slot).base}/config/name`);
  const effect = useEffectIn(slot);
  return own || effect?.name || `FX ${slot}`;
}
