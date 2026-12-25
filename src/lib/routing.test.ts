import { expect, test } from "vitest";
import layout from "../../crates/xair-files/src/layout.rs?raw";
import demo from "./demo-state.json";
import {
  INPUTS,
  LISTENERS,
  MAIN_OUT,
  MAIN_SOURCES,
  PHONES,
  POINTS,
  SOURCES,
  USB_PAIRS,
  USB_RETURNS,
  listens,
  outputs,
  pointWord,
  setups,
  sourceLabel,
  sourceWarning,
  sourceWord,
} from "./routing";
import { scales } from "./scale";
import { channels, fxReturns, lineIn } from "./strips";
import type { Value } from "./types";

/** The words in the Rust list, which are in the mixer's own order. */
const words = (list: string) =>
  [...new RegExp(`const ${list}: &\\[&str\\] =\\s*&\\[([^\\]]*)\\]`).exec(layout)![1]!.matchAll(/"([^"]+)"/g)].map((m) => m[1]!);

test("the lists are in the mixer's order", () => {
  expect(words("SOURCES").map(sourceWord)).toEqual(SOURCES.map((source) => source.label));
  expect(words("USB").map(sourceWord)).toEqual(USB_RETURNS);
  expect(words("USB_PAIRS").map(sourceWord)).toEqual(USB_PAIRS);
  expect(words("POINTS").map(pointWord)).toEqual(POINTS);
  expect(["LR", "MON", ...words("USB_PAIRS")].map(sourceWord)).toEqual(MAIN_SOURCES);
  expect(words("INPUTS")).toHaveLength(INPUTS.length);
  expect(words("INPUTS").slice(0, 16).map(sourceWord)).toEqual(INPUTS.slice(0, 16));
});

test("every address exists on the mixer, and every setup only uses values it has", () => {
  const known = new Set(Object.keys(demo));
  const routes = Object.values(outputs).flat().flatMap((out) => [`${out}/src`, `${out}/pos`]);
  const inputs = LISTENERS.flatMap((strip) => Object.values(listens(strip))).filter((address) => address !== undefined);
  for (const address of [MAIN_OUT, PHONES, ...routes, ...inputs]) expect(known, address).toContain(address);
  for (const { label, values } of Object.values(setups).flat()) {
    expect(new Set(values.map(([address]) => address)).size, label).toBe(values.length);
    for (const [address, value] of values) {
      expect(known, address).toContain(address);
      expect(value, `${label} ${address}`).toBeGreaterThanOrEqual(0);
    }
  }
});

test("setups connect what they say", () => {
  const says = (page: keyof typeof setups, label: string, out: string) => {
    const values = new Map(setups[page].find((setup) => setup.label === label)!.values);
    return `${SOURCES[values.get(`${out}/src`)!]!.label}, ${POINTS[values.get(`${out}/pos`)!]}`;
  };
  expect(says("outputs", "Usual Outputs", outputs.aux[5]!)).toBe("Bus 6, Post Fader");
  expect(says("usb", "Channels", outputs.usb[17]!)).toBe("17/18 Right, Analog");
  expect(says("usb", "Channels and Main", outputs.usb[16]!)).toBe("Main Left, Pre EQ");
  expect(says("p16", "Channels, Buses, Main", outputs.p16[8]!)).toBe("Bus 1, Input");
  expect(says("p16", "Channels, Buses, Main", outputs.p16[15]!)).toBe("Main Right, Input");
  expect(says("p16", "Channels and FX", outputs.p16[15]!)).toBe("FX 4 Return Right, Input");
  expect(says("p16", "USB", outputs.p16[15]!)).toBe("USB 16, Input");
});

test("a source is shown with the name of its strip", () => {
  expect(sourceLabel(SOURCES[0]!, "[T1] ONE")).toBe("Ch 1: [T1] ONE");
  expect(sourceLabel(SOURCES[0]!, "")).toBe("Ch 1");
  expect(sourceLabel(SOURCES[36]!, "Main")).toBe("Main Left");
});

test("only a change that would be heard, and might be loud, is warned about", () => {
  const one = channels[0]!;
  const at = listens(one);
  const gain = (db: number) => scales.micGain.toPosition(db);
  const desk = (changes: Record<string, Value> = {}) => {
    const values: Record<string, Value> = {
      [one.on]: 1, [at.usb]: 0, [at.input!]: 0,
      "/headamp/01/gain": gain(20), "/headamp/02/gain": gain(24.5), "/headamp/03/gain": gain(38), ...changes,
    };
    return (address: string) => values[address];
  };
  expect(sourceWarning(desk(), one, { input: 2 })).toContain("18 dB more gain");
  expect(sourceWarning(desk(), one, { input: 1 })).toBeUndefined();
  expect(sourceWarning(desk(), one, { input: 18 })).toBeUndefined();
  expect(sourceWarning(desk({ [one.on]: 0 }), one, { input: 2 })).toBeUndefined();
  expect(sourceWarning(desk(), one, { usb: 1 })).toContain("USB");
  expect(sourceWarning(desk({ [at.usb]: 1 }), one, { usb: 0 })).toContain("Mic 1 is heard at once");
  // On USB, its mic is not heard, so another one is not either.
  expect(sourceWarning(desk({ [at.usb]: 1 }), one, { input: 2 })).toBeUndefined();
  expect(sourceWarning(desk({ [at.input!]: 18 }), one, { input: 1 })).toContain("Mic 2 is heard at once");
  expect(sourceWarning(desk({ "/headamp/02/gain": undefined as never }), one, { input: 1 })).toBeDefined();
  for (const strip of [lineIn, ...fxReturns]) {
    const open = (usb: number) => (address: string) => (address === strip.on ? 1 : usb);
    expect(sourceWarning(open(0), strip, { usb: 1 })).toBeDefined();
    expect(sourceWarning(open(1), strip, { usb: 0 })).toBeDefined();
  }
});
