import type { Control, Effect } from "./effects";

/**
 * The maths behind the drawn effect panels. The pictures explain the settings.
 * How the mixer's own effects work inside is not published, so they are not measurements.
 */

/** Finds an effect's settings by name, and remembers which are left for ordinary sliders. */
function sorter(controls: Control[]) {
  const rest = new Set(controls);
  const take = (label: string, section = "") => {
    const found = controls.find((control) => control.label === label && control.section === section);
    if (!found) throw new Error(`This effect has no setting called ${section} ${label}`);
    rest.delete(found);
    return found;
  };
  return { take, rest };
}

export const hasReverbPanel = (effect: Effect) => effect.code === "HALL" || effect.code === "ROOM";
export const hasDelayPanel = (effect: Effect) => effect.code === "DLY";
export const hasOctavePanel = (effect: Effect) => effect.code === "SUB";

export function reverbParts(controls: Control[]) {
  const { take, rest } = sorter(controls);
  const parts = {
    preDelay: take("Pre-Delay"),
    decay: take("Decay"),
    size: take("Size"),
    level: take("Level"),
    lowCut: take("Low Cut", "Tone"),
    highCut: take("High Cut", "Tone"),
    damping: take("Damping", "Tone"),
    bass: take("Bass Decay", "Tone"),
  };
  return { ...parts, rest: [...rest] };
}

export function delayParts(controls: Control[]) {
  const { take, rest } = sorter(controls);
  const parts = {
    time: take("Time"),
    mode: take("Mode"),
    leftFactor: take("Left Factor"),
    rightFactor: take("Right Factor"),
    offset: take("Left/Right Offset"),
    mix: take("Mix"),
    lowCut: take("Low Cut", "Tone"),
    highCut: take("High Cut", "Tone"),
    left: take("Left", "Feedback"),
    right: take("Right", "Feedback"),
    repeatLowCut: take("Low Cut", "Feedback"),
    repeatHighCut: take("High Cut", "Feedback"),
  };
  return { ...parts, rest: [...rest] };
}

export function octaveParts(controls: Control[]) {
  const { take, rest } = sorter(controls);
  const parts = {
    on: take("On"),
    range: take("Range"),
    dry: take("Dry"),
    one: take("1 Octave Down"),
    two: take("2 Octaves Down"),
  };
  return { ...parts, rest: [...rest] };
}

const LENGTHS_MS = [100, 200, 400, 800, 1000, 2000, 4000, 8000, 12000, 20000, 40000];

/** How much time a drawing covers: the first round number with room to spare. */
export const fitLength = (ms: number) => LENGTHS_MS.find((length) => length >= ms * 1.1) ?? LENGTHS_MS.at(-1)!;

export interface Echo {
  side: "Left" | "Right";
  ms: number;
  /** 1 is as loud as the first. */
  level: number;
  /** 1 for the first echo. */
  turn: number;
  /** Whose feedback setting made it. */
  from: "Left" | "Right";
}

export interface DelaySettings {
  ms: number;
  leftFactor: number;
  rightFactor: number;
  /** Positive puts the right side later. */
  offset: number;
  /** 0 to 1. */
  left: number;
  right: number;
  /** Each side's repeats go to the other side. */
  crossed: boolean;
}

/** Every echo within `until`, until they are too quiet to draw. */
export function echoes(settings: DelaySettings, until: number): Echo[] {
  const { ms, leftFactor, rightFactor, offset, crossed } = settings;
  const wait = {
    Left: Math.max(1, ms * leftFactor + Math.max(0, -offset)),
    Right: Math.max(1, ms * rightFactor + Math.max(0, offset)),
  };
  const feedback = { Left: settings.left, Right: settings.right };
  return (["Left", "Right"] as const).flatMap((start) => {
    const list: Echo[] = [];
    let echo: Echo = { side: start, ms: wait[start], level: 1, turn: 1, from: start };
    while (echo.ms <= until && echo.level > 0.002 && list.length < 60) {
      list.push(echo);
      const { side } = echo;
      const next = crossed ? (side === "Left" ? "Right" : "Left") : side;
      echo = {
        side: next,
        ms: echo.ms + wait[next],
        level: echo.level * feedback[side],
        turn: echo.turn + 1,
        from: side,
      };
    }
    return list;
  });
}

/** "3/8" as a number. */
export function fraction(text: string) {
  const [top, bottom = 1] = text.split("/").map(Number);
  return top! / bottom;
}

/** How long a pitch rings, compared with the middle: longer or shorter bass, and shorter highs. */
export function ringing(hz: number, bass: number, damping: number) {
  const low = 1 / (1 + (hz / 250) ** 2);
  return bass ** low / Math.sqrt(1 + (hz / damping) ** 2);
}
