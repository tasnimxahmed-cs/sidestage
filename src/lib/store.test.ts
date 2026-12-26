import { beforeEach, expect, test, vi } from "vitest";
import { MixerStore } from "./store";
import type { MixerEvent, MixerInfo } from "./types";

const INFO: MixerInfo = { ip: "10.0.0.2", name: "Desk", model: "XR18", firmware: "1.22" };
const FADER = "/ch/01/mix/fader";

let sent: [string, unknown][];
let emit: (event: MixerEvent) => void;
let store: MixerStore;

beforeEach(async () => {
  vi.useFakeTimers();
  sent = [];
  const transport: MixerStore["transport"] = {
    discover: async () => [INFO],
    connect: async (_ip, onEvent) => ((emit = onEvent), INFO),
    connectDemo: async (onEvent) => ((emit = onEvent), INFO),
    disconnect: async () => {},
    set: async (address, value) => void sent.push([address, value]),
  };
  store = new MixerStore(transport);
  await store.connect({ ip: INFO.ip });
  emit({ type: "params", values: [[FADER, 0.5]] });
});

test("many quick moves become one message with the last value", () => {
  for (const value of [0.51, 0.52, 0.53]) store.set(FADER, value);
  expect(store.get(FADER)).toBe(0.53);
  vi.runAllTimers();
  expect(sent).toEqual([[FADER, 0.53]]);
});

test("only the control that changed is told", () => {
  const mine = vi.fn();
  const other = vi.fn();
  store.subscribe(FADER, mine);
  store.subscribe("/ch/02/mix/fader", other);
  emit({ type: "params", values: [[FADER, 0.6]] });
  emit({ type: "params", values: [[FADER, 0.6]] });
  expect(mine).toHaveBeenCalledTimes(1);
  expect(other).not.toHaveBeenCalled();
});

test("nothing moves while the mixer is out of reach", () => {
  store.set(FADER, 0.9);
  emit({ type: "link", link: "lost" });
  store.set(FADER, 0.1);
  store.trigger("/-snap/load", 3);
  vi.runAllTimers();
  expect(sent).toEqual([]);
  expect(store.get(FADER)).toBe(0.9);
});

test("after a dropout a value shows, but counts only once it is reported again", () => {
  const told = vi.fn();
  store.subscribe(FADER, told);
  emit({ type: "link", link: "lost" });
  emit({ type: "link", link: "online" });
  expect([store.get(FADER), store.isFresh(FADER)]).toEqual([0.5, false]);
  // The same value as before is news too.
  emit({ type: "params", values: [[FADER, 0.5]] });
  expect([store.isFresh(FADER), told.mock.calls.length]).toEqual([true, 1]);
});

test("whatever is held is let go by a dropout and by another song, not by saving one", () => {
  const { grip } = store;
  emit({ type: "params", values: [["/-snap/index", 2]] });
  const [first] = [store.grip];
  store.trigger("/-snap/save", 7);
  emit({ type: "params", values: [["/-snap/index", 7]] });
  expect(store.grip).toBe(first);
  emit({ type: "params", values: [["/-snap/index", 3]] });
  expect(store.grip).toBe(first + 1);
  emit({ type: "link", link: "lost" });
  expect(store.grip).toBe(first + 2);
  expect(first).toBeGreaterThanOrEqual(grip);
});

test("pending moves go out before a snapshot is saved", () => {
  store.set("/-snap/name", "Closer");
  store.trigger("/-snap/save", 7);
  expect(sent).toEqual([["/-snap/name", "Closer"], ["/-snap/save", 7]]);
});

test("a replaced connection can no longer change anything", async () => {
  const stale = emit;
  await store.connect("demo");
  stale({ type: "params", values: [[FADER, 0.1]] });
  expect(store.get(FADER)).toBeUndefined();
});
