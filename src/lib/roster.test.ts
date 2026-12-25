import { beforeEach, expect, test } from "vitest";
import { RosterDesk, differing, gainText, groupPeople, initRoster, stripIn, withPerson } from "./roster";
import { initStore } from "./store";
import type { Change, ChannelCheck, GainCheck, MixerEvent, Part, Role, Roster, StripAccess, Transport } from "./types";

const role = (name: string, gains: Role["gains"] = []): Role => ({ name, strip: { saved: 1, earlier: [] }, own: [], gains });
const ROSTER: Roster = {
  mics: ["Wireless", "Wired"],
  people: [
    { name: "One", roles: [role("Solo", [{ mic: "Wired", db: 40, saved: 5 }]), role("Bass", [{ mic: "Wireless", db: 12, saved: 9 }])] },
    { name: "Two", roles: [role("Ensemble")] },
    { name: "New", roles: [] },
  ],
  lineup: [],
};

const GAIN: GainCheck = { input: 3, now: 6, target: 12, saved: 1_795_392_000, elsewhere: null };
const check = (gain: GainCheck | null, parts: Part[] = []): ChannelCheck => ({
  channel: 3,
  found: true,
  gain,
  kept: true,
  changes: parts.map((part): Change => ({ address: "", part, before: null, after: "" })),
});
const PLACE = { person: "One", role: "Solo", mic: "Wired" };

test("the next person keeps the role and the mic that is on the channel", () => {
  expect(withPerson(ROSTER, { person: "Two", role: "Bass", mic: "Wired" }, "One")).toEqual({ person: "One", role: "Bass", mic: "Wired" });
  // Without that role, their first one. Without a mic, the one they used last.
  expect(withPerson(ROSTER, { person: "One", role: "Bass", mic: "" }, "Two")).toEqual({ person: "Two", role: "Ensemble", mic: "" });
  expect(withPerson(ROSTER, { person: "", role: "", mic: "" }, "One")).toEqual({ person: "One", role: "Solo", mic: "Wireless" });
  expect(withPerson(ROSTER, { person: "One", role: "Solo", mic: "Wired" }, "New")).toEqual({ person: "New", role: "", mic: "Wired" });
});

test("people are listed by channel, then by name, and found by name or role", () => {
  const nobody = { person: "", role: "", mic: "" };
  const roster: Roster = { ...ROSTER, lineup: [nobody, { ...nobody, person: "Two" }, { ...nobody, person: "One" }, { ...nobody, person: "Two" }] };
  const names = (find?: string) => {
    const { here, others } = groupPeople(roster, find);
    return [here.map((p) => `${p.person.name} ${p.channels.join("+")}`), others.map((p) => p.person.name)];
  };
  expect(names()).toEqual([["Two 2+4", "One 3"], ["New"]]);
  expect(names(" bass ")).toEqual([["One 3"], []]);
  expect(names("ne")).toEqual([["One 3"], ["New"]]);
  expect(groupPeople(ROSTER).others.map((p) => p.person.name)).toEqual(["New", "One", "Two"]);
});

test("a mic's own strip comes before the one for every mic", () => {
  const both: Role = { ...role("Solo"), own: [["Wired", { saved: 2, earlier: [] }]] };
  expect(stripIn(both, "Wired")).toMatchObject({ own: true, strip: { saved: 2 } });
  expect(stripIn(both, "Wireless")).toMatchObject({ own: false, strip: { saved: 1 } });
  expect(stripIn(undefined, "Wired")).toBeUndefined();
});

test("the gain says where it comes from, and never hides that there is none", () => {
  expect(gainText(check(GAIN), PLACE)).toMatch(/^Gain \+12 dB, now \+6 dB, saved Nov \d+, 2026\.$/);
  expect(gainText(check({ ...GAIN, now: 12 }), PLACE)).not.toContain("now");
  expect(gainText(check({ ...GAIN, input: 16 }), PLACE)).toContain("on input 16");
  const none = gainText(check({ ...GAIN, target: -12, saved: null, elsewhere: ["Bass", 18] }), PLACE);
  expect(none).toBe("No gain saved for Solo on Wired, so loading sets -12 dB, now +6 dB. As Bass it was +18 dB.");
  expect(gainText(check(null), PLACE)).toContain("stays as it is");
});

