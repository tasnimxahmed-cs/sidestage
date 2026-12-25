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
  | { type: "sending"; done: number; total: number }
  | { type: "health"; health: Health };

/** How good the connection is, over the last ten seconds. Times are in ms, and null if nothing came. */
export interface Health {
  usual: number | null;
  slowest: number | null;
  /** In percent. */
  lost: number;
  /** The longest time without new levels. */
  levelGap: number | null;
  /** How long it last took to read the whole mixer. */
  reading: number | null;
}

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
  strips: StripAccess;
  setlist: SetlistAccess;
  remote: RemoteAccess;
  system: SystemAccess;
}

export interface SystemAccess {
  /** How large everything in the window is, in percent. */
  size(percent: number): Promise<void>;
  /** Shows the folder with copies of the strips. */
  showBackups(): Promise<void>;
}

/** What a phone needs to find its page. Mirrors `Invitation` in crates/phone-remote. */
export interface Invitation {
  /** Null if this computer is on no network. */
  address: string | null;
  code: string;
  /** A QR code of address and code, as the path of an SVG this many units wide and high. */
  picture: { size: number; path: string } | null;
  /** How many have the page open now. */
  phones: number;
}

export interface RemoteAccess {
  /** Null while it is off. */
  read(): Promise<Invitation | null>;
  /** Each time it is turned on there is another code. */
  turn(on: boolean): Promise<Invitation | null>;
  /** The songs in the order of the show, for Next and Previous on the phone. */
  songs(songs: Song[]): Promise<void>;
}

/** A snapshot in the order of the show. The name shows later whether the slot still holds this song. */
export interface Song {
  slot: number;
  name: string;
}

export interface SetlistAccess {
  /** Empty if the songs of this mixer were never moved. */
  read(mixer: string): Promise<Song[]>;
  /** No songs means slot order. */
  save(mixer: string, songs: Song[]): Promise<void>;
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

/** One person, doing one thing, into one microphone. A part that is empty has not been chosen. */
export interface Place {
  person: string;
  role: string;
  mic: string;
}

/** When a strip was saved, in seconds since 1970, and its earlier versions, oldest first. */
export interface SavedStrip {
  saved: number;
  earlier: number[];
}

export interface Role {
  name: string;
  /** For every microphone that has none of its own. */
  strip: SavedStrip | null;
  /** Strips that only one microphone uses. */
  own: [string, SavedStrip][];
  gains: { mic: string; db: number; saved: number }[];
}

export interface Person {
  name: string;
  roles: Role[];
}

/** The library of strips. Mirrors `Overview` in src-tauri/src/strips.rs, as do the types below. */
export interface Roster {
  mics: string[];
  people: Person[];
  /** What each of the 16 channels is for. */
  lineup: Place[];
}

export type RosterEntry =
  | { kind: "mic"; mic: string }
  | { kind: "person"; person: string }
  | { kind: "role"; person: string; role: string };

export type RosterEdit =
  | { type: "addMic" | "addPerson"; name: string }
  | { type: "addRole"; person: string; name: string }
  | { type: "rename"; entry: RosterEntry; name: string }
  | { type: "remove"; entry: RosterEntry }
  | { type: "setGain"; place: Place; db: number | null }
  | { type: "restore"; place: Place; version: number }
  | { type: "assign"; channel: number; place: Place };

/** A strip to load, and the channel it goes to. */
export interface Load {
  channel: number;
  place: Place;
}

export interface GainCheck {
  input: number;
  now: number | null;
  /** What it would be set to. */
  target: number;
  /** When it was saved. Null if there is no gain for this microphone. */
  saved: number | null;
  /** The role and gain that the same person used on the same microphone. */
  elsewhere: [string, number] | null;
}

export interface ChannelCheck {
  channel: number;
  /** False if there is no strip to load. */
  found: boolean;
  changes: Change[];
  /** Null if the channel listens to USB or a line input: its level is then left alone. */
  gain: GainCheck | null;
  /** Whether what is on the channel now is saved, so that loading loses nothing. */
  kept: boolean;
}

export interface StripCheck {
  channels: ChannelCheck[];
  warnings: Warning[];
  /** Given back when loading, to show that these are the warnings that were seen. */
  seen: string;
}

export interface StripAccess {
  read(): Promise<Roster>;
  edit(edit: RosterEdit): Promise<Roster>;
  /** Keeps what is on a channel now. */
  save(load: Load, onlyThisMic: boolean): Promise<Roster>;
  check(loads: Load[]): Promise<StripCheck>;
  load(loads: Load[], seen: string): Promise<SendReport>;
  /** Puts who is on these channels now in the lineup. Sends nothing. */
  recognize(channels: number[]): Promise<Roster>;
  /** False if the dialog was cancelled. */
  export(): Promise<boolean>;
  /** Reads a file and keeps it aside. Undefined if the dialog was cancelled. */
  import(): Promise<{ name: string; people: number; strips: number } | undefined>;
  /** Puts what was read in place of the library. */
  takeImport(): Promise<Roster>;
}
