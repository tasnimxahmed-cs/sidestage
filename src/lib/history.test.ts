import { beforeEach, expect, test, vi } from "vitest";
import { isRisky, nextGesture } from "./history";
import { PaSolo } from "./pa-solo";
import { MixerStore } from "./store";
import { channels } from "./strips";
import type { MixerEvent, MixerInfo, Value } from "./types";

const INFO: MixerInfo = { ip: "10.0.0.2", name: "Desk", model: "XR18", firmware: "1.22" };
const [A, B] = ["/ch/01/mix/fader", "/ch/02/mix/fader"];
const TYPE = "/fx/4/type";
const PARS = Array.from({ length: 64 }, (_, i) => `/fx/4/par/${String(i + 1).padStart(2, "0")}`);

let sent: [string, Value][];
let emit: (event: MixerEvent) => void;
let store: MixerStore;

const report = (...values: [string, Value][]) => emit({ type: "params", values });
const change = (...values: [string, Value][]) => {
  nextGesture();
  for (const [address, value] of values) store.set(address, value);
};
const { undo, redo } = { undo: () => store.history.undo(), redo: () => store.history.redo() };
const now = () => [store.get(A), store.get(B)];
const last = () => store.history.state.last;

beforeEach(async () => {
  vi.useFakeTimers();
  sent = [];
  store = new MixerStore({
    discover: async () => [INFO],
    connect: async (_ip, onEvent) => ((emit = onEvent), INFO),
    connectDemo: async (onEvent) => ((emit = onEvent), INFO),
    disconnect: async () => {},
    set: async (address, value) => void sent.push([address, value]),
  });
  await store.connect({ ip: INFO.ip });
  report([A, 0.5], [B, 0.5], ["/-snap/index", 3], [TYPE, 1], ...PARS.map((par): [string, Value] => [par, 0.25]));
});

test("one drag is one step, and it goes back and forth", () => {
  nextGesture();
  for (const value of [0.51, 0.55, 0.6]) store.set(A, value);
  change([B, 0.7]);
  undo();
  expect(now()).toEqual([0.6, 0.5]);
  undo();
  expect(now()).toEqual([0.5, 0.5]);
  expect(store.history.state.undo).toBeUndefined();
  redo();
  redo();
  expect(now()).toEqual([0.6, 0.7]);
  expect(store.history.state.redo).toBeUndefined();
  vi.runAllTimers();
  expect(sent).toContainEqual([A, 0.6]);
});

test("the screen is told about new steps, not about every move", () => {
  const told = vi.fn();
  store.history.subscribe(told);
  nextGesture();
  for (const value of [0.51, 0.55, 0.6]) store.set(A, value);
  expect(told).toHaveBeenCalledTimes(1);
});

test("a change after an undo ends the redo, and never joins an old step", () => {
  change([A, 0.6]);
  undo();
  redo();
  store.set(B, 0.8);
  undo();
  expect(now()).toEqual([0.6, 0.5]);
  change([B, 0.9]);
  expect(store.history.state.redo).toBeUndefined();
});

test("a drag that ends where it began is not a step", () => {
  nextGesture();
  store.set(A, 0.6);
  store.set(A, 0.5);
  expect(store.history.state.undo).toBeUndefined();
});

test("what something else changed since stays, and that is said", () => {
  change([A, 0.6]);
  change([A, 0.7], [B, 0.7]);
  report([A, 0.2]);
  undo();
  expect(now()).toEqual([0.2, 0.5]);
  expect(last()).toMatchObject({ way: "undo", kept: 1 });
  undo();
  expect(now()).toEqual([0.2, 0.5]);
  expect(last()).toMatchObject({ kept: 1 });
  expect(last()!.step.changes.size).toBe(1);
  // What was skipped cannot be redone. What was undone can.
  redo();
  expect(now()).toEqual([0.2, 0.7]);
});

test("the mixer rounding a value does not count as somebody else's change", () => {
  change([A, 0.6123]);
  report([A, 0.6119]);
  change([A, 0.7777]);
  report([A, 0.7781]);
  undo();
  expect(store.get(A)).toBe(0.6119);
  undo();
  expect(store.get(A)).toBe(0.5);
  redo();
  redo();
  expect(store.get(A)).toBe(0.7781);
});

test("a rounded value is only taken for ours for a few seconds, and only once", () => {
  change([A, 0.6]);
  vi.advanceTimersByTime(6_000);
  report([A, 0.62]);
  undo();
  expect(store.get(A)).toBe(0.62);
  change([A, 0.7]);
  report([A, 0.701]);
  report([A, 0.71]);
  undo();
  expect(store.get(A)).toBe(0.71);
});

