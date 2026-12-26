import type { LinkState, Song } from "../src/lib/types";

/** What the phone's page is told. The laptop's version is `View` in crates/phone-remote. */
export interface View {
  link: LinkState;
  ready: boolean;
  previous: Song | null;
  now: Song | null;
  next: Song | null;
  current: number | null;
  version: number;
  clock: number;
}

/** What the page around a live demo can do with it. */
export interface Desk {
  view(): View;
  /** Waits for news, but not for longer than this. */
  news(seen: number, ms: number): Promise<void>;
  load(slot: number, from: number | null): "offline" | "moved" | undefined;
  network(up: boolean): void;
  /** Whether anyone is singing. */
  sing(on: boolean): void;
}

declare global {
  interface Window {
    desk?: Desk;
  }
}

export const deskIn = (frame: HTMLIFrameElement | null | undefined) => frame?.contentWindow?.desk;
