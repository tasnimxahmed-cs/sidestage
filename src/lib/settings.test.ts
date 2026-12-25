import { beforeEach, expect, test, vi } from "vitest";
import { SettingsDesk } from "./settings";

let disk: Map<string, string>;
const sizes: number[] = [];
const system = { size: async (percent: number) => void sizes.push(percent), showBackups: async () => {} };

beforeEach(() => {
  disk = new Map();
  sizes.length = 0;
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => disk.get(key) ?? null,
    setItem: (key: string, value: string) => void disk.set(key, value),
  });
  vi.stubGlobal("document", { documentElement: { dataset: {} } });
});

test("choices are kept, and nonsense becomes the usual choice", () => {
  new SettingsDesk(system).set("openFile", "file");
  expect(new SettingsDesk(system).state.openFile).toBe("file");
  disk.set("sidestage.openFile", "send at once");
  expect(new SettingsDesk(system).state.openFile).toBe("ask");
});

test("the size is only touched if it is not the usual one", () => {
  const desk = new SettingsDesk(system);
  expect(sizes).toEqual([]);
  desk.set("size", "130");
  new SettingsDesk(system);
  expect(sizes).toEqual([130, 130]);
});
