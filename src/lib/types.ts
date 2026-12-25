/** Mirrors the types in crates/xr18-core. Keep the two in step. */

export type Value = number | string;

export interface MixerInfo {
  ip: string;
  name: string;
  model: string;
  firmware: string;
}

export type LinkState = "online" | "lost";

export type MixerEvent =
  | { type: "link"; link: LinkState }
  | { type: "params"; values: [string, Value][] }
  | { type: "meters"; id: number; values: number[] }
  | { type: "sync"; done: number; total: number }
  /** Progress of sending a file. */
  | { type: "sending"; done: number; total: number };

/** The one seam between the interface and whatever is providing a mixer. */
export interface Transport {
  discover(): Promise<MixerInfo[]>;
  connect(ip: string, onEvent: (event: MixerEvent) => void): Promise<MixerInfo>;
  connectDemo(onEvent: (event: MixerEvent) => void): Promise<MixerInfo>;
  disconnect(): Promise<void>;
  /** What the desktop app unmutes if its window is closed. Replaces what it was told before. */
  unmuteOnClose?(addresses: string[]): Promise<void>;
  set(address: string, value: Value): Promise<void>;
  files: FileAccess;
}

export interface FileInfo {
  name: string;
  /** Presets are what the interface calls channel strips. */
  kind: "scene" | "preset";
  /** Has unsaved changes. */
  changed: boolean;
  missingLines: number;
  /** Slot and name of each effect with a setting that could not be read. */
  unreadEffects: [string, string][];
}

export type Part =
  | "names" | "gain" | "phantom" | "lowCut" | "gate" | "eq" | "compressor"
  | "faders" | "mutes" | "sends" | "groups" | "effects" | "routing" | "settings";

/** One value a file would change, spelled as in the file. */
export interface Change {
  address: string;
  part: Part;
  before: string | null;
  after: string;
}

export interface Listeners {
  channels: number[];
  /** Whether any of them would be unmuted. */
  anyOpen: boolean;
}

export type Warning =
  | { type: "gainRises"; input: number; from: number | null; to: number; heardOn: Listeners }
  | { type: "louderInput"; channel: number; fromInput: number; toInput: number; from: number; to: number }
  | { type: "phantomTurnsOn"; input: number; heardOn: Listeners };

export interface SendReport {
  end: "finished" | "notSafe" | "stopped" | "lost";
  confirmed: number;
  total: number;
  failed: string[];
}

/** One file is open at a time. The desktop side picks paths, never the interface. */
export interface FileAccess {
  /** Undefined if the dialog was cancelled. */
  open(kind: FileInfo["kind"]): Promise<FileInfo | undefined>;
  /** From the mixer: a scene, or a preset of one channel. */
  capture(channel?: number): Promise<FileInfo>;
  save(ask: boolean): Promise<FileInfo | undefined>;
  close(): Promise<void>;
  /** A preset's values are given as channel 1's. */
  values(): Promise<[string, Value][]>;
  set(address: string, value: Value): Promise<void>;
  compare(channel: number): Promise<Change[]>;
  check(channel: number, addresses: string[]): Promise<Warning[]>;
  send(channel: number, addresses: string[]): Promise<SendReport>;
  stop(): Promise<void>;
}
