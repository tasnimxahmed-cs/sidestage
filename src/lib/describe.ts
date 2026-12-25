import { EFFECTS, controlsOf, readSetting, settingName, type Control, type Effect } from "./effects";
import { INPUTS, pointWord, sourceWord } from "./routing";
import { EQ_TYPES, GATE_MODES } from "./scale";
import { allStrips, type Strip } from "./strips";
import type { Change, Part, Warning } from "./types";

/** Turns the mixer's addresses and a file's spelling into words. */

export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

export const PARTS: { id: Part; label: string }[] = [
  { id: "names", label: "Names and Colors" },
  { id: "gain", label: "Preamp Gain" },
  { id: "phantom", label: "48 V" },
  { id: "lowCut", label: "Low Cut and Polarity" },
  { id: "gate", label: "Gate" },
  { id: "eq", label: "EQ" },
  { id: "compressor", label: "Compressor" },
  { id: "faders", label: "Faders and Pan" },
  { id: "mutes", label: "Mutes" },
  { id: "sends", label: "Sends" },
  { id: "groups", label: "DCAs and Mute Groups" },
  { id: "effects", label: "Effects and Inserts" },
  { id: "routing", label: "Routing" },
  { id: "settings", label: "Links, Solo and Automix" },
];

export const COLORS = ["None", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"];

const byBase = new Map(allStrips.map((strip) => [strip.base, strip]));

const LEAVES: Record<string, string> = {
  "config/name": "Name",
  "config/color": "Color",
  "config/insrc": "Input",
  "config/rtnsrc": "USB Return",
  "preamp/rtntrim": "USB Trim",
  "preamp/rtnsw": "Listens to USB",
  "preamp/invert": "Polarity Flipped",
  "preamp/hpon": "Low Cut",
  "preamp/hpf": "Low Cut Frequency",
  "eq/on": "EQ",
  "eq/mode": "EQ Kind",
  "mix/on": "Mute",
  "mix/fader": "Fader",
  "mix/lr": "Feeds Main",
  "mix/pan": "Pan",
  "grp/dca": "DCAs",
  "grp/mute": "Mute Groups",
  "insert/on": "Insert",
  "insert/fxslot": "Insert Effect",
  "automix/group": "Automix Group",
  "automix/weight": "Automix Weight",
  on: "Mute",
  fader: "Fader",
};

const DYNAMICS: Record<string, string> = {
  on: "",
  mode: "Type",
  thr: "Threshold",
  range: "Range",
  attack: "Attack",
  hold: "Hold",
  release: "Release",
  keysrc: "Key Source",
  det: "Detector",
  env: "Curve",
  ratio: "Ratio",
  knee: "Knee",
  mgain: "Makeup Gain",
  mix: "Mix",
  auto: "Automatic Timing",
  "filter/on": "Key Filter",
  "filter/type": "Key Filter Type",
  "filter/f": "Key Filter Frequency",
};

const SETTINGS: Record<string, string> = {
  "linkcfg/preamp": "Links Include the Preamp",
  "linkcfg/eq": "Links Include the EQ",
  "linkcfg/dyn": "Links Include Dynamics",
  "linkcfg/fdrmute": "Links Include Fader and Mute",
  "solo/level": "Solo Level",
  "solo/source": "Monitor Source",
  "solo/sourcetrim": "Monitor Trim",
  "solo/chmode": "Channel Solo Point",
  "solo/busmode": "Bus Solo Point",
  "solo/dimatt": "Dim Amount",
  "solo/dim": "Dim",
  "solo/mono": "Monitor in Mono",
  "solo/mute": "Monitor Mute",
  "solo/dimpfl": "Dim on PFL",
};

const OUTPUTS: Record<string, string> = { aux: "Aux", p16: "Ultranet", usb: "USB" };
const EQ_PARTS: Record<string, string> = { type: "Type", f: "Frequency", g: "Gain", q: "Width (Q)" };

export interface Place {
  /** A strip's address, or one of `GROUPS`. */
  group: string;
  label: string;
}

/** The groups that are not strips. */
export const GROUPS: Record<string, string> = {
  preamps: "Preamps",
  muteGroups: "Mute Groups",
  effects: "Effects",
  routing: "Outputs",
  settings: "Links, Solo and Automix",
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
  if (section === "eq") return `EQ Band ${rest[0]} ${EQ_PARTS[rest[1] ?? ""] ?? rest[1]}`;
  if (section === "geq") return `Graphic EQ ${tail} Hz`;
  if (section === "mix") {
    const send = Number(rest[0]);
    const target = send > 6 ? `FX ${send - 6}` : `Bus ${send}`;
    const what = { level: "", tap: " Taken From", grpon: " as a Subgroup", pan: " Pan" }[rest[1] ?? ""];
    return `Send to ${target}${what ?? ` ${rest[1]}`}`;
  }
  return leaf;
}

/** What is in an effect slot. Its settings only have names once that is known. */
export type EffectIn = (slot: number) => Effect | undefined;
const nothing: EffectIn = () => undefined;

function controlAt(address: string, effectIn: EffectIn): Control | undefined {
  const slot = Number(address.split("/")[2]);
  const effect = effectIn(slot);
  return effect && controlsOf(effect, slot).find((control) => control.address === address);
}

export function describe(address: string, effectIn = nothing): Place {
  const [, first = "", second = "", ...rest] = address.split("/");
  const strip = first === "lr" ? "/lr" : `/${first}/${second}`;
  if (byBase.has(strip)) return { group: strip, label: stripLeaf(address.slice(strip.length + 1)) };
  const n = Number(second);
  switch (first) {
    case "headamp":
      return { group: "preamps", label: `Input ${n} ${rest[0] === "gain" ? "Gain" : "48 V"}` };
    case "fx": {
      if (rest[0] === "type") return { group: "effects", label: `FX ${n} Effect` };
      if (rest[0] === "insert") return { group: "effects", label: `FX ${n} Used As` };
      const control = controlAt(address, effectIn);
      return { group: "effects", label: `FX ${n} ${control ? settingName(control) : `Setting ${Number(rest[1])}`}` };
    }
    case "routing": {
      const n = Number(rest[0]);
      const output = second === "main" ? (n === 1 ? "Main Out" : "Phones") : `${OUTPUTS[second] ?? second} ${n}`;
      return { group: "routing", label: rest[1] === "pos" ? `${output} Taken From` : output };
    }
  }
  if (second === "mute") return { group: "muteGroups", label: `Mute Group ${rest[0]}` };
  if (second === "chlink") return { group: "settings", label: `Channels ${rest[0]} Linked` };
  if (second === "buslink") return { group: "settings", label: `Buses ${rest[0]} Linked` };
  if (second === "amixenable") return { group: "settings", label: `Automix ${rest[0]}` };
  if (second === "amixlock") return { group: "settings", label: `Automix ${rest[0]} Locked` };
  const leaf = `${second}/${rest.join("/")}`;
  return { group: "settings", label: SETTINGS[leaf] ?? leaf };
}

const DB = /\/(gain|fader|level|thr|range|mgain|g|rtntrim|weight|sourcetrim|dimatt)$|\/geq\//;
const HZ = /\/(hpf|f)$/;
const MS = /\/(attack|hold|release)$/;
const EQ_CODES = ["LCut", "LShv", "PEQ", "VEQ", "HShv", "HCut"];
const GATE_CODES = ["EXP2", "EXP3", "EXP4", "GATE", "DUCK"];

/** Makes a value from a file readable: `1k97` becomes `1.97 kHz`. */
export function readable(address: string, text: string, effectIn = nothing): string {
  if (address.startsWith("/fx/")) {
    if (address.endsWith("/type")) return EFFECTS.find((effect) => effect.code === text)?.name ?? text;
    if (address.endsWith("/insert")) return text === "ON" ? "Insert" : "Send Effect";
    const control = controlAt(address, effectIn);
    return control ? readSetting(control, text) : text;
  }
  // `Fx1A` is side A of the first slot.
  if (address.endsWith("/insert/fxslot")) return text === "OFF" ? "None" : text.replace(/^Fx(\d)(.*)$/, "FX $1 $2").trim();
  // Here L and R are the line inputs. In an output they are the main mix.
  if (address.endsWith("/config/insrc") && text.length === 1) return INPUTS[text === "L" ? 16 : 17]!;
  if (/\/routing\/.*\/src$|\/config\/(ins|rtns)rc$/.test(address)) return sourceWord(text);
  if (address.startsWith("/routing/")) return pointWord(text);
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

export const db = (value: number) => `${value > 0 ? "+" : ""}${Number(value.toFixed(1))} dB`;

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
