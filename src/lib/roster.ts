import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { PARTS, db } from "./describe";
import { type Status, mixer, useStatus } from "./store";
import type { ChannelCheck, Load, Part, Person, Place, Role, Roster, RosterEdit, SavedStrip, StripAccess, StripCheck } from "./types";

export const NOBODY: Place = { person: "", role: "", mic: "" };

export const isComplete = ({ person, role, mic }: Place) => Boolean(person && role && mic);

/* ---- The library on screen ------------------------------------------------ */

export interface RosterState {
  roster?: Roster;
  /** Why there is no library, or why the last change was not saved. */
  problem?: string;
  /** Another song was loaded, and the lineup is still that of the one before. */
  outdated?: boolean;
}

const ALL_CHANNELS = Array.from({ length: 16 }, (_, i) => i + 1);

/** Whether what the mixer is set to is known and stands still. */
const isReady = ({ phase, link, sync, sending }: Status) =>
  phase === "connected" && link === "online" && sync === 1 && sending === undefined;

/** The library of strips. The desktop side keeps it. This shows what it answered last. */
export class RosterDesk {
  state: RosterState = {};
  private listeners = new Set<() => void>();

  constructor(private readonly access: StripAccess) {}

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  /** Every answer is the whole library, so nothing on screen can drift from the file. */
  private async take(answer: Promise<Roster>) {
    try {
      this.show({ roster: await answer, problem: undefined });
      return true;
    } catch (error) {
      this.show({ problem: String(error) });
      return false;
    }
  }

  private show(state: RosterState) {
    this.state = { ...this.state, ...state };
    this.listeners.forEach((listener) => listener());
  }

  read = () => this.take(this.access.read());
  edit = (edit: RosterEdit) => this.take(this.access.edit(edit));
  assign = (channel: number, place: Place) => this.edit({ type: "assign", channel, place });
  takeImport = () => this.take(this.access.takeImport());

  async save(load: Load, onlyThisMic: boolean) {
    // The last move of a control must be part of what is saved.
    await mixer().settled();
    return this.take(this.access.save(load, onlyThisMic));
  }

  async check(loads: Load[]) {
    await mixer().settled();
    return this.access.check(loads);
  }

  load(loads: Load[], seen: string) {
    return mixer().whileSending(() => this.access.load(loads, seen));
  }

  private unread = new Set<number>();
  private following = false;

  /** Another song was loaded: as soon as the mixer has been read, the lineup says who is on these channels. */
  follow(channels: readonly number[] = ALL_CHANNELS) {
    for (const channel of channels) this.unread.add(channel);
    this.show({ outdated: true });
    void this.catchUp();
  }

  /** Does what is left to do, if the mixer is ready for it. */
  catchUp = async () => {
    // What was loaded on one mixer says nothing about the next.
    if (mixer().status.phase !== "connected" && this.unread.size) {
      this.unread.clear();
      this.show({ outdated: false });
    }
    if (!this.unread.size || this.following || !isReady(mixer().status)) return;
    const channels = [...this.unread];
    this.unread.clear();
    this.following = true;
    try {
      // A snapshot asked for a moment ago must be on its way first.
      await mixer().settled();
      this.show({ roster: await this.access.recognize(channels), problem: undefined });
    } catch (error) {
      // Interrupted by a dropout or by the next song: again once the mixer has been read.
      if (!isReady(mixer().status)) for (const channel of channels) this.unread.add(channel);
      else console.error("Could not recognize the strips:", error);
    } finally {
      this.following = false;
    }
    if (this.unread.size) void this.catchUp();
    else this.show({ outdated: false });
  };

  export = () => this.access.export();
  import = () => this.access.import();
}

let current: RosterDesk | undefined;
export function initRoster(access: StripAccess): RosterDesk {
  const desk = (current = new RosterDesk(access));
  mixer().onSong(() => desk.follow());
  mixer().subscribeStatus(() => void desk.catchUp());
  return desk;
}
export function rosterDesk(): RosterDesk {
  if (!current) throw new Error("The strips are not ready.");
  return current;
}

export function useRoster(): RosterState {
  const desk = rosterDesk();
  const state = useSyncExternalStore(desk.subscribe, () => desk.state);
  // Another window or a file copied into place can have changed it since the last look.
  useEffect(() => void desk.read(), [desk]);
  return state;
}

/* ---- What loading would do -------------------------------------------------- */

const CHECK_MS = 500;
const WATCHED = /^\/ch\/\d\d\/(config|preamp|gate|eq|dyn)\/|^\/headamp\/\d\d\/gain$/;

/**
 * Compares channels with their strips, again whenever either changes. Undefined until it has been
 * answered, so that nothing is shown on a guess.
 */
