import { createContext, useCallback, useContext, useSyncExternalStore } from "react";
import { History, type HistoryState } from "./history";
import type { Health, LinkState, MixerEvent, MixerInfo, Transport, Value } from "./types";

export interface Status {
  phase: "disconnected" | "connecting" | "connected";
  link: LinkState;
  info?: MixerInfo;
  /** 0..1 while reading the mixer, 1 when finished. */
  sync: number;
  /** 0..1 while a file is on its way to the mixer. */
  sending?: number;
  demo: boolean;
}

type Listener = () => void;
type MeterListener = (values: number[]) => void;

const DISCONNECTED: Status = { phase: "disconnected", link: "online", sync: 0, demo: false };

/**
 * Holds a desk's state for the interface: the mixer, or a file that is being edited. Components subscribe to single
 * addresses, so moving one fader re-renders one strip and nothing else.
 */
export class MixerStore {
  private values = new Map<string, Value>();
  /** Shown since before a dropout, and not reported again yet. */
  private old = new Set<string>();
  /**
   * Another number once everything may have changed: after a dropout, and with another song. Whatever is being
   * dragged then has to be let go, or its old level would come back into the new mix.
   */
  grip = 0;
  private listeners = new Map<string, Set<Listener>>();
  private statusListeners = new Set<Listener>();
  private watchers = new Set<{ pattern: RegExp; listener: Listener }>();
  private meterListeners = new Map<number, Set<MeterListener>>();
  private outgoing = new Map<string, Value>();
  private flushScheduled = false;
  private inFlight = new Set<Promise<void>>();
  /** Ignores events from a connection that has since been replaced. */
  private generation = 0;
  /** The slot this app saves to. Its number then changes, but nothing in the mix does. */
  private savedTo?: Value;
  private songListeners = new Set<Listener>();
  readonly history = new History(this);
  status: Status = DISCONNECTED;
  /** Apart from the status, because it is new every second. */
  health?: Health;
  private healthListeners = new Set<Listener>();

  constructor(readonly transport: Pick<Transport, "discover" | "connect" | "connectDemo" | "disconnect" | "set" | "unmuteOnClose">) {}

  get(address: string): Value | undefined {
    return this.values.get(address);
  }

  /** Whether the mixer has reported this since it was last reached. */
  isFresh(address: string): boolean {
    return this.values.has(address) && !this.old.has(address);
  }

  subscribe(address: string, listener: Listener): () => void {
    const set = this.listeners.get(address) ?? new Set();
    this.listeners.set(address, set.add(listener));
    return () => {
      set.delete(listener);
      if (!set.size) this.listeners.delete(address);
    };
  }

  /** Tells of every change to an address like this. For what depends on many: controls subscribe to one. */
  watch(pattern: RegExp, listener: Listener): () => void {
    const watcher = { pattern, listener };
    this.watchers.add(watcher);
    return () => void this.watchers.delete(watcher);
  }

  subscribeStatus = (listener: Listener) => {
    this.statusListeners.add(listener);
    return () => void this.statusListeners.delete(listener);
  };

  subscribeHealth = (listener: Listener) => {
    this.healthListeners.add(listener);
    return () => void this.healthListeners.delete(listener);
  };

  private setHealth(health: Health | undefined) {
    this.health = health;
    this.healthListeners.forEach((listener) => listener());
  }

  /** Tells when a snapshot is being loaded, here or on another device. The mixer is still to be read again then. */
  onSong(listener: Listener): () => void {
    this.songListeners.add(listener);
    return () => void this.songListeners.delete(listener);
  }

  onMeters(id: number, listener: MeterListener): () => void {
    const set = this.meterListeners.get(id) ?? new Set();
    this.meterListeners.set(id, set.add(listener));
    return () => void set.delete(listener);
  }

  get editable() {
    return this.status.phase === "connected" && this.status.link === "online";
  }

  /** Shows the change at once and sends it, at most once per frame per control. */
  set(address: string, value: Value) {
    if (!this.editable) return;
    this.history.record(address, value);
    this.setQuietly(address, value);
  }

  /** The same, for a change that the app makes by itself, so that undo passes over it. */
  setQuietly(address: string, value: Value) {
    if (!this.editable) return;
    this.apply(address, value);
    this.outgoing.set(address, value);
    if (this.flushScheduled) return;
    this.flushScheduled = true;
    // Not requestAnimationFrame: that stops while the window is hidden.
    setTimeout(() => this.flush(), 8);
  }

