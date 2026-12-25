import { beforeEach, expect, test, vi } from "vitest";
import openingState from "./demo-state.json";
import { PaSolo } from "./pa-solo";
import { MixerStore } from "./store";
import { channels, dcas, fxReturns, lineIn } from "./strips";
import type { MixerEvent, MixerInfo, Value } from "./types";

const INFO: MixerInfo = { ip: "10.0.0.2", name: "Desk", model: "XR18", firmware: "1.22" };
const [one, two, three] = [channels[0]!, channels[1]!, channels[2]!];

let emit: (event: MixerEvent) => void;
let store: MixerStore;
let solo: PaSolo;
const kept = new Map<string, string>();

const muted = () => [...channels, lineIn].filter((strip) => store.get(strip.on) === 0).map((strip) => strip.id);
const report = (...values: [string, Value][]) => emit({ type: "params", values });

beforeEach(async () => {
  kept.clear();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
  });
  store = new MixerStore({
    discover: async () => [INFO],
    connect: async (_ip, onEvent) => ((emit = onEvent), INFO),
    connectDemo: async (onEvent) => ((emit = onEvent), INFO),
    disconnect: async () => {},
    set: async () => {},
  });
  solo = new PaSolo(store);
  await store.connect({ ip: INFO.ip });
  const state = (Object.entries(openingState) as [string, Value][]).filter(([address]) => !address.includes("solosw"));
  report(...state, ...[...channels, lineIn, ...dcas].map((strip): [string, Value] => [strip.solo, 0]));
  report(...[...channels, lineIn].map((strip): [string, Value] => [strip.on, 1]));
  // Muted by hand, so it is never ours to unmute.
  report([three.on, 0]);
});

test("does nothing until it is on", () => {
  store.set(one.solo, 1);
  expect(muted()).toEqual([three.id]);
});

test("a solo mutes the other inputs, and only those come back", () => {
  solo.turnOn();
  expect(muted()).toEqual([three.id]);
  store.set(one.solo, 1);
  expect(muted()).toHaveLength(16);
  expect(muted()).not.toContain(one.id);
  expect(fxReturns.every((strip) => store.get(strip.on) === openingState[strip.on as keyof typeof openingState])).toBe(true);
  store.set(two.solo, 1);
  store.set(one.solo, 0);
  expect(muted()).toContain(one.id);
  expect(muted()).not.toContain(two.id);
  // As Clear Solo does it: reported by the mixer.
  report([two.solo, 0]);
  expect(muted()).toEqual([three.id]);
});

test("a soloed DCA lets its members through", () => {
  report([`${one.base}/grp/dca`, 0b0010], [`${two.base}/grp/dca`, 0b0001]);
  solo.turnOn();
  store.set(dcas[1]!.solo, 1);
  expect(muted()).not.toContain(one.id);
  expect(muted()).toContain(two.id);
});

test("turning it off unmutes, and a strip unmuted by hand is left alone", () => {
  solo.turnOn();
  store.set(one.solo, 1);
  store.set(two.on, 1);
  expect(solo.state.muted).not.toContain(two.id);
  store.set(two.on, 0);
  solo.turnOff();
  expect(muted()).toEqual([two.id, three.id]);
  expect(solo.state).toEqual({ on: false, muted: [] });
});

test("after a dropout nothing happens by itself, but it can still be undone", () => {
  solo.turnOn();
  store.set(one.solo, 1);
  emit({ type: "link", link: "lost" });
  emit({ type: "link", link: "online" });
  expect(solo.state.on).toBe(false);
  report([one.solo, 0]);
  expect(muted()).toHaveLength(16);
  solo.turnOff();
  expect(muted()).toEqual([three.id]);
});

test("a snapshot brings its own mutes, so ours are forgotten", () => {
  solo.turnOn();
  store.set(one.solo, 1);
  report(["/-snap/index", 7]);
  expect(solo.state).toEqual({ on: false, muted: [] });
  solo.turnOff();
  expect(muted()).toHaveLength(16);
});

test("strips left muted by a crash are still known the next time", async () => {
  solo.turnOn();
  store.set(one.solo, 1);
  const again = new PaSolo(store);
  await store.connect({ ip: INFO.ip });
  expect(again.state.on).toBe(false);
  expect(again.state.muted).toHaveLength(15);
  report([two.on, 1]);
  expect(again.state.muted).toHaveLength(14);
});
