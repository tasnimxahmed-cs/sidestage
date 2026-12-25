import { beforeEach, expect, test } from "vitest";
import { Setlist, fits, inOrder, isSlotOrder, move } from "./setlist";
import { MixerStore } from "./store";
import { snapshotName } from "./strips";
import type { MixerEvent, MixerInfo, Song } from "./types";

const NAMES = ["Walk-in", "Opener", "Ballad", "Closer"];
const song = (slot: number, name = NAMES[slot - 1]!): Song => ({ slot, name });

test("songs that were never placed follow at the end, and empty slots are left out", () => {
  expect(inOrder(NAMES, [])).toEqual([1, 2, 3, 4]);
  expect(inOrder(NAMES, [song(4), song(1), song(2)])).toEqual([4, 1, 2, 3]);
  expect(inOrder(["Walk-in", "Opener", "", "Closer"], [song(4), song(3), song(1)])).toEqual([4, 1, 2]);
  // Loaded, but without a name.
  expect(inOrder(["Walk-in", "", "Ballad"], [], 2)).toEqual([1, 2, 3]);
});

test("the order of another show is not used", () => {
  const old = [song(3), song(1), song(4), song(2)];
  expect(fits(old, NAMES)).toBe(true);
  expect(fits(old, ["Walk-in", "Opener", "New One", "Another"])).toBe(true);
  expect(inOrder(["Walk-in", "New", "New One", "Another"], old)).toEqual([1, 2, 3, 4]);
  expect(fits([], NAMES)).toBe(false);
});

test("a song moves and the rest move along", () => {
  expect(move([1, 2, 3, 4], 1, 2)).toEqual([2, 3, 1, 4]);
  expect(move([1, 2, 3, 4], 4, 0)).toEqual([4, 1, 2, 3]);
  expect(move([1, 2, 3, 4], 2, 99)).toEqual([1, 3, 4, 2]);
  expect([isSlotOrder([1, 3, 9]), isSlotOrder([3, 1]), isSlotOrder([])]).toEqual([true, false, true]);
});

const DESK: MixerInfo = { ip: "10.0.0.2", name: "Desk", model: "XR18", firmware: "1.22" };
let emit: (event: MixerEvent) => void;
let store: MixerStore;
let list: Setlist;
let disk: Map<string, Song[]>;
let broken: boolean;
const tick = () => new Promise((resolve) => setTimeout(resolve));
const order = () => inOrder(Array.from({ length: 64 }, (_, i) => String(store.get(snapshotName(i + 1)) ?? "")), list.state.songs);

async function connect(target: { ip: string } | "demo" = { ip: DESK.ip }) {
  await store.connect(target);
  emit({ type: "sync", done: 1, total: 2 });
  emit({ type: "params", values: NAMES.map((name, i) => [snapshotName(i + 1), name]) });
  await tick();
}

beforeEach(() => {
  disk = new Map();
  broken = false;
  store = new MixerStore({
    discover: async () => [],
    connect: async (_ip, onEvent) => ((emit = onEvent), DESK),
    connectDemo: async (onEvent) => ((emit = onEvent), DESK),
    disconnect: async () => {},
    set: async () => {},
  });
  list = new Setlist(
    {
      read: async (mixer) => {
        if (broken) throw "The order could not be read.";
        return disk.get(mixer) ?? [];
      },
      save: async (mixer, songs) => {
        if (broken) throw "The order could not be saved.";
        disk.set(mixer, songs);
      },
    },
    store,
  );
});

test("the order is saved for this mixer and comes back, once all names are read", async () => {
  await connect();
  expect(list.state.ready).toBe(false);
  emit({ type: "sync", done: 2, total: 2 });
  expect(list.state.ready).toBe(true);
  list.arrange([4, 1, 2, 3]);
  await store.disconnect();
  expect(list.state).toMatchObject({ songs: [], ready: false });
  await connect();
  expect(order()).toEqual([4, 1, 2, 3]);
  // The mixer is read again after each song. Next must work meanwhile.
  emit({ type: "sync", done: 2, total: 2 });
  emit({ type: "sync", done: 0, total: 2 });
  expect(list.state.ready).toBe(true);
  list.arrange([1, 2, 3, 4]);
  await tick();
  expect(disk.get("Desk")).toEqual([]);
});

test("the phone is told no songs before all are known", async () => {
  disk.set("Desk", [song(4), song(2)]);
  await connect();
  expect(list.songs).toEqual([]);
  emit({ type: "sync", done: 2, total: 2 });
  expect(list.songs.map(({ name }) => name)).toEqual(["Closer", "Opener", "Walk-in", "Ballad"]);
  // Loaded, but without a name.
  emit({ type: "params", values: [["/-snap/index", 9]] });
  expect(list.songs.at(-1)).toEqual({ slot: 9, name: "Snapshot 9" });
  await store.disconnect();
  expect(list.songs).toEqual([]);
});

test("a song that is renamed here keeps its place", async () => {
  disk.set("Desk", [song(2), song(1)]);
  await connect();
  for (const slot of [1, 2]) {
    list.renamed(slot, `New ${slot}`);
    emit({ type: "params", values: [[snapshotName(slot), `New ${slot}`]] });
  }
  await tick();
  expect(order()).toEqual([2, 1, 3, 4]);
  expect(disk.get("Desk")).toEqual([song(2, "New 2"), song(1, "New 1")]);
});

test("the demo mixer never touches a saved order", async () => {
  disk.set("Desk", [song(2), song(1)]);
  await connect("demo");
  expect(order()).toEqual([1, 2, 3, 4]);
  list.arrange([3, 1, 2, 4]);
  await tick();
  expect(order()).toEqual([3, 1, 2, 4]);
  expect(disk.get("Desk")).toEqual([song(2), song(1)]);
});

test("a problem is shown, and the order still works until the app closes", async () => {
  broken = true;
  await connect();
  emit({ type: "sync", done: 2, total: 2 });
  expect(list.state).toMatchObject({ ready: true, problem: "The order could not be read." });
  list.arrange([3, 1, 2, 4]);
  await tick();
  expect(list.state.problem).toBe("The order could not be saved.");
  expect(order()).toEqual([3, 1, 2, 4]);
});