  /** Fires an action such as loading a snapshot, after any pending changes. */
  trigger(address: string, value: number) {
    if (!this.editable) return;
    this.flush();
    // An old value must not come back into another song.
    if (address === "/-snap/load") this.letGo();
    if (address === "/-snap/save" && this.get("/-snap/index") !== value) this.savedTo = value;
    this.send(address, value);
    // The same snapshot again brings no news from the mixer, so it is told from here.
    if (address === "/-snap/load") this.songListeners.forEach((listener) => listener());
  }

  private flush() {
    this.flushScheduled = false;
    const batch = [...this.outgoing];
    this.outgoing.clear();
    for (const [address, value] of batch) this.send(address, value);
  }

  private send(address: string, value: Value) {
    const sent = this.transport
      .set(address, value)
      .catch((error: unknown) => {
        // Being offline is already on screen, and values are re-read afterwards.
        if (this.status.link === "online") console.error(`Could not set ${address}:`, error);
      })
      .finally(() => this.inFlight.delete(sent));
    this.inFlight.add(sent);
  }

  /** Waits until every change made so far has been handed over. */
  async settled() {
    this.flush();
    await Promise.all(this.inFlight);
  }

  /** Shows a file instead of a mixer. */
  show(name: string, values: [string, Value][]) {
    this.generation += 1;
    this.history.clear();
    this.values.clear();
    this.old.clear();
    this.outgoing.clear();
    for (const [address, value] of values) this.values.set(address, value);
    this.update({ phase: "connected", link: "online", info: { ip: "", name, model: "", firmware: "" }, sync: 1 });
    this.listeners.forEach((set) => set.forEach((listener) => listener()));
  }

  /** Runs something that sends many values at once, which cannot be undone step by step. */
  async whileSending<T>(send: () => Promise<T>): Promise<T> {
    this.setSending(0);
    try {
      return await send();
    } finally {
      this.setSending(undefined);
    }
  }

  private setSending(sending: number | undefined) {
    this.history.clear();
    this.update({ sending });
  }

  /** What was done or held until now belongs to another mix. */
  private letGo() {
    this.history.clear();
    this.grip += 1;
  }

  private apply(address: string, value: Value) {
    const wasOld = this.old.delete(address);
    if (this.values.get(address) === value) {
      // The same value, but from now on it is certain.
      if (wasOld) this.listeners.get(address)?.forEach((listener) => listener());
      return;
    }
    this.values.set(address, value);
    if (/^\/fx\/\d\/type$/.test(address)) this.forgetSettings(address.replace("type", "par/"));
    this.listeners.get(address)?.forEach((listener) => listener());
    for (const { pattern, listener } of this.watchers) if (pattern.test(address)) listener();
  }

  /** Another effect has other settings. Showing the old ones there would be a guess. */
  private forgetSettings(prefix: string) {
    const old = (map: Map<string, unknown>) => [...map.keys()].filter((address) => address.startsWith(prefix));
    for (const address of old(this.outgoing)) this.outgoing.delete(address);
    for (const address of old(this.values)) {
      this.values.delete(address);
      this.old.delete(address);
      this.listeners.get(address)?.forEach((listener) => listener());
    }
  }

  /** Shows values without sending them. Effect types go first: they clear their old settings. */
  learn(values: [string, Value][]) {
    const isType = ([address]: [string, Value]) => address.endsWith("/type") && address.startsWith("/fx/");
    for (const entry of values) this.hear(...entry);
    for (const entry of values.filter(isType)) this.apply(...entry);
    for (const entry of values) if (!isType(entry)) this.apply(...entry);
    this.history.settled();
  }

  private hear(address: string, value: Value) {
    this.history.heard(address, value);
    const before = this.values.get(address);
    if (address !== "/-snap/index" || before === value) return;
    // Somebody loaded a snapshot, perhaps on another device.
    if (this.savedTo !== value) {
      this.letGo();
      // The first one after connecting is only where the mixer already was.
      if (before !== undefined) this.songListeners.forEach((listener) => listener());
    }
    this.savedTo = undefined;
  }

  private update(status: Partial<Status>) {
    this.status = { ...this.status, ...status };
    this.statusListeners.forEach((listener) => listener());
  }

