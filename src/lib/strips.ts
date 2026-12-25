/** What each strip is and where its controls live on the mixer. */

export type StripKind = "channel" | "return" | "bus" | "fxsend" | "dca" | "main";

export interface Strip {
  id: string;
  kind: StripKind;
  /** Address prefix, for example "/ch/01". */
  base: string;
  /** Shown when the mixer has no name for it. */
  fallback: string;
  fader: string;
  on: string;
  pan?: string;
  solo: string;
  /** Positions in the level meter packet. Two for stereo. */
  meters: number[];
  /** Positions in the dynamics meter packet. */
  gateMeter?: number;
  compMeter?: number;
  eqBands: number;
}

const pad = (n: number) => String(n).padStart(2, "0");
const solo = (n: number) => `/-stat/solosw/${pad(n)}`;
const times = <T>(count: number, make: (n: number) => T) =>
  Array.from({ length: count }, (_, i) => make(i + 1));

function mixStrip(strip: Omit<Strip, "fader" | "on" | "id">): Strip {
  const { base } = strip;
  return { ...strip, id: base, fader: `${base}/mix/fader`, on: `${base}/mix/on` };
}

export const channels = times(16, (n) =>
  mixStrip({
    kind: "channel",
    base: `/ch/${pad(n)}`,
    fallback: `Ch ${n}`,
    pan: `/ch/${pad(n)}/mix/pan`,
    solo: solo(n),
    meters: [n - 1],
    gateMeter: n - 1,
    compMeter: 15 + n,
    eqBands: 4,
  }),
);

/** Line inputs 17 and 18 as one stereo strip. The mixer calls it an aux return, but it is an input like the others. */
export const lineIn = mixStrip({
  kind: "return",
  base: "/rtn/aux",
  fallback: "17/18",
  pan: "/rtn/aux/mix/pan",
  solo: solo(17),
  meters: [16, 17],
  eqBands: 4,
});

export const fxReturns = times(4, (n) =>
  mixStrip({
    kind: "return",
    base: `/rtn/${n}`,
    fallback: `FX ${n} Return`,
    pan: `/rtn/${n}/mix/pan`,
    solo: solo(17 + n),
    meters: [16 + 2 * n, 17 + 2 * n],
    eqBands: 4,
  }),
);

const inputs = [...channels, lineIn];

export const buses = times(6, (n) =>
  mixStrip({
    kind: "bus",
    base: `/bus/${n}`,
    fallback: `Bus ${n}`,
    pan: `/bus/${n}/mix/pan`,
    solo: solo(39 + n),
    meters: [25 + n],
    compMeter: 31 + n,
    eqBands: 6,
  }),
);

export const fxSends = times(4, (n) =>
  mixStrip({
    kind: "fxsend",
    base: `/fxsend/${n}`,
    fallback: `FX ${n} Send`,
    solo: solo(45 + n),
    meters: [31 + n],
    eqBands: 0,
  }),
);

export const dcas: Strip[] = times(4, (n) => ({
  id: `/dca/${n}`,
  kind: "dca",
  base: `/dca/${n}`,
  fallback: `DCA ${n}`,
  fader: `/dca/${n}/fader`,
  on: `/dca/${n}/on`,
  solo: solo(50 + n),
  meters: [],
  eqBands: 0,
}));

export const main = mixStrip({
  kind: "main",
  base: "/lr",
  fallback: "Main",
  pan: "/lr/mix/pan",
  solo: solo(50),
  meters: [36, 37],
  compMeter: 38,
  eqBands: 6,
});

export const layers = [
  { id: "inputs", label: "Inputs", strips: inputs },
  { id: "returns", label: "Returns", strips: fxReturns },
  { id: "outputs", label: "Buses and FX", strips: [...buses, ...fxSends] },
  { id: "dcas", label: "DCAs", strips: dcas },
] as const;

export type LayerId = (typeof layers)[number]["id"];

export const allStrips: Strip[] = [...inputs, ...fxReturns, ...buses, ...fxSends, ...dcas, main];

/** Strips with processing worth opening on their own, as the Channel view lists them. */
export const sections = [
  { label: "Inputs", strips: inputs },
  { label: "FX Returns", strips: fxReturns },
  { label: "Aux Outs", strips: buses },
  { label: "Main Out", strips: [main] },
];

/** Places a channel can be sent. Sends 1-6 are buses, 7-10 are effects. */
export const sendTargets = [...buses, ...fxSends].map((strip, i) => ({ strip, send: pad(i + 1) }));

export const canSend = (strip: Strip) => strip.kind === "channel" || strip.kind === "return";
export const sendLevel = (strip: Strip, send: string) => `${strip.base}/mix/${send}/level`;
/** Where a send takes its sound from, in the mixer's own order. */
export const sendTap = (strip: Strip, send: string) => `${strip.base}/mix/${send}/tap`;
export const SEND_TAPS = ["Input", "Pre EQ", "Post EQ", "Pre Fader", "Post Fader", "Subgroup"];
/** A subgroup is a bus, so an FX send cannot feed one. */
export const FX_SEND_TAPS = SEND_TAPS.slice(0, 5);
/** Which DCAs or mute groups a strip is in: one bit each, the lowest for group 1. */
export const groupBits = (strip: Strip, kind: "dca" | "mute") => `${strip.base}/grp/${kind}`;
export const hasGroups = (strip: Strip) => strip.kind !== "main" && strip.kind !== "dca";
export const nameOf = (strip: Strip) => `${strip.base}/config/name`;
export const colorOf = (strip: Strip) => `${strip.base}/config/color`;
export const snapshotName = (slot: number) => `/-snap/${pad(slot)}/name`;
export const headamp = (input: number) => `/headamp/${pad(input)}`;
