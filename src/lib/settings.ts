import { useSyncExternalStore } from "react";
import { recall, remember } from "./prefs";
import type { SystemAccess } from "./types";

/** Kept on this computer, not in the mixer. */
export interface Settings {
  theme: "dark" | "light";
  /** In percent. */
  size: "100" | "115" | "130";
  /** What happens to an open file on connecting. Nothing is ever sent by itself. */
  openFile: "ask" | "file" | "mixer";
  /** Whether to look for the last mixer at the start. */
  reconnect: "no" | "yes";
  firstTab: "mixer" | "channel" | "lineup" | "fx" | "routing" | "snapshots" | "file";
}

/** What can be chosen, the usual one first. */
const OPTIONS: { [K in keyof Settings]: readonly [Settings[K], ...Settings[K][]] } = {
  theme: ["dark", "light"],
  size: ["100", "115", "130"],
  openFile: ["ask", "file", "mixer"],
  reconnect: ["no", "yes"],
  firstTab: ["mixer", "channel", "lineup", "fx", "routing", "snapshots", "file"],
};

/** Someone could have changed the storage, or an older version could have written it. */
function read<K extends keyof Settings>(key: K): Settings[K] {
  const options = OPTIONS[key];
  const saved = recall(key);
  return options.find((option) => option === saved) ?? options[0];
}

export class SettingsDesk {
  state: Settings = {
    theme: read("theme"),
    size: read("size"),
    openFile: read("openFile"),
    reconnect: read("reconnect"),
    firstTab: read("firstTab"),
  };
  private listeners = new Set<() => void>();

  constructor(readonly system: SystemAccess) {
    this.show("theme");
    if (this.state.size !== "100") this.show("size");
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  set<K extends keyof Settings>(key: K, value: Settings[K]) {
    this.state = { ...this.state, [key]: value };
    remember(key, value);
    this.show(key);
    this.listeners.forEach((listener) => listener());
  }

  private show(key: keyof Settings) {
    if (key === "theme") document.documentElement.dataset.theme = this.state.theme;
    if (key === "size") {
      this.system.size(Number(this.state.size)).catch((error: unknown) => console.error("Could not change the size:", error));
    }
  }
}

let current: SettingsDesk | undefined;
export const initSettings = (system: SystemAccess) => (current = new SettingsDesk(system));
export function settings(): SettingsDesk {
  if (!current) throw new Error("The settings are not ready.");
  return current;
}

export function useSettings(): Settings {
  const desk = settings();
  return useSyncExternalStore(desk.subscribe, () => desk.state);
}
