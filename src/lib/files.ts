import { useSyncExternalStore } from "react";
import { rosterDesk } from "./roster";
import { MixerStore, mixer } from "./store";
import type { FileAccess, FileInfo, Part, SendReport, Value } from "./types";

/** What to send, and where. Kept here so that looking at another tab forgets nothing. */
export interface Choice {
  /** The channel a preset goes to. */
  channel: number;
  /** Parts left out. Nothing is, until someone unticks it. */
  leftParts: ReadonlySet<Part>;
  leftGroups: ReadonlySet<string>;
}

/** What tells one channel strip from another. */
const HEARD_AS = /^\/ch\/\d\d\/(config|preamp|gate|eq|dyn)\/|^\/headamp\//;

const FRESH: Choice = { channel: 1, leftParts: new Set(), leftGroups: new Set() };

export interface FileState {
  /** Changes with every file that is opened. */
  id: number;
  info?: FileInfo;
  choice: Choice;
  /** How the last sending of this file ended. */
  report?: SendReport;
}

/** The open file, and a desk of its own that the normal views can edit. */
export class FileDesk {
  readonly desk: MixerStore;
  state: FileState = { id: 0, choice: FRESH };
  private listeners = new Set<() => void>();

  constructor(private readonly files: FileAccess) {
    const none = () => Promise.reject(new Error("A file is not a mixer."));
    this.desk = new MixerStore({
      discover: none,
      connect: none,
      connectDemo: none,
      disconnect: none,
      set: (address, value) => this.edit(address, value),
    });
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  private update(state: Partial<FileState>) {
    this.state = { ...this.state, ...state };
    this.listeners.forEach((listener) => listener());
  }

  private async show(info: FileInfo) {
    this.desk.show(info.name, await this.files.values());
    this.update({ id: this.state.id + 1, info, report: undefined, choice: FRESH });
    return info;
  }

  private async edit(address: string, value: Value) {
    try {
      await this.files.set(address, value);
      // Another effect brings its own settings.
      if (/^\/fx\/\d\/type$/.test(address)) this.desk.learn(await this.files.values());
      const { info } = this.state;
      if (info && !info.changed) this.update({ info: { ...info, changed: true } });
    } catch (error) {
      // The screen must not show a value that the file does not have.
      const { info } = this.state;
      if (info) this.desk.show(info.name, await this.files.values());
      throw error;
    }
  }

  choose(choice: Partial<Choice>) {
    this.update({ choice: { ...this.state.choice, ...choice } });
  }

  async open(kind: FileInfo["kind"]) {
    const info = await this.files.open(kind);
    return info && this.show(info);
  }

  async capture(channel?: number) {
    const info = await this.show(await this.files.capture(channel));
    // A preset goes back to where it came from unless told otherwise.
    if (channel) this.choose({ channel });
    return info;
  }

  /** Saves the whole mixer as a scene and opens it. Without a place to save, nothing stays open. */
  async saveScene() {
    await this.files.capture();
    let info: FileInfo | undefined;
    try {
      info = await this.files.save(true);
    } finally {
      if (!info) await this.files.close();
    }
    return info && this.show(info);
  }

  /** False if the dialog was cancelled. */
  async save(ask = false) {
    await this.desk.settled();
    const info = await this.files.save(ask);
    if (info) this.update({ info });
    return info !== undefined;
  }

  async close() {
    await this.files.close();
    this.update({ info: undefined, report: undefined });
  }

  async compare(channel: number) {
    await this.desk.settled();
    return this.files.compare(channel);
  }

  check(channel: number, addresses: string[]) {
    return this.files.check(channel, addresses);
  }

  async send(channel: number, addresses: string[]) {
    this.update({ report: undefined });
    this.update({ report: await mixer().whileSending(() => this.files.send(channel, addresses)) });
    // Faders alone do not say who is singing.
    if (addresses.some((address) => HEARD_AS.test(address))) {
      rosterDesk().follow(this.state.info?.kind === "preset" ? [channel] : undefined);
    }
  }

  stop() {
    return this.files.stop();
  }
}

let current: FileDesk | undefined;
export const initFiles = (files: FileAccess) => (current = new FileDesk(files));
export function fileDesk(): FileDesk {
  if (!current) throw new Error("The file desk is not ready.");
  return current;
}

export function useFile(): FileState {
  const files = fileDesk();
  return useSyncExternalStore(files.subscribe, () => files.state);
}