test("what differs is said in the order of the channel, once each", () => {
  expect(differing(check(GAIN, ["eq", "eq", "gain", "names"]))).toBe("Name or Color, Gain and EQ");
  expect(differing(check(GAIN, ["gate"]))).toBe("Gate");
});

let emit: (event: MixerEvent) => void;
let store: ReturnType<typeof initStore>;
const calls: string[] = [];

beforeEach(async () => {
  calls.length = 0;
  const transport = {
    connect: async (_ip: string, onEvent: typeof emit) => ((emit = onEvent), { ip: "", name: "", model: "", firmware: "" }),
    set: async () => void calls.push("set"),
  };
  store = initStore(transport as unknown as Transport);
  await store.connect({ ip: "" });
  emit({ type: "params", values: [["/ch/01/eq/1/g", 0.5]] });
});

test("the last move is part of what is saved, and a refusal leaves the library on screen", async () => {
  const access: Partial<StripAccess> = {
    read: async () => ROSTER,
    save: async () => (calls.push("save"), Promise.reject("The disk is full.")),
  };
  const desk = new RosterDesk(access as StripAccess);
  await desk.read();
  store.set("/ch/01/eq/1/g", 0.6);
  expect(await desk.save({ channel: 1, place: PLACE }, false)).toBe(false);
  expect(calls).toEqual(["set", "save"]);
  expect(desk.state).toEqual({ roster: ROSTER, problem: "The disk is full." });
});

test("a late report of progress does not look like sending again", async () => {
  await store.whileSending(async () => {
    emit({ type: "sending", done: 1, total: 2 });
    expect(store.status.sending).toBe(0.5);
  });
  emit({ type: "sending", done: 2, total: 2 });
  expect(store.status.sending).toBeUndefined();
  await expect(store.whileSending(() => Promise.reject(new Error("no")))).rejects.toThrow("no");
  expect(store.status.sending).toBeUndefined();
});

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

/** A desk that follows the store, and the channels it was asked about. */
function following(recognize: (channels: number[]) => Promise<Roster> = async () => ROSTER) {
  const asked: number[][] = [];
  const desk = initRoster({ recognize: (channels: number[]) => (asked.push(channels), recognize(channels)) } as unknown as StripAccess);
  emit({ type: "params", values: [["/-snap/index", 3]] });
  emit({ type: "sync", done: 10, total: 10 });
  return { desk, asked };
}

test("the lineup follows a snapshot loaded here or on another device, but not connecting or saving", async () => {
  const { asked } = following();
  await flush();
  expect(asked).toEqual([]);

  store.trigger("/-snap/save", 5);
  emit({ type: "params", values: [["/-snap/index", 5]] });
  await flush();
  expect(asked).toEqual([]);

  // Only once the mixer has been read again.
  emit({ type: "sync", done: 0, total: 10 });
  emit({ type: "params", values: [["/-snap/index", 6]] });
  await flush();
  expect(asked).toEqual([]);
  emit({ type: "sync", done: 10, total: 10 });
  await flush();
  expect(asked).toEqual([Array.from({ length: 16 }, (_, i) => i + 1)]);

  // The same one again: the mixer reports nothing new.
  store.trigger("/-snap/load", 6);
  await flush();
  expect(asked).toHaveLength(2);
  expect(calls.at(-1)).toBe("set");
});

test("a dropout while the lineup catches up does not lose the song", async () => {
  let fail = true;
  const { desk, asked } = following(async () => {
    if (!fail) return ROSTER;
    emit({ type: "link", link: "lost" });
    throw new Error("The mixer does not answer.");
  });
  desk.follow([4]);
  await flush();
  expect(asked).toEqual([[4]]);
  expect(desk.state).toMatchObject({ outdated: true });
  expect(desk.state.roster).toBeUndefined();
  fail = false;
  emit({ type: "link", link: "online" });
  await flush();
  expect(asked).toEqual([[4], [4]]);
  expect(desk.state).toEqual({ roster: ROSTER, outdated: false });
  // What was loaded on one mixer says nothing about the next.
  emit({ type: "link", link: "lost" });
  desk.follow();
  store.disconnect().catch(() => undefined);
  expect(desk.state.outdated).toBe(false);
});
