import { useCallback, useSyncExternalStore } from "react";
import { recall, remember } from "./prefs";
import { mixer, useNumber, type MixerStore } from "./store";
import { channels, dcas, groupBits, lineIn, type Strip } from "./strips";

/**
 * Makes Solo count for the PA as well. The mixer's own Solo only reaches the headphones,
 * so while this is on, every input that is not soloed gets muted, and afterwards
 * exactly those are unmuted again. FX returns stay on, so a soloed voice keeps its reverb.
 *
 * It fails towards doing nothing: a dropout or a loaded snapshot turns it off. Whatever
 * it had muted by then stays muted until someone says otherwise.
 */

export const INPUTS: Strip[] = [...channels, lineIn];
/** Whether the headphones hear solo before or after the fader. Channels and buses have a setting each, and go together here. */
export const SOLO_POINT = ["/config/solo/chmode", "/config/solo/busmode"] as const;
/** 0 before the fader, 1 after it, and nothing if channels and buses differ. */
export function useSoloPoint(): number | undefined {
  const [channel, bus] = [useNumber(SOLO_POINT[0]), useNumber(SOLO_POINT[1])];
  return channel === bus ? channel : undefined;
}

/** Which strips are muted, and on which mixer. */
const LEFT_MUTED = "paSoloMuted";

const isOn = (store: MixerStore, address: string) => store.get(address) === 1;
const dcaBits = (store: MixerStore, strip: Strip) => Number(store.get(groupBits(strip, "dca")) ?? 0);

/** The inputs to be heard: soloed themselves, or in a soloed DCA. None if nothing is soloed. */
export function soloedInputs(store: MixerStore): Strip[] {
  const bits = dcas.reduce((sum, dca, i) => sum | (isOn(store, dca.solo) ? 1 << i : 0), 0);
  return INPUTS.filter((strip) => isOn(store, strip.solo) || (dcaBits(store, strip) & bits) !== 0);
}

export interface PaSoloState {
  on: boolean;
  /** Strips that are muted only because of this. */
  muted: readonly string[];
}

const NOTHING: PaSoloState = { on: false, muted: [] };

export class PaSolo {
  state: PaSoloState = NOTHING;
  private listeners = new Set<() => void>();
  private stops: (() => void)[] = [];
  private lastLink = "online";
  private lastPhase = "disconnected";
  private busy = false;

  constructor(private readonly store: MixerStore) {
    store.subscribeStatus(() => this.onStatus());
    store.subscribe("/-snap/index", () => this.onSnapshot());
    // A strip that is unmuted by hand is no longer ours to unmute.
    for (const strip of INPUTS) store.subscribe(strip.on, () => this.onMute(strip));
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  /** Everything this depends on has been read. */
  get ready() {
    const { store } = this;
    const needed = INPUTS.flatMap((strip) => [strip.on, strip.solo, groupBits(strip, "dca")]);
    return store.editable && needed.every((address) => store.get(address) !== undefined);
  }

  turnOn() {
    if (this.state.on || !this.ready) return;
    this.update({ on: true });
    const watched = [
      ...INPUTS.flatMap((strip) => [strip.solo, groupBits(strip, "dca")]),
      ...dcas.map((dca) => dca.solo),
    ];
    this.stops = watched.map((address) => this.store.subscribe(address, () => this.apply()));
    this.apply();
  }

  /** Turns it off and unmutes what it had muted. */
  turnOff() {
    this.stopWatching();
    this.unmute();
  }

  /** Forgets the strips that a dropout left muted. They stay muted. */
  leaveMuted() {
    this.stopWatching();
    this.update({ muted: [] });
  }

  private unmute() {
    if (!this.store.editable) return;
    this.busy = true;
    for (const strip of INPUTS) if (this.state.muted.includes(strip.id)) this.store.setQuietly(strip.on, 1);
    this.busy = false;
    this.update({ muted: [] });
  }

  private apply() {
    if (!this.state.on || !this.store.editable) return;
    const heard = new Set(soloedInputs(this.store));
    const muted = new Set(this.state.muted);
    this.busy = true;
    // Mute before unmuting, so that nothing is ever louder than either mix.
    for (const strip of INPUTS) {
      if (heard.size && !heard.has(strip) && isOn(this.store, strip.on)) {
        this.store.setQuietly(strip.on, 0);
        muted.add(strip.id);
      }
    }
    for (const strip of INPUTS) {
      if (muted.has(strip.id) && (!heard.size || heard.has(strip))) {
        this.store.setQuietly(strip.on, 1);
        muted.delete(strip.id);
      }
    }
    this.busy = false;
    this.update({ muted: [...muted] });
  }

  private onMute(strip: Strip) {
    if (this.busy || !isOn(this.store, strip.on)) return;
    if (this.state.muted.includes(strip.id)) {
      this.update({ muted: this.state.muted.filter((id) => id !== strip.id) });
    }
  }

  /** The snapshot brought mutes of its own. Ours are gone. */
  private onSnapshot() {
    if (this.state.on || this.state.muted.length) this.leaveMuted();
  }

  private onStatus() {
    const { link, phase } = this.store.status;
    if (link === this.lastLink && phase === this.lastPhase) return;
    // The app may have been closed, or have crashed, while strips were muted.
    if (phase === "connected" && this.lastPhase !== "connected") {
      const [mixer, ids = ""] = recall(LEFT_MUTED)?.split("\n") ?? [];
      const left = mixer === this.store.status.info?.name ? ids.split(" ") : [];
      const still = INPUTS.filter((strip) => left.includes(strip.id) && !isOn(this.store, strip.on));
      this.update({ on: false, muted: this.store.status.demo ? [] : still.map((strip) => strip.id) });
    }
    if (link === "lost" || phase !== "connected") this.stopWatching();
    [this.lastLink, this.lastPhase] = [link, phase];
  }

  private stopWatching() {
    this.stops.forEach((stop) => stop());
    this.stops = [];
    if (this.state.on) this.update({ on: false });
  }

  private update(change: Partial<PaSoloState>) {
    this.state = { ...this.state, ...change };
    if (change.muted) {
      const { demo, info } = this.store.status;
      if (!demo && info) remember(LEFT_MUTED, `${info.name}\n${change.muted.join(" ")}`);
      const addresses = INPUTS.filter((strip) => change.muted!.includes(strip.id)).map((strip) => strip.on);
      void this.store.transport.unmuteOnClose?.(addresses);
    }
    this.listeners.forEach((listener) => listener());
  }
}

let current: PaSolo | undefined;
/** One for the mixer. A file has no sound, so it has none. */
export const paSolo = () => (current ??= new PaSolo(mixer()));

export function usePaSolo(): PaSoloState {
  const solo = paSolo();
  return useSyncExternalStore(solo.subscribe, () => solo.state);
}

/** The inputs that are soloed now, as one value that only changes when they do. */
export function useSoloedInputs(): Strip[] {
  const store = mixer();
  const subscribe = useCallback(
    (listener: () => void) => {
      const addresses = [...INPUTS, ...dcas].flatMap((strip) => [strip.solo, groupBits(strip, "dca")]);
      const stops = addresses.map((address) => store.subscribe(address, listener));
      return () => stops.forEach((stop) => stop());
    },
    [store],
  );
  const ids = useSyncExternalStore(subscribe, () => soloedInputs(store).map((strip) => strip.id).join(" "));
  return INPUTS.filter((strip) => ids.split(" ").includes(strip.id));
}
