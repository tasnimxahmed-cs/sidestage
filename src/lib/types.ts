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
  /** Progress of sending a file. No screen sends one yet. */
  | { type: "sending"; done: number; total: number };

/** The one seam between the interface and whatever is providing a mixer. */
export interface Transport {
  discover(): Promise<MixerInfo[]>;
  connect(ip: string, onEvent: (event: MixerEvent) => void): Promise<MixerInfo>;
  connectDemo(onEvent: (event: MixerEvent) => void): Promise<MixerInfo>;
  disconnect(): Promise<void>;
  set(address: string, value: Value): Promise<void>;
}