  async connect(target: { ip: string } | "demo") {
    const generation = ++this.generation;
    const demo = target === "demo";
    this.history.clear();
    this.values.clear();
    this.old.clear();
    this.outgoing.clear();
    this.setHealth(undefined);
    this.update({ ...DISCONNECTED, phase: "connecting", demo });
    const onEvent = (event: MixerEvent) => {
      if (generation === this.generation) this.receive(event);
    };
    try {
      const info = demo
        ? await this.transport.connectDemo(onEvent)
        : await this.transport.connect(target.ip, onEvent);
      if (generation === this.generation) this.update({ phase: "connected", info });
    } catch (error) {
      if (generation === this.generation) this.update(DISCONNECTED);
      throw error;
    }
  }

  async disconnect() {
    this.generation += 1;
    this.update(DISCONNECTED);
    await this.transport.disconnect();
  }

  private receive(event: MixerEvent) {
    switch (event.type) {
      case "params":
        this.learn(event.values);
        break;
      case "meters":
        this.meterListeners.get(event.id)?.forEach((listener) => listener(event.values));
        break;
      case "sync":
        this.update({ sync: event.total ? event.done / event.total : 1 });
        break;
      case "sending":
        // The last one can arrive after the answer that it is over.
        if (this.status.sending !== undefined) this.setSending(event.total ? event.done / event.total : 1);
        break;
      case "health":
        this.setHealth(event.health);
        break;
      case "link":
        if (event.link === "lost") {
          this.outgoing.clear();
          this.letGo();
          this.old = new Set(this.values.keys());
        }
        this.update({ link: event.link });
        break;
    }
  }
}

let current: MixerStore | undefined;
export const initStore = (transport: Transport) => (current = new MixerStore(transport));
export function mixer(): MixerStore {
  if (!current) throw new Error("The mixer store is not ready.");
  return current;
}

/** Set around the views that edit a file. Everywhere else it is the mixer. */
export const DeskContext = createContext<MixerStore | undefined>(undefined);

/**
 * The desk a control belongs to. Controls must use this and not `mixer()`: a
 * control drawn for a file then can never reach the mixer, and the reverse.
 */
export function useDesk(): MixerStore {
  return useContext(DeskContext) ?? mixer();
}

function useValue(address: string): Value | undefined {
  const store = useDesk();
  return useSyncExternalStore(
    useCallback((listener) => store.subscribe(address, listener), [store, address]),
    () => store.get(address),
  );
}

export function useNumber(address: string): number {
  const value = useValue(address);
  return typeof value === "number" ? value : 0;
}

export function useText(address: string): string {
  const value = useValue(address);
  return typeof value === "string" ? value : "";
}

export function useStatus(): Status {
  const store = useDesk();
  return useSyncExternalStore(store.subscribeStatus, () => store.status);
}

/** Of the mixer's connection. Undefined until the first second is over. */
export function useHealth(): Health | undefined {
  const store = mixer();
  return useSyncExternalStore(store.subscribeHealth, () => store.health);
}

/** Whether many values are on their way, so that saving now would keep half of them. */
export const useSending = () => useStatus().sending !== undefined;

/** False until the mixer has reported this value, so nothing acts on a guess. */
export function useKnown(address: string): boolean {
  return useValue(address) !== undefined;
}

/** The same, and since the last dropout: until then a control shows where it was, and must not be moved from there. */
export function useFresh(address: string): boolean {
  const store = useDesk();
  return useSyncExternalStore(
    useCallback((listener) => store.subscribe(address, listener), [store, address]),
    () => store.isFresh(address),
  );
}

/** False for a file, which makes no sound: nothing moves on its meters, and nothing in it can be too loud yet. */
export const useHasSound = () => useDesk() === mixer();

function useMany<T>(addresses: string[], read: (store: MixerStore) => T): T {
  const store = useDesk();
  return useSyncExternalStore(
    useCallback(
      (listener) => {
        const stops = addresses.map((address) => store.subscribe(address, listener));
        return () => stops.forEach((stop) => stop());
      },
      [store, addresses],
    ),
    () => read(store),
  );
}

/** Whether any of these switches is on. Pass the same array every time. */
export const useAnyOn = (addresses: string[]): boolean =>
  useMany(addresses, (store) => addresses.some((address) => store.get(address) === 1));

export function useHistory(): HistoryState {
  const { history } = useDesk();
  return useSyncExternalStore(history.subscribe, () => history.state);
}

/** Several texts at once, for a menu that lists many names. Pass the same array every time. */
export function useTexts(addresses: string[]): string[] {
  // One text, because React compares what it gets with what it had.
  return useMany(addresses, (store) => addresses.map((address) => store.get(address) ?? "").join("\n")).split("\n");
}
