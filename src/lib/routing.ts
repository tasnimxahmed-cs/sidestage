import { scales } from "./scale";
import { buses, channels, fxReturns, fxSends, headamp, lineIn, main, nameOf, type Strip } from "./strips";
import type { Value } from "./types";

/** What can be connected to what. Every list is in the mixer's own order, so a position in it is the mixer's value. */

const pad = (n: number) => String(n).padStart(2, "0");
const numbered = (count: number, make: (n: number) => string) => Array.from({ length: count }, (_, i) => make(i + 1));

export const INPUTS = [...numbered(16, (n) => `Mic ${n}`), "Line 17", "Line 18", "Off"];
export const INPUT_OFF = INPUTS.length - 1;
export const USB_RETURNS = numbered(18, (n) => `USB ${n}`);
export const USB_PAIRS = numbered(9, (n) => `USB ${2 * n - 1}/${2 * n}`);
export const MAIN_SOURCES = ["Main Mix", "Monitor (Solo)", ...USB_PAIRS];

/** Where an output takes its sound from. "+ Mute" means that muting the strip silences it there too. */
export const POINTS = [
  "Analog",
  "Analog + Mute",
  "Input",
  "Input + Mute",
  "Pre EQ",
  "Pre EQ + Mute",
  "Post EQ",
  "Post EQ + Mute",
  "Pre Fader",
  "Pre Fader + Mute",
  "Post Fader",
];

export interface Source {
  group: string;
  label: string;
  /** Whose name goes after the label. */
  strip?: Strip;
}

const one = (group: string, strips: readonly Strip[]): Source[] =>
  strips.map((strip) => ({ group, label: strip.fallback, strip }));
const two = (group: string, strips: readonly Strip[]): Source[] =>
  strips.flatMap((strip) => ["Left", "Right"].map((side) => ({ group, label: `${strip.fallback} ${side}`, strip })));

/** What an aux or Ultranet output can play. USB can take all of these but the last 18, its own returns. */
export const SOURCES: Source[] = [
  ...one("Inputs", channels),
  ...two("Inputs", [lineIn]),
  ...two("FX Returns", fxReturns),
  ...one("Buses", buses),
  ...one("FX Sends", fxSends),
  ...two("Main", [main]),
  ...USB_RETURNS.map((label) => ({ group: "USB Returns", label })),
];
export const USB_SOURCES = SOURCES.slice(0, -USB_RETURNS.length);

/** The mixer's names for them, in the order `sourceName` expects. */
export const SOURCE_NAMES = SOURCES.map((source) => (source.strip ? nameOf(source.strip) : ""));

/** "Main Left: Main" says nothing more than "Main Left". */
export const sourceLabel = ({ label }: Source, name = "") => (label.startsWith(name) ? label : `${label}: ${name}`);

/** The outputs of one kind. */
export const outputs = {
  aux: numbered(6, (n) => `/routing/aux/${pad(n)}`),
  p16: numbered(16, (n) => `/routing/p16/${pad(n)}`),
  usb: numbered(18, (n) => `/routing/usb/${pad(n)}`),
};
export const MAIN_OUT = "/routing/main/01/src";
export const PHONES = "/routing/main/02/src";

/** Inputs that can listen to USB instead of what is plugged into the mixer. */
export const listens = (strip: Strip) => ({
  /** 0 for the mixer's own sockets or effect, 1 for USB. */
  usb: `${strip.base}/preamp/rtnsw`,
  usbReturn: `${strip.base}/config/rtnsrc`,
  usbTrim: `${strip.base}/preamp/rtntrim`,
  /** Only channels can pick another socket. */
  input: strip.kind === "channel" ? `${strip.base}/config/insrc` : undefined,
});
export const LISTENERS = [...channels, lineIn, ...fxReturns];
/** What a strip is called when it does not listen to USB. */
export const ownSource = (strip: Strip) => (strip.kind === "channel" ? "Mic/Line" : strip === lineIn ? "Line" : "Effect");

type Get = (address: string) => Value | undefined;

/** As in the warnings before a file is sent. */
const LOUDER = 6;

/**
 * What to say before a channel that is not muted gets another source, or nothing if it is safe: a mic with about
 * the same gain, or no source at all.
 */
export function sourceWarning(get: Get, strip: Strip, change: { usb?: number; input?: number }): string | undefined {
  if (get(strip.on) !== 1) return undefined;
  const at = listens(strip);
  const number = (address: string | undefined) => Number(address === undefined ? INPUT_OFF : (get(address) ?? INPUT_OFF));
  const was = { usb: get(at.usb) === 1, input: number(at.input) };
  const next = { usb: change.usb === undefined ? was.usb : change.usb === 1, input: change.input ?? was.input };
  if (next.usb) return was.usb ? undefined : "It is not muted, so anything playing on USB is heard at once.";
  // Its other source is not in use, so nothing is heard of this.
  if (!at.input) return was.usb ? "It is not muted, so it is heard at once." : undefined;
  if (next.input === INPUT_OFF || (!was.usb && next.input === was.input)) return undefined;
  const heard = `It is not muted, so ${INPUTS[next.input]} is heard at once.`;
  if (was.usb || was.input === INPUT_OFF) return heard;
  const gain = (input: number) => {
    const value = get(`${headamp(input + 1)}/gain`);
    return typeof value === "number" ? (input < 16 ? scales.micGain : scales.lineGain).toUnit(value) : undefined;
  };
  const [before, after] = [gain(was.input), gain(next.input)];
  if (before === undefined || after === undefined) return heard;
  const rise = Number((after - before).toFixed(1));
  return rise > LOUDER ? `${INPUTS[next.input]} has ${rise} dB more gain than ${INPUTS[was.input]}, and it is not muted.` : undefined;
}

