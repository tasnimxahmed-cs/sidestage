import { useSyncExternalStore } from "react";
import { mixer, type MixerStore } from "./store";
import { snapshotName } from "./strips";
import type { SetlistAccess, Song } from "./types";

export const SLOTS = Array.from({ length: 64 }, (_, i) => i + 1);

/**
 * Whether a saved order is about the snapshots that are on the mixer now. Slots are used again for the next show, and
 * an old order would then send Next to the wrong song. A few songs that were replaced or renamed do not matter.
 */
export function fits(songs: Song[], names: string[]): boolean {
  const same = songs.filter(({ slot, name }) => names[slot - 1] === name).length;
  return same > 0 && same * 2 >= songs.length;
}

/** The slots that are in use, in the order of the show. Ones that were never placed follow at the end. */
export function inOrder(names: string[], songs: Song[], current = 0): number[] {
  // The one that is loaded counts even without a name, or nothing would be next to it.
  const used = SLOTS.filter((slot) => names[slot - 1] || slot === current);
  if (!fits(songs, names)) return used;
  const placed = songs.map(({ slot }) => slot).filter((slot) => used.includes(slot));
  return [...placed, ...used.filter((slot) => !placed.includes(slot))];
}

export const isSlotOrder = (order: number[]) => order.every((slot, i) => i === 0 || slot > order[i - 1]!);

/** Moves one song to another place, counted from 0. The rest move along. */
export function move(order: number[], slot: number, to: number): number[] {
  const rest = order.filter((other) => other !== slot);
  const place = Math.min(Math.max(to, 0), rest.length);
  return [...rest.slice(0, place), slot, ...rest.slice(place)];
}

export interface SetlistState {
  songs: Song[];
  /** False until the order and all names have been read. Before that, Next could skip a song. */
  ready: boolean;
  /** Why the order is not the saved one, or why it was not saved. */
  problem?: string;
}

const NOTHING: SetlistState = { songs: [], ready: false };

/** The order of the songs on the mixer that is connected. The demo mixer's is forgotten afterwards. */
export class Setlist {
  state = NOTHING;
  private listeners = new Set<() => void>();
  private connected = false;
  private opened = false;
  private saving: Promise<void> = Promise.resolve();

  constructor(
    private readonly access: SetlistAccess,
    private readonly store: MixerStore,
  ) {
    store.subscribeStatus(() => this.follow());
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  private show(state: Partial<SetlistState>) {
    this.state = { ...this.state, ...state };
    this.listeners.forEach((listener) => listener());
  }

  /** The name a mixer's order is kept under. None for the demo mixer. */
  private get key(): string | undefined {
    const { demo, info } = this.store.status;
    return demo ? undefined : info?.name || info?.model;
  }

  private follow() {
    const { phase, sync, link } = this.store.status;
    const connected = phase === "connected";
    if (connected !== this.connected) {
      this.connected = connected;
      this.opened = false;
      this.show({ ...NOTHING, problem: undefined });
      if (connected) void this.open();
    }
    // Later the mixer is read again after each song, but by then all names are known.
    if (this.opened && !this.state.ready && link === "online" && sync === 1) this.show({ ready: true });
  }

  private async open() {
    const key = this.key;
    let found: Partial<SetlistState> = {};
    try {
      if (key) found = { songs: await this.access.read(key) };
    } catch (error) {
      found = { problem: String(error) };
    }
    // Another mixer can have been connected in the meantime.
    if (!this.connected || this.key !== key) return;
    this.opened = true;
    this.show(found);
    this.follow();
  }

  private names = () => SLOTS.map((slot) => String(this.store.get(snapshotName(slot)) ?? ""));

  /** All songs in the order of the show. None until it is known, because the one after could then be the wrong one. */
  get songs(): Song[] {
    if (!this.state.ready) return [];
    const names = this.names();
    const current = Number(this.store.get("/-snap/index") ?? 0);
    return inOrder(names, this.state.songs, current).map((slot) => ({ slot, name: names[slot - 1] || `Snapshot ${slot}` }));
  }

  /** Keeps this order. */
  arrange(order: number[]) {
    const names = this.names();
    const songs = isSlotOrder(order) ? [] : order.filter((slot) => names[slot - 1]).map((slot) => ({ slot, name: names[slot - 1]! }));
    void this.keep(songs);
  }

  /** A song that gets another name here is still in the same place of the show. */
  renamed(slot: number, name: string) {
    const { songs } = this.state;
    if (!songs.some((song) => song.slot === slot) || !fits(songs, this.names())) return;
    void this.keep(songs.map((song) => (song.slot === slot ? { slot, name } : song)));
  }

  private keep(songs: Song[]): Promise<void> {
    const key = this.key;
    this.show({ songs, problem: undefined });
    if (!key) return Promise.resolve();
    // One after the other, so that an older order never lands on top of a newer one.
    this.saving = this.saving.then(() => this.access.save(key, songs)).catch((error: unknown) => this.show({ problem: String(error) }));
    return this.saving;
  }
}

let current: Setlist | undefined;
export const initSetlist = (access: SetlistAccess) => (current = new Setlist(access, mixer()));
export function setlist(): Setlist {
  if (!current) throw new Error("The setlist is not ready.");
  return current;
}

export function useSetlist(): SetlistState {
  const list = setlist();
  return useSyncExternalStore(list.subscribe, () => list.state);
}