test("a shortened name is still ours", () => {
  const name = "/ch/01/config/name";
  report([name, "Old"]);
  change([name, "A very long name"]);
  report([name, "A very long "]);
  undo();
  expect(store.get(name)).toBe("Old");
});

test("nothing old comes back after a snapshot, a file or a dropout", async () => {
  const cases: (() => unknown)[] = [
    () => store.trigger("/-snap/load", 4),
    () => report(["/-snap/index", 5]),
    () => emit({ type: "sending", done: 0, total: 10 }),
    () => emit({ type: "link", link: "lost" }),
  ];
  for (const event of cases) {
    change([A, Number(store.get(A)) + 0.05]);
    change([B, Number(store.get(B)) + 0.05]);
    undo();
    event();
    expect(store.history.state.undo, String(event)).toBeUndefined();
    expect(store.history.state.redo, String(event)).toBeUndefined();
  }
  await store.connect({ ip: INFO.ip });
  expect(store.history.state.undo).toBeUndefined();
});

test("saving a snapshot keeps the list, even though its number changes", () => {
  change([A, 0.6]);
  store.trigger("/-snap/save", 9);
  report(["/-snap/index", 9]);
  undo();
  expect(store.get(A)).toBe(0.5);
});

test("solo and unknown values are not steps, and there are at most 100", () => {
  report(["/-stat/solosw/01", 0]);
  change(["/-stat/solosw/01", 1], ["/ch/09/mix/fader", 0.3]);
  expect(store.history.state.undo).toBeUndefined();
  for (let i = 1; i <= 130; i++) change([A, 0.5 + i / 1000]);
  for (let i = 0; i < 200; i++) undo();
  expect(store.get(A)).toBeCloseTo(0.53, 6);
});

test("an effect gets its settings back once the mixer has loaded it", () => {
  change([PARS[0]!, 0.9]);
  change([TYPE, 20]);
  expect(store.get(PARS[0]!)).toBeUndefined();
  report(...PARS.map((par): [string, Value] => [par, 0.4]));
  change([PARS[1]!, 0.8]);
  undo();
  undo();
  expect(store.get(TYPE)).toBe(1);
  // Until they are there, another undo would find nothing to compare with.
  undo();
  report(...PARS.slice(0, 40).map((par): [string, Value] => [par, 0.1]));
  expect(store.get(PARS[0]!)).toBe(0.1);
  report(...PARS.slice(40).map((par): [string, Value] => [par, 0.1]));
  expect(PARS.map((par) => store.get(par))).toEqual([0.9, ...Array(63).fill(0.25)]);
  undo();
  expect(store.get(PARS[0]!)).toBe(0.25);
  redo();
  redo();
  report(...PARS.map((par): [string, Value] => [par, 0.4]));
  redo();
  expect([store.get(TYPE), store.get(PARS[0]!), store.get(PARS[1]!)]).toEqual([20, 0.4, 0.8]);
});

test("settings are not given to yet another effect, or much later", () => {
  change([TYPE, 20]);
  undo();
  report([TYPE, 7]);
  report(...PARS.map((par): [string, Value] => [par, 0.4]));
  expect(store.get(PARS[0]!)).toBe(0.4);
  change([TYPE, 20]);
  undo();
  vi.advanceTimersByTime(4_000);
  report(...PARS.map((par): [string, Value] => [par, 0.6]));
  expect(store.get(PARS[0]!)).toBe(0.6);
});

test("the mutes of Solo in PA are not steps", () => {
  const solo = new PaSolo(store);
  const strips = channels.flatMap((strip): [string, Value][] => [[strip.on, 1], [strip.solo, 0], [`${strip.base}/grp/dca`, 0]]);
  report(...strips, ["/rtn/aux/mix/on", 1], ["/-stat/solosw/17", 0], ["/rtn/aux/grp/dca", 0]);
  solo.turnOn();
  store.set(channels[0]!.solo, 1);
  expect(store.get(channels[1]!.on)).toBe(0);
  expect(store.history.state.undo).toBeUndefined();
});

test("what asked first asks again", () => {
  for (const [address, risky] of [
    ["/headamp/01/phantom", true], ["/routing/aux/01/pos", true], ["/routing/main/01/src", true], ["/ch/01/config/insrc", true],
    ["/routing/usb/01/src", false], ["/routing/main/02/src", false], [A, false],
  ] as const) {
    expect(isRisky({ gesture: 0, changes: new Map([[address, { before: 0, after: 1 }]]) }), address).toBe(risky);
  }
});
