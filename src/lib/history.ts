import type { Value } from "./types";

/** What the history needs of a desk. `MixerStore` is one. */
export interface Desk {
  get(address: string): Value | undefined;
  /** Changes a value without it becoming a step of its own. */
  setQuietly(address: string, value: Value): void;
}

type Settings = [string, Value][];

interface Change {
  before: Value;
  after: Value;
  /** For an effect that was replaced: its settings, which the mixer forgets, on either side of the change. */
  settings?: { before?: Settings; after?: Settings };
}

/** Everything one gesture changed: a drag, a click, a held arrow key. */
export interface Step {
  gesture: number;
  changes: Map<string, Change>;
}

type Way = "undo" | "redo";

export interface HistoryState {
  /** What would be undone and redone next. */
  undo?: Step;
  redo?: Step;
  /** How the last undo or redo went. `kept` counts controls that something else has changed since. */
  last?: { id: number; way: Way; step: Step; kept: number };
}

const LIMIT = 100;
/** The mixer rounds what it is sent, and reports that within this time. */
const ECHO_MS = 5_000;
/** The coarsest control, a compressor's knee, has steps of 0.2. */
const ECHO_ROUNDING = 0.11;
/** Finer than the steps of any control. */
const SAME = 0.0002;
/** How long a new effect may take to report its settings. */
const RESTORE_MS = 3_000;

const EFFECT = /^\/fx\/\d\/type$/;

const same = (a: Value | undefined, b: Value) =>
  typeof a === "number" && typeof b === "number" ? Math.abs(a - b) < SAME : a === b;

/** Whether `got` is what the mixer made of `sent`. */
function isEcho(sent: Value, got: Value) {
  if (typeof sent === "string" || typeof got === "string") return String(sent).startsWith(String(got));
  return !(Number.isInteger(sent) && Number.isInteger(got)) && Math.abs(sent - got) < ECHO_ROUNDING;
}

/* ---- Gestures ------------------------------------------------------------ */

let gesture = 0;
let held = false;

/** What is changed from here on is a new step. */
export const nextGesture = () => void (gesture += 1);

/** Tells drags, clicks and key presses apart for all desks. Returns how to stop. */
export function watchGestures(target: Window): () => void {
  const press = () => {
    nextGesture();
    held = true;
  };
  const release = () => {
    nextGesture();
    held = false;
  };
  const key = (event: KeyboardEvent) => void (event.repeat || nextGesture());
  target.addEventListener("pointerdown", press, true);
  target.addEventListener("pointerup", release, true);
  target.addEventListener("pointercancel", release, true);
  target.addEventListener("blur", release);
  target.addEventListener("keydown", key, true);
  // A screen reader clicks without pressing anything.
  target.addEventListener("click", nextGesture, true);
  // A name is saved when its box is left, which can be the start of the next drag. This runs after that.
  target.addEventListener("focusout", nextGesture);
  return () => {
    release();
    target.removeEventListener("pointerdown", press, true);
    target.removeEventListener("pointerup", release, true);
    target.removeEventListener("pointercancel", release, true);
    target.removeEventListener("blur", release);
    target.removeEventListener("keydown", key, true);
    target.removeEventListener("click", nextGesture, true);
    target.removeEventListener("focusout", nextGesture);
  };
}

/* ---- History ------------------------------------------------------------- */

/** These had a question or a warning when they were changed, so undoing them has one too. */
export const isRisky = (step: Step) =>
  [...step.changes.keys()].some((address) =>
    /\/phantom$|\/config\/insrc$|\/preamp\/rtnsw$|^\/routing\/(main\/01|aux)/.test(address),
  );

/**
 * Undo and redo for one desk. It only ever touches a control that still has the value
 * this app gave it: whatever another device, a snapshot or the mixer changed since stays.
 */
export class History {
  state: HistoryState = {};
  private done: Step[] = [];
  private undone: Step[] = [];
  private listeners = new Set<() => void>();
  /** Sent, and not yet reported back. */
  private sent = new Map<string, { value: Value; until: number }>();
  /** Settings to give back to an effect as soon as it has loaded. */
  private restoring?: { type: string; effect: Value; settings: Settings; until: number };