export function useStripCheck(loads: Load[], roster: Roster | undefined) {
  const desk = rosterDesk();
  const { outdated } = useSyncExternalStore(desk.subscribe, () => desk.state);
  // Nothing can be loaded from the lineup of the song before.
  const ready = isReady(useStatus()) && !outdated;
  const key = JSON.stringify(loads);
  const [answer, setAnswer] = useState<{ key: string; check: StripCheck }>();
  const [problem, setProblem] = useState<string>();
  const round = useRef(0);

  useEffect(() => {
    // After sending or a dropout the mixer is read again. Until then the last answer may no longer be true.
    if (!ready) setAnswer(undefined);
    if (!ready || !roster || key === "[]") return;
    const ask = async () => {
      const mine = ++round.current;
      try {
        const check = await rosterDesk().check(JSON.parse(key) as Load[]);
        if (mine !== round.current) return;
        setAnswer({ key, check });
        setProblem(undefined);
      } catch (error) {
        if (mine === round.current) setProblem(String(error));
      }
    };
    void ask();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stop = mixer().watch(WATCHED, () => {
      clearTimeout(timer);
      timer = setTimeout(() => void ask(), CHECK_MS);
    });
    return () => {
      round.current += 1;
      clearTimeout(timer);
      stop();
    };
  }, [ready, roster, key]);

  return { check: ready && answer?.key === key ? answer.check : undefined, problem: ready ? problem : undefined };
}

/** The same array for as long as it says the same. */
export const useLoads = (loads: Load[]) => {
  const key = JSON.stringify(loads);
  return useMemo(() => JSON.parse(key) as Load[], [key]);
};

/* ---- Choosing ---------------------------------------------------------------- */

export const personIn = (roster: Roster, name: string): Person | undefined => roster.people.find((p) => p.name === name);
export const roleIn = (roster: Roster, place: Place): Role | undefined =>
  personIn(roster, place.person)?.roles.find((role) => role.name === place.role);

/** Everyone whose name or role has these letters: who is in the lineup first, by channel, then the others by name. */
export function groupPeople({ people, lineup }: Roster, find = "") {
  const letters = find.trim().toLowerCase();
  const found = people
    .filter(({ name, roles }) => [name, ...roles.map((role) => role.name)].some((text) => text.toLowerCase().includes(letters)))
    .map((person) => ({ person, channels: lineup.flatMap((place, i) => (place.person === person.name ? [i + 1] : [])) }));
  return {
    here: found.filter((p) => p.channels.length).sort((a, b) => a.channels[0]! - b.channels[0]!),
    others: found.filter((p) => !p.channels.length).sort((a, b) => a.person.name.localeCompare(b.person.name)),
  };
}

/** The strip a place uses: its microphone's own, or the one for all of them. */
export function stripIn(role: Role | undefined, mic: string): { strip: SavedStrip; own: boolean } | undefined {
  const own = role?.own.find(([name]) => name === mic)?.[1];
  if (own) return { strip: own, own: true };
  return role?.strip ? { strip: role.strip, own: false } : undefined;
}

/** The microphone this person used last. */
const lastMic = (person: Person | undefined) =>
  person?.roles.flatMap((role) => role.gains).reduce<{ mic: string; saved: number } | undefined>(
    (last, gain) => (last && last.saved >= gain.saved ? last : gain),
    undefined,
  )?.mic;

/** Someone else sings here: in the same role if they have it, and into the microphone that is on this channel. */
export function withPerson(roster: Roster, place: Place, name: string): Place {
  const person = personIn(roster, name);
  const role = person?.roles.find((r) => r.name === place.role) ?? person?.roles[0];
  return { person: name, role: role?.name ?? "", mic: place.mic || lastMic(person) || "" };
}

/* ---- Words ------------------------------------------------------------------- */

export const day = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString("en-US", { day: "numeric", month: "short", year: "numeric" });

const list = (words: string[]) => (words.length < 2 ? words.join("") : `${words.slice(0, -1).join(", ")} and ${words.at(-1)}`);

const SHORT: Partial<Record<Part, string>> = { names: "Name or Color", gain: "Gain", lowCut: "Low Cut" };

/** The parts of a channel that are not as in its strip. */
export function differing({ changes }: ChannelCheck): string {
  return list(PARTS.filter(({ id }) => changes.some((change) => change.part === id)).map(({ id, label }) => SHORT[id] ?? label));
}

/** What the gain is and where it comes from, in one or two sentences. */
export function gainText({ gain, channel }: ChannelCheck, { mic, role }: Place): string {
  if (!gain) return "This channel does not listen to a mic input, so its level stays as it is.";
  const where = gain.input === channel ? "" : ` on input ${gain.input}`;
  const now = gain.now === null ? "" : `, now ${db(gain.now)}`;
  if (gain.saved === null) {
    const other = gain.elsewhere && ` As ${gain.elsewhere[0]} it was ${db(gain.elsewhere[1])}.`;
    return `No gain saved for ${role} on ${mic}, so loading sets ${db(gain.target)}${where}${now}.${other ?? ""}`;
  }
  const same = gain.now !== null && Math.abs(gain.now - gain.target) < 0.05;
  return `Gain ${db(gain.target)}${where}${same ? "" : now}, saved ${day(gain.saved)}.`;
}