export interface Setup {
  label: string;
  note: string;
  values: [string, number][];
}

const route = (outs: string[], from: number[], point: (source: number) => number) =>
  outs.flatMap((out, i): [string, number][] => [
    [`${out}/src`, from[i]!],
    [`${out}/pos`, point(from[i]!)],
  ]);
const [ANALOG, INPUT, INPUT_MUTE, PRE_EQ, POST_FADER] = [0, 2, 3, 4, 10];
const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => from + i);
const MAIN_LEFT = SOURCES.findIndex((source) => source.strip === main);
const FIRST_BUS = SOURCES.findIndex((source) => source.strip === buses[0]);
const FIRST_FX = SOURCES.findIndex((source) => source.strip === fxReturns[0]);
const FIRST_USB = USB_SOURCES.length;
const inputStrips = [...channels, lineIn];

/** Whole pages set at once, like the buttons in X AIR Edit. */
export const setups: Record<"inputs" | "outputs" | "usb" | "p16", Setup[]> = {
  inputs: [
    {
      label: "All on Mic/Line",
      note: "Channels 1 to 16 and 17/18 listen to what is plugged into the mixer.",
      values: inputStrips.map((strip) => [listens(strip).usb, 0]),
    },
    {
      label: "All on USB",
      note: "Channels 1 to 16 and 17/18 listen to the computer. The mics go silent on them.",
      values: inputStrips.map((strip) => [listens(strip).usb, 1]),
    },
    {
      label: "Straight Through",
      note: "Every channel gets the mic input and the USB return with its own number. Whether it listens to USB stays as it is.",
      values: [
        ...channels.flatMap((strip, i): [string, number][] => [
          [listens(strip).input!, i],
          [listens(strip).usbReturn, i],
        ]),
        [listens(lineIn).usbReturn, 8],
      ],
    },
  ],
  outputs: [
    {
      label: "Usual Outputs",
      note: "Main Out plays the main mix, Phones play the monitor, and Aux 1 to 6 play Bus 1 to 6 after their faders.",
      values: [[MAIN_OUT, 0], [PHONES, 1], ...route(outputs.aux, range(FIRST_BUS, FIRST_BUS + 5), () => POST_FADER)],
    },
  ],
  usb: [
    {
      label: "Channels",
      note: "USB 1 to 18 record the inputs as they come in.",
      values: route(outputs.usb, range(0, 17), () => ANALOG),
    },
    {
      label: "Channels and Main",
      note: "USB 1 to 16 record the channels as they come in, and 17/18 the main mix before its EQ.",
      values: route(outputs.usb, [...range(0, 15), MAIN_LEFT, MAIN_LEFT + 1], (from) => (from < 16 ? ANALOG : PRE_EQ)),
    },
  ],
  p16: [
    {
      label: "Channels",
      note: "Ultranet 1 to 16 get channels 1 to 16. A muted channel is silent there too.",
      values: route(outputs.p16, range(0, 15), () => INPUT_MUTE),
    },
    {
      label: "Channels, Buses, Main",
      note: "Ultranet gets channels 1 to 8, Bus 1 to 6, and the main mix.",
      values: route(outputs.p16, [...range(0, 7), ...range(FIRST_BUS, FIRST_BUS + 5), MAIN_LEFT, MAIN_LEFT + 1], () => INPUT),
    },
    {
      label: "Channels and FX",
      note: "Ultranet gets channels 1 to 8 and the four FX returns.",
      values: route(outputs.p16, [...range(0, 7), ...range(FIRST_FX, FIRST_FX + 7)], () => INPUT),
    },
    {
      label: "USB",
      note: "Ultranet gets USB returns 1 to 16.",
      values: route(outputs.p16, range(FIRST_USB, FIRST_USB + 15), () => INPUT),
    },
  ],
};

/** A file's word for a source, in plain words. */
export function sourceWord(word: string): string {
  const fixed: Record<string, string> = { L: "Main Left", R: "Main Right", LR: "Main Mix", MON: "Monitor (Solo)", OFF: "Off" };
  return (
    fixed[word] ??
    word
      .replace(/^In0?(\d+)$/, "Mic $1")
      .replace(/^U0?(\d{1,2})$/, "USB $1")
      .replace(/^U0?(\d{1,2})(\d\d)$/, (_, a: string, b: string) => `USB ${a}/${Number(b)}`)
      .replace(/^Ch0?(\d+)$/, "Ch $1")
      .replace(/^Aux([LR])$/, "17/18 $1")
      .replace(/^Fx(\d)([LR])$/, "FX $1 Return $2")
      .replace(/^Bus(\d)$/, "Bus $1")
      .replace(/^Send(\d)$/, "FX $1 Send")
      .replace(/ L$/, " Left")
      .replace(/ R$/, " Right")
  );
}

const POINT_WORDS = ["AIN", "AIN+M", "IN", "IN+M", "PREEQ", "PREEQ+M", "POSTEQ", "POSTEQ+M", "PRE", "PRE+M", "POST"];
export const pointWord = (word: string) => POINTS[POINT_WORDS.indexOf(word)] ?? word;