  constructor(private readonly desk: Desk) {}

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  /** Call before a change is made. */
  record(address: string, value: Value) {
    const before = this.desk.get(address);
    // Solo, snapshots and actions are not part of the mix.
    if (before === undefined || address.startsWith("/-")) return;
    let step = this.done.at(-1);
    const change = step?.gesture === gesture ? step.changes.get(address) : undefined;
    if (!change && same(before, value)) return;
    if (step?.gesture !== gesture) {
      step = { gesture, changes: new Map() };
      this.done = [...this.done, step].slice(-LIMIT);
    }
    if (change) change.after = value;
    else step.changes.set(address, { before, after: value, settings: this.settingsOf(address, "before") });
    this.remember(address, value);
    // Back where the drag began: nothing happened.
    if (change && same(change.before, value)) step.changes.delete(address);
    if (!step.changes.size) this.done = this.done.slice(0, -1);
    this.undone = [];
    this.update({});
  }

  /** Call before a value from the mixer is taken over. It may be a change made here, rounded. */
  heard(address: string, value: Value) {
    const sent = this.sent.get(address);
    if (!sent) return;
    this.sent.delete(address);
    if (sent.until < Date.now() || !isEcho(sent.value, value)) return;
    for (const { changes } of [...this.done, ...this.undone]) {
      const change = changes.get(address);
      if (change?.before === sent.value) change.before = value;
      if (change?.after === sent.value) change.after = value;
    }
  }

  /** Call when values from the mixer have been taken over. */
  settled() {
    const { restoring, desk } = this;
    if (!restoring) return;
    const { type, effect, settings, until } = restoring;
    if (until < Date.now() || desk.get(type) !== effect) this.restoring = undefined;
    else if (settings.every(([address]) => desk.get(address) !== undefined)) {
      this.restoring = undefined;
      for (const [address, value] of settings) if (!same(desk.get(address), value)) this.write(address, value);
    }
  }

  undo = () => this.go("undo");
  redo = () => this.go("redo");

  clear() {
    this.done = [];
    this.undone = [];
    this.sent.clear();
    this.restoring = undefined;
    if (this.state.undo || this.state.redo || this.state.last) this.update({ last: undefined });
  }

  private go(way: Way) {
    const [from, to] = way === "undo" ? [this.done, this.undone] : [this.undone, this.done];
    const step = from.at(-1);
    // Not under a finger that is still dragging, or while an effect is loading.
    if (!step || held || (this.restoring && this.restoring.until > Date.now())) return;
    from.pop();
    const [was, next] = way === "undo" ? (["after", "before"] as const) : (["before", "after"] as const);
    const changes = [...step.changes].filter(([address, change]) => same(this.desk.get(address), change[was]));
    // Backwards, so that every control is given up before it is taken again.
    if (way === "undo") changes.reverse();
    for (const [address, change] of changes) {
      const now = this.settingsOf(address, was);
      this.write(address, change[next]);
      if (!now) continue;
      change.settings = { ...change.settings, ...now };
      const settings = change.settings[next];
      if (settings) this.restoring = { type: address, effect: change[next], settings, until: Date.now() + RESTORE_MS };
    }
    const kept = step.changes.size - changes.length;
    if (way === "undo") changes.reverse();
    // Never the same gesture again, so that no later change joins it.
    if (changes.length) to.push({ gesture: -1, changes: new Map(changes) });
    this.update({ last: { id: (this.state.last?.id ?? 0) + 1, way, step, kept } });
  }

  private write(address: string, value: Value) {
    this.remember(address, value);
    this.desk.setQuietly(address, value);
  }

  private remember(address: string, value: Value) {
    this.sent.set(address, { value, until: Date.now() + ECHO_MS });
  }

  private settingsOf(address: string, side: "before" | "after"): Change["settings"] {
    if (!EFFECT.test(address)) return undefined;
    const settings = Array.from({ length: 64 }, (_, i) => address.replace("type", `par/${String(i + 1).padStart(2, "0")}`))
      .map((setting) => [setting, this.desk.get(setting)] as const)
      .filter((entry): entry is [string, Value] => entry[1] !== undefined);
    return { [side]: settings };
  }

  private update(change: Partial<HistoryState>) {
    const next = { ...this.state, ...change, undo: this.done.at(-1), redo: this.undone.at(-1) };
    const { undo, redo, last } = this.state;
    // A drag calls this at every move, and the screen only cares about new steps.
    if (next.undo === undo && next.redo === redo && next.last === last) return;
    this.state = next;
    this.listeners.forEach((listener) => listener());
  }
}
