import { expect, test } from "vitest";
import openingState from "./demo-state.json";
import { GROUPS, describe, grouped, readable, stripOf, warningText } from "./describe";
import { EFFECTS } from "./effects";
import type { Change } from "./types";

const inFiles = Object.keys(openingState).filter((address) => !address.startsWith("/-"));

test("everything a file can hold has a name of its own", () => {
  const seen = new Set<string>();
  for (const address of inFiles) {
    const { group, label } = describe(address);
    expect(stripOf(group) ?? GROUPS[group], address).toBeDefined();
    expect(label, address).not.toMatch(/[a-z]\/|undefined|NaN/);
    expect(label.length, address).toBeGreaterThan(1);
    seen.add(`${group} ${label}`);
  }
  expect(inFiles.length).toBeGreaterThan(2_800);
  expect(seen.size).toBe(inFiles.length);
});

test("values are written the way people read them", () => {
  for (const [address, text, expected] of [
    ["/ch/01/mix/on", "OFF", "Muted"],
    ["/dca/1/on", "ON", "Unmuted"],
    ["/config/mute/1", "ON", "Muted"],
    ["/ch/01/mix/fader", "-oo", "-∞ dB"],
    ["/ch/01/eq/2/f", "1k97", "1.97 kHz"],
    ["/ch/01/preamp/hpf", "79", "79 Hz"],
    ["/ch/01/grp/dca", "%0101", "1, 3"],
    ["/ch/01/mix/pan", "-20", "20% left"],
    ["/ch/01/config/name", '"[T1] ONE"', "[T1] ONE"],
    ["/ch/01/config/color", "10", "Green, inverted"],
    ["/ch/01/eq/1/type", "PEQ", "Bell"],
    ["/ch/01/dyn/ratio", "3.0", "3.0:1"],
    ["/ch/01/config/insrc", "In05", "Mic 5"],
    ["/ch/01/config/insrc", "R", "Line 18"],
    ["/rtn/aux/config/rtnsrc", "U0102", "USB 1/2"],
    ["/routing/usb/17/src", "L", "Main Left"],
    ["/routing/aux/01/pos", "PREEQ+M", "Pre EQ + Mute"],
  ] as const) {
    expect(readable(address, text), address).toBe(expected);
  }
});

test("preamps come first and general settings last", () => {
  const change = (address: string): Change => ({ address, part: "eq", before: null, after: "" });
  const groups = grouped(["/config/solo/level", "/ch/02/mix/on", "/ch/02/mix/fader", "/headamp/02/gain"].map(change));
  expect(groups.map((group) => [group.id, group.changes.length])).toEqual([["preamps", 1], ["/ch/02", 2], ["settings", 1]]);
});

test("a warning says how much, on what, and who hears it", () => {
  const name = (channel: number) => (channel === 1 ? "[VP] ONE" : "");
  const heardOn = { channels: [1, 2], anyOpen: true };
  expect(warningText({ type: "gainRises", input: 1, from: 12, to: 36, heardOn }, name)).toBe(
    "Input 1 gain goes up 24 dB, from +12 dB to +36 dB. Heard on Ch 1 [VP] ONE, Ch 2.",
  );
  const muted = { channels: [5], anyOpen: false };
  expect(warningText({ type: "phantomTurnsOn", input: 5, heardOn: muted }, name)).toBe(
    "48 V turns on for input 5. Heard on Ch 5, muted for now.",
  );
});

test("an effect's settings are named after the effect in the slot", () => {
  const sub = () => EFFECTS.find((effect) => effect.code === "SUB");
  expect(describe("/fx/1/par/09", sub).label).toBe("FX 1 Side B, 1 Octave Down");
  expect(describe("/fx/1/par/09").label).toBe("FX 1 Setting 9");
  expect(readable("/fx/1/par/07", "LO", sub)).toBe("Low");
  expect(readable("/fx/1/type", "SUB")).toBe("Sub Octaver");
  expect(readable("/fx/1/insert", "OFF")).toBe("Send Effect");
  expect(readable("/ch/01/insert/fxslot", "Fx1A")).toBe("FX 1 A");
  const hall = () => EFFECTS[0];
  expect(readable("/fx/2/par/04", "5k74", hall)).toBe("5.74 kHz");
});
