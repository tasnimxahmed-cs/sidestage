import { beforeEach, expect, test, vi } from "vitest";
import { FileDesk } from "./files";
import type { FileAccess, FileInfo, Value } from "./types";

const FADER = "/ch/01/mix/fader";
const INFO: FileInfo = { name: "Song.scn", kind: "scene", changed: false, missingLines: 0, unreadEffects: [] };

let held: Map<string, Value>;
let calls: string[];
let saved: FileInfo | undefined;
let files: FileDesk;
const set = vi.fn<FileAccess["set"]>();

beforeEach(async () => {
  held = new Map<string, Value>([[FADER, 0.5]]);
  calls = [];
  set.mockReset().mockImplementation(async (address, value) => {
    await Promise.resolve();
    calls.push("set");
    held.set(address, value);
  });
  saved = INFO;
  const unused = () => Promise.reject(new Error("not used"));
  files = new FileDesk({
    open: async () => INFO,
    capture: async () => (calls.push("capture"), { ...INFO, changed: true }),
    save: async () => (calls.push("save"), saved),
    close: async () => void calls.push("close"),
    values: async () => [...held],
    set,
    compare: async () => (calls.push("compare"), []),
    check: unused,
    send: unused,
    stop: unused,
  });
  await files.open("scene");
});

test("a file can be edited like a mixer, and is then unsaved", async () => {
  expect(files.desk.get(FADER)).toBe(0.5);
  expect(files.desk.editable).toBe(true);
  files.desk.set(FADER, 0.75);
  await files.desk.settled();
  expect(held.get(FADER)).toBe(0.75);
  expect(files.state.info?.changed).toBe(true);
});

test("the last move is in the file before it is saved or compared", async () => {
  files.desk.set(FADER, 0.75);
  await files.save();
  files.desk.set(FADER, 0.8);
  await files.compare(1);
  expect(calls).toEqual(["set", "save", "set", "compare"]);
  expect(files.state.info?.changed).toBe(true);
});

test("an edit the file refuses does not stay on screen", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  set.mockRejectedValueOnce(new Error("no"));
  files.desk.set(FADER, 0.9);
  await files.desk.settled();
  expect(files.desk.get(FADER)).toBe(0.5);
  expect(files.state.info?.changed).toBe(false);
});

test("every part is ticked at first, and choices last until another file is opened", async () => {
  expect(files.state.choice.leftParts.size).toBe(0);
  files.choose({ leftParts: new Set(["mutes"]) });
  await files.compare(1);
  expect([...files.state.choice.leftParts]).toEqual(["mutes"]);
  await files.open("scene");
  expect(files.state.choice.leftParts.size).toBe(0);
});

test("saving a scene opens it, unless the dialog was cancelled", async () => {
  await files.close();
  calls = [];
  saved = undefined;
  await files.saveScene();
  expect(calls).toEqual(["capture", "save", "close"]);
  expect(files.state.info).toBeUndefined();
  saved = INFO;
  await files.saveScene();
  expect(files.state.info?.name).toBe("Song.scn");
});

test("another effect in a file shows the settings it starts with", async () => {
  held.set("/fx/2/type", 0);
  held.set("/fx/2/par/01", 0.1);
  await files.open("scene");
  set.mockImplementation(async (address, value) => {
    held.set(address, value);
    held.set("/fx/2/par/01", 0.7);
  });
  files.desk.set("/fx/2/type", 20);
  await files.desk.settled();
  expect(files.desk.get("/fx/2/par/01")).toBe(0.7);
});
