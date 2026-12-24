import { EQ_TYPES, GATE_MODES } from "./scale";
import { allStrips, type Strip } from "./strips";
import type { Change, Part, Warning } from "./types";

/** Turns the mixer's addresses and a file's spelling into words. */

export const PARTS: { id: Part; label: string }[] = [
  { id: "names", label: "Names and colors" },
  { id: "gain", label: "Preamp gain" },
  { id: "phantom", label: "48 V" },
  { id: "lowCut", label: "Low cut and polarity" },
  { id: "gate", label: "Gate" },
  { id: "eq", label: "EQ" },
  { id: "compressor", label: "Compressor" },
  { id: "faders", label: "Faders and pan" },
  { id: "mutes", label: "Mutes" },
  { id: "sends", label: "Sends" },
  { id: "groups", label: "DCAs and mute groups" },
  { id: "effects", label: "Effects and inserts" },
  { id: "routing", label: "Routing" },
  { id: "settings", label: "Links, solo and automix" },
];

export const COLORS = ["None", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"];

const byBase = new Map(allStrips.map((strip) => [strip.base, strip]));

const LEAVES: Record<string, string> = {
  "config/name": "Name",
  "config/color": "Color",
  "config/insrc": "Input",
  "config/rtnsrc": "USB return",
  "preamp/rtntrim": "USB trim",
  "preamp/rtnsw": "Listens to USB",
  "preamp/invert": "Polarity flipped",
  "preamp/hpon": "Low cut",
  "preamp/hpf": "Low cut frequency",
  "eq/on": "EQ",
  "eq/mode": "EQ kind",
  "mix/on": "Mute",
  "mix/fader": "Fader",
  "mix/lr": "Feeds main",
  "mix/pan": "Pan",
  "grp/dca": "DCAs",
  "grp/mute": "Mute groups",
  "insert/on": "Insert",
  "insert/fxslot": "Insert effect",
  "automix/group": "Automix group",
  "automix/weight": "Automix weight",
  on: "Mute",
  fader: "Fader",
};

const DYNAMICS: Record<string, string> = {
  on: "",
  mode: "type",
  thr: "threshold",
  range: "range",
  attack: "attack",
  hold: "hold",
  release: "release",
  keysrc: "key source",
  det: "detector",
  env: "curve",
  ratio: "ratio",
  knee: "knee",
  mgain: "makeup gain",
  mix: "mix",
  auto: "automatic timing",
  "filter/on": "key filter",
  "filter/type": "key filter type",
  "filter/f": "key filter frequency",
};

const SETTINGS: Record<string, string> = {
  "linkcfg/preamp": "Links include the preamp",
  "linkcfg/eq": "Links include the EQ",
  "linkcfg/dyn": "Links include dynamics",
  "linkcfg/fdrmute": "Links include fader and mute",
  "solo/level": "Solo level",
  "solo/source": "Monitor source",
  "solo/sourcetrim": "Monitor trim",
  "solo/chmode": "Channel solo point",
  "solo/busmode": "Bus solo point",
  "solo/dimatt": "Dim amount",
  "solo/dim": "Dim",
  "solo/mono": "Monitor in mono",
  "solo/mute": "Monitor mute",
  "solo/dimpfl": "Dim on PFL",
};

const OUTPUTS: Record<string, string> = { main: "Main", aux: "Aux", p16: "Ultranet", usb: "USB" };
const EQ_PARTS: Record<string, string> = { type: "type", f: "frequency", g: "gain", q: "width (Q)" };

export interface Place {
  /** A strip's address, or one of `GROUPS`. */
  group: string;
  label: string;
}

/** The groups that are not strips. */
export const GROUPS: Record<string, string> = {
  preamps: "Preamps",
  muteGroups: "Mute groups",
  effects: "Effects",
  routing: "Outputs",
  settings: "Links, solo and automix",
};

export const stripOf = (group: string): Strip | undefined => byBase.get(group);

function stripLeaf(leaf: string): string {
  const known = LEAVES[leaf];
  if (known) return known;
  const [section = "", ...rest] = leaf.split("/");
  const tail = rest.join("/");
  if (section === "gate" || section === "dyn") {
    const name = section === "gate" ? "Gate" : "Compressor";
    return `${name} ${DYNAMICS[tail] ?? tail}`.trim();
  }
  if (section === "eq") return `EQ band ${rest[0]} ${EQ_PARTS[rest[1] ?? ""] ?? rest[1]}`;
  if (section === "geq") return `Graphic EQ ${tail} Hz`;
  if (section === "mix") {
    const send = Number(rest[0]);
    const target = send > 6 ? `FX ${send - 6}` : `bus ${send}`;
    const what = { level: "", tap: " taken from", grpon: " as a subgroup", pan: " pan" }[rest[1] ?? ""];
    return `Send to ${target}${what ?? ` ${rest[1]}`}`;
  }
  return leaf;
}

export function describe(address: string): Place {
  const [, first = "", second = "", ...rest] = address.split("/");
  const strip = first === "lr" ? "/lr" : `/${first}/${second}`;
  if (byBase.has(strip)) return { group: strip, label: stripLeaf(address.slice(strip.length + 1)) };
  const n = Number(second);
  switch (first) {
    case "headamp":
      return { group: "preamps", label: `Input ${n} ${rest[0] === "gain" ? "gain" : "48 V"}` };
    case "fx": {
      const what = rest[0] === "par" ? `setting ${Number(rest[1])}` : rest[0] === "type" ? "type" : "used as insert";
      return { group: "effects", label: `Effect ${n} ${what}` };
    }
    case "routing": {
      const output = `${OUTPUTS[second] ?? second} ${Number(rest[0])}`;
      return { group: "routing", label: rest[1] === "pos" ? `${output} taken from` : output };
    }
  }
  if (second === "mute") return { group: "muteGroups", label: `Mute group ${rest[0]}` };
  if (second === "chlink") return { group: "settings", label: `Channels ${rest[0]} linked` };
  if (second === "buslink") return { group: "settings", label: `Buses ${rest[0]} linked` };
  if (second === "amixenable") return { group: "settings", label: `Automix ${rest[0]}` };
  if (second === "amixlock") return { group: "settings", label: `Automix ${rest[0]} locked` };
  const leaf = `${second}/${rest.join("/")}`;
  return { group: "settings", label: SETTINGS[leaf] ?? leaf };
}

const DB = /\/(gain|fader|level|thr|range|mgain|g|rtntrim|weight|sourcetrim|dimatt)$|\/geq\//;
const HZ = /\/(hpf|f)$/;
const MS = /\/(attack|hold|release)$/;
const EQ_CODES = ["LCut", "LShv", "PEQ", "VEQ", "HShv", "HCut"];
const GATE_CODES = ["GATE", "EXP2", "EXP3", "EXP4", "DUCK"];

/** Makes a value from a file readable: `1k97` becomes `1.97 kHz`. */
export function readable(address: string, text: string): string {
  if (address.startsWith("/fx/")) return text;
  if (text === "-oo") return "-∞ dB";
  if (address.startsWith("/config/mute/")) return text === "ON" ? "Muted" : "Off";
  // The mixer stores whether a strip is on, which is the opposite of muted.
  if (/^\/(ch|rtn|bus|fxsend|lr|dca)\b.*\/mix\/on$|^\/dca\/\d\/on$/.test(address)) {
    return text === "ON" ? "Unmuted" : "Muted";
  }
  if (text === "ON") return "On";
  if (text === "OFF") return "Off";
  if (address.endsWith("/config/name")) return text.replace(/^"|"$/g, "") || "No name";
  if (address.endsWith("/config/color")) {
    const color = Number(text);
    return `${COLORS[color % 8]}${color >= 8 ? ", inverted" : ""}`;
  }
  if (address.includes("/grp/")) {
    // The rightmost bit is group 1.
    const on = [...text.replace("%", "")].reverse().flatMap((bit, i) => (bit === "1" ? [i + 1] : []));
    return on.join(", ") || "None";
  }
  if (address.endsWith("/pan")) {
    const pan = Number(text);
    return pan === 0 ? "Center" : `${Math.abs(pan)}% ${pan < 0 ? "left" : "right"}`;
  }
  if (address.endsWith("/ratio")) return `${text}:1`;
  if (address.endsWith("/dyn/mix")) return `${text}%`;
  if (DB.test(address)) return `${text} dB`;
  if (MS.test(address)) return `${text} ms`;
  if (HZ.test(address)) return text.includes("k") ? `${text.replace("k", ".")} kHz` : `${text} Hz`;
  if (/\/eq\/\d\/type$/.test(address)) return EQ_TYPES[EQ_CODES.indexOf(text)] ?? text;
  if (address.endsWith("/gate/mode")) return GATE_MODES[GATE_CODES.indexOf(text)] ?? text;
  return text;
}

export interface ChangeGroup {
  id: string;
  changes: Change[];
}

/** Sorts changes by strip: preamps first because they matter most, the rest of the mixer last. */
export function grouped(changes: Change[]): ChangeGroup[] {
  const groups = new Map<string, Change[]>([["preamps", []]]);
  for (const change of changes) {
    const { group } = describe(change.address);
    groups.set(group, [...(groups.get(group) ?? []), change]);
  }
  const rank = (id: string) => (id === "preamps" ? 0 : stripOf(id) ? 1 : 2);
  return [...groups]
    .filter(([, list]) => list.length)
    .sort(([a], [b]) => rank(a) - rank(b))
    .map(([id, list]) => ({ id, changes: list }));
}

const db = (value: number) => `${value > 0 ? "+" : ""}${Number(value.toFixed(1))} dB`;

/** `name` gives a channel's name, or nothing if it has none. */
export function warningText(warning: Warning, name: (channel: number) => string): string {
  const channel = (n: number) => `Ch ${n} ${name(n)}`.trim();
  if (warning.type === "louderInput") {
    const { fromInput, toInput, from, to } = warning;
    const rise = Number((to - from).toFixed(1));
    return `${channel(warning.channel)} moves from input ${fromInput} to input ${toInput}, which has ${rise} dB more gain.`;
  }
  const { channels, anyOpen } = warning.heardOn;
  const heard = !channels.length
    ? "No channel listens to it."
    : `Heard on ${channels.map(channel).join(", ")}${anyOpen ? "" : ", muted for now"}.`;
  if (warning.type === "phantomTurnsOn") return `48 V turns on for input ${warning.input}. ${heard}`;
  const { input, from, to } = warning;
  return from === null
    ? `Input ${input} gain goes to ${db(to)}. The mixer has not said what it is now. ${heard}`
    : `Input ${input} gain goes up ${Number((to - from).toFixed(1))} dB, from ${db(from)} to ${db(to)}. ${heard}`;
}

/** Whether a warning is about something that would be heard at once. */
export const isUrgent = (warning: Warning) => warning.type === "louderInput" || warning.heardOn.anyOpen;
