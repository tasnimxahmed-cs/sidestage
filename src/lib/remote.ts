import { useSyncExternalStore } from "react";
import type { Setlist } from "./setlist";
import { mixer, type MixerStore } from "./store";
import type { Invitation, RemoteAccess } from "./types";

export interface RemoteState {
  /** Undefined while it is off. */
  invitation?: Invitation;
  problem?: string;
}

/** The page for a phone. The desktop side serves it. This switches it on, and tells it the order of the songs. */
export class PhoneRemote {
  state: RemoteState = {};
  private listeners = new Set<() => void>();
  private told = "[]";

  constructor(
    private readonly access: RemoteAccess,
    private readonly setlist: Setlist,
    store: MixerStore,
  ) {
    setlist.subscribe(() => this.tell());
    store.watch(/^\/-snap\/(index|\d\d\/name)$/, () => this.tell());
    void this.look();
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  private async take(answer: Promise<Invitation | null>) {
    try {
      this.state = { invitation: (await answer) ?? undefined };
    } catch (error) {
      this.state = { ...this.state, problem: String(error) };
    }
    this.listeners.forEach((listener) => listener());
  }

  /** Asks again, for example how many phones there are. */
  look = () => this.take(this.access.read());
  turn = (on: boolean) => this.take(this.access.turn(on));

  /** Also while it is off, so that it is right from the first moment. */
  private tell() {
    const { songs } = this.setlist;
    const text = JSON.stringify(songs);
    if (text === this.told) return;
    this.told = text;
    this.access.songs(songs).catch((error: unknown) => console.error("Could not tell the phone remote the songs:", error));
  }
}

let current: PhoneRemote | undefined;
export const initRemote = (access: RemoteAccess, setlist: Setlist) => (current = new PhoneRemote(access, setlist, mixer()));
export function phoneRemote(): PhoneRemote {
  if (!current) throw new Error("The phone remote is not ready.");
  return current;
}

export function useRemote(): RemoteState {
  const remote = phoneRemote();
  return useSyncExternalStore(remote.subscribe, () => remote.state);
}
