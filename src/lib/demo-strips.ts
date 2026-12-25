import type { Change, ChannelCheck, Load, Place, Role, Roster, RosterEdit, SendReport, StripAccess, Value } from "./types";

const PROCESSING = /^\/ch\/\d\d\/(config\/(name|color)|preamp\/(hp|invert)|gate\/|eq\/|dyn\/)/;
const LATER = 86_400;

/** Strips for the browser demo: enough to design the screens against. The real rules are in crates/roster. */
export function demoStrips(mixer: Map<string, Value>, send: (values: [string, Value][]) => Promise<SendReport>): StripAccess {
  const contents = new Map<string, Map<string, Value>>();
  const base = (channel: number) => `/ch/${String(channel).padStart(2, "0")}`;
  const now = () => Math.floor(Date.now() / 1000);
  const key = (place: Place, mic = "") => [place.person, place.role, mic].join("|");
  const capture = (channel: number) =>
    new Map([...mixer].filter(([a]) => a.startsWith(base(channel)) && PROCESSING.test(a)).map(([a, v]) => [a.slice(6), v]));
  const inputOf = (channel: number) => Number(mixer.get(`${base(channel)}/config/insrc`)) + 1;
  const gainOf = (input: number) => Number(mixer.get(`/headamp/${String(input).padStart(2, "0")}/gain`)) * 72 - 12;

  const roster: Roster = {
    mics: ["ULX-D", "BLX", "Wired SM58"],
    people: Array.from({ length: 13 }, (_, i) => ({
      name: `Singer ${i + 1}`,
      roles: (i < 3 ? ["VP", "Bass", "Solo", "Ensemble"] : ["Ensemble", "Solo"]).map((name): Role => {
        contents.set(key({ person: `Singer ${i + 1}`, role: name, mic: "" }), capture(i + 1));
        return {
          name,
          strip: { saved: now() - 33 * LATER, earlier: i ? [] : [now() - 40 * LATER] },
          own: [],
          gains: [{ mic: i < 2 ? "ULX-D" : "BLX", db: Math.round(gainOf(i + 1) * 2) / 2, saved: now() - 33 * LATER }],
        };
      }),
    })),
    lineup: Array.from({ length: 16 }, (_, i) =>
      i < 13
        ? { person: `Singer ${i + 1}`, role: i < 3 ? ["VP", "Bass", "Ensemble"][i]! : "Ensemble", mic: i < 2 ? "ULX-D" : "BLX" }
        : { person: "", role: "", mic: "" },
    ),
  };
  const answer = () => structuredClone(roster);
  const personIn = ({ people }: Roster, name: string) => people.find((p) => p.name === name);
  const find = (place: Place) => personIn(roster, place.person)?.roles.find((r) => r.name === place.role);
  const taken = (names: string[], name: string) => {
    if (names.some((n) => n.toLowerCase() === name.toLowerCase())) throw new Error(`There already is a ${name}. Choose another name.`);
    return name;
  };

  const edit = (change: RosterEdit) => {
    const { people, mics } = roster;
    switch (change.type) {
      case "addMic":
        return void mics.push(taken(mics, change.name));
      case "addPerson":
        return void people.push({ name: taken(people.map((p) => p.name), change.name), roles: [] });
      case "addRole": {
        const roles = people.find((p) => p.name === change.person)!.roles;
        return void roles.push({ name: taken(roles.map((r) => r.name), change.name), strip: null, own: [], gains: [] });
      }
      case "assign":
        roster.lineup[change.channel - 1] = change.place;
        return;
      case "setGain": {
        const role = find(change.place)!;
        role.gains = role.gains.filter((gain) => gain.mic !== change.place.mic);
        if (change.db !== null) role.gains.push({ mic: change.place.mic, db: change.db, saved: now() });
        return;
      }
      default:
        throw new Error("The browser demo cannot do this.");
    }
  };

  const check = (loads: Load[]) => {
    const channels = loads.map(({ channel, place }): ChannelCheck => {
      const role = find(place);
      const strip = contents.get(key(place, place.mic)) ?? contents.get(key(place));
      if (!role || !place.mic || !strip) return { channel, found: false, changes: [], gain: null, kept: true };
      const saved = role.gains.find((gain) => gain.mic === place.mic);
      const input = inputOf(channel);
      const target = saved?.db ?? -12;
      const changes = [...strip]
        .filter(([leaf, value]) => mixer.get(base(channel) + leaf) !== value)
        .map(([leaf, value]): Change => {
          const part = leaf.startsWith("/config") ? "names" : leaf.startsWith("/preamp") ? "lowCut" : leaf.startsWith("/gate") ? "gate" : leaf.startsWith("/eq") ? "eq" : "compressor";
          return { address: base(channel) + leaf, part, before: null, after: String(value) };
        });
      if (Math.abs(gainOf(input) - target) > 0.3) {
        changes.push({ address: `/headamp/${String(input).padStart(2, "0")}/gain`, part: "gain", before: null, after: String(target) });
      }
      const gain = { input, now: Math.round(gainOf(input) * 2) / 2, target, saved: saved?.saved ?? null, elsewhere: null };
      return { channel, found: true, changes, gain, kept: true };
    });
    const warnings = channels.flatMap(({ channel, gain }) =>
      gain && gain.now !== null && gain.target - gain.now > 6
        ? [{ type: "gainRises" as const, input: gain.input, from: gain.now, to: gain.target, heardOn: { channels: [channel], anyOpen: true } }]
        : [],
    );
    return { channels, warnings, seen: "" };
  };

  return {
    read: async () => answer(),
    edit: async (change) => (edit(change), answer()),
    save: async ({ channel, place }, onlyThisMic) => {
      const role = find(place)!;
      contents.set(key(place, onlyThisMic ? place.mic : ""), capture(channel));
      const strip = { saved: now(), earlier: [] };
      if (onlyThisMic) role.own = [...role.own.filter(([mic]) => mic !== place.mic), [place.mic, strip]];
      else role.strip = { saved: now(), earlier: role.strip ? [...role.strip.earlier, role.strip.saved] : [] };
      edit({ type: "setGain", place, db: Math.round(gainOf(inputOf(channel)) * 2) / 2 });
      return answer();
    },
    check: async (loads) => check(loads),
    load: async (loads) =>
      send(
        loads.flatMap(({ channel, place }) => {
          const { gain } = check([{ channel, place }]).channels[0]!;
          const strip = contents.get(key(place, place.mic)) ?? contents.get(key(place)) ?? new Map<string, Value>();
          const values = [...strip].map(([leaf, value]): [string, Value] => [base(channel) + leaf, value]);
          return gain ? [...values, [`/headamp/${String(gain.input).padStart(2, "0")}/gain`, (gain.target + 12) / 72]] : values;
        }),
      ),
    recognize: async (channels) => {
      for (const channel of channels) {
        const place = roster.lineup[channel - 1]!;
        const role = personIn(roster, place.person)?.roles.find(({ name }) => {
          const seen = check([{ channel, place: { ...place, role: name } }]).channels[0]!;
          return seen.found && !seen.changes.some((change) => change.part !== "names");
        });
        place.role = role?.name ?? "";
      }
      return answer();
    },
    export: async () => true,
    import: async () => ({ name: "Example.json", people: 13, strips: 32 }),
    takeImport: async () => answer(),
  };
}
