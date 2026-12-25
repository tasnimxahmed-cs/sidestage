import { expect, test } from "vitest";
import openingState from "./demo-state.json";
import {
  EFFECTS,
  GROUPS,
  assignInsert,
  consequences,
  controlsOf,
  insertSlot,
  placeOf,
  positionOf,
  scaleOf,
  settingName,
  valueOf,
} from "./effects";
import { MixerStore } from "./store";
import { buses, channels, main } from "./strips";
import type { MixerEvent, MixerInfo, Value } from "./types";

const INFO: MixerInfo = { ip: "10.0.0.2", name: "Desk", model: "XR18", firmware: "1.22" };

async function desk() {
  const sent: string[] = [];
  let emit!: (event: MixerEvent) => void;
  const store = new MixerStore({
    discover: async () => [INFO],
    connect: async (_ip, onEvent) => ((emit = onEvent), INFO),
    connectDemo: async (onEvent) => ((emit = onEvent), INFO),
    disconnect: async () => {},
    set: async (address) => void sent.push(address),
  });
  await store.connect("demo");
  emit({ type: "params", values: Object.entries(openingState) as [string, Value][] });
  return { store, sent, emit };
}

test("every effect can be shown: a group, a place for each setting, and a value it starts with", () => {
  expect(EFFECTS).toHaveLength(61);
  for (const effect of EFFECTS) {
    expect(GROUPS.map((group) => group.id), effect.code).toContain(effect.group);
    const controls = controlsOf(effect, 1);
    expect(controls.length, effect.code).toBeLessThanOrEqual(64);
    expect(new Set(controls.map(settingName)).size, effect.code).toBe(controls.length);
    for (const { address, number, choice, start } of controls) {
      expect(address in openingState, address).toBe(true);
      if (number) expect(scaleOf(number).format(start)).not.toMatch(/NaN|undefined/);
      else expect(choice?.names[start], `${effect.code} ${address}`).toBeDefined();
    }
  }
});

test("a time is in seconds once it is long, and boosts have a sign", () => {
  const find = (code: string, label: string) =>
    EFFECTS.find((effect) => effect.code === code)!.settings.find((setting) => setting.label === label)!.number!;
  const time = scaleOf(find("DLY", "Time"));
  expect(time.format(223)).toBe("223 ms");
  expect(time.format(1500)).toBe("1.50 s");
  expect(scaleOf(find("GEQ", "1k")).format(3)).toBe("+3.0 dB");
  expect(positionOf(find("GEQ", "1k"), 0)).toBe(0.5);
});

test("an insert's place and its value are the same thing", () => {
  for (const strip of [channels[0]!, buses[0]!, main]) {
    expect(placeOf(strip, 0)).toBeUndefined();
    for (let value = 1; value <= (strip === main ? 4 : 8); value++) {
      expect(valueOf(strip, placeOf(strip, value)!)).toBe(value);
    }
  }
  expect(placeOf(channels[0]!, 2)).toEqual({ slot: 1, side: "B" });
});

test("one side of an effect has one strip: the one before gives it up first", async () => {
  const { store, sent } = await desk();
  const [beatbox, bass, third] = [channels[0]!, channels[1]!, channels[2]!];
  expect(consequences(store, beatbox, { slot: 1, side: "A" })).toEqual([]);
  expect(consequences(store, third, { slot: 1, side: "B" }).join()).toContain("Bass");
  assignInsert(store, third, { slot: 1, side: "B" });
  assignInsert(store, main, { slot: 2, side: "Both" });
  expect([beatbox, bass, third, main].map((strip) => store.get(insertSlot(strip)))).toEqual([1, 0, 2, 2]);
  // A send effect has to become an insert to be heard.
  expect(store.get("/fx/2/insert")).toBe(1);
  await store.settled();
  expect(sent.indexOf(insertSlot(bass))).toBeLessThan(sent.indexOf(insertSlot(third)));
});

test("another type of effect clears the old settings, whatever order they arrive in", async () => {
  const { store, emit } = await desk();
  let told = 0;
  store.subscribe("/fx/2/par/01", () => told++);
  store.set("/fx/2/type", 20);
  expect(store.get("/fx/2/par/01")).toBeUndefined();
  expect(store.get("/fx/1/par/01")).toBeDefined();
  expect(told).toBe(1);
  emit({
    type: "params",
    values: [
      ["/fx/2/par/01", 0.25],
      ["/fx/2/type", 4],
    ],
  });
  expect(store.get("/fx/2/par/01")).toBe(0.25);
});
