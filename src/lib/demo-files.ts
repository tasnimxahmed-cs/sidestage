import { initialSettings } from "./effects";
import type { Change, FileAccess, FileInfo, Part, Value } from "./types";

/** Files for the browser demo: enough to design the screens against. */
export function demoFiles(mixer: Map<string, Value>, onEvent: (done: number, total: number) => void): FileAccess {
  let file = new Map<string, Value>();
  let info: FileInfo | undefined;
  let stopped = false;

  const partOf = (address: string): Part => {
    if (/^\/fx\/|\/insert\//.test(address)) return "effects";
    if (address.startsWith("/headamp")) return address.endsWith("gain") ? "gain" : "phantom";
    if (/config\/(name|color)$/.test(address)) return "names";
    if (/^\/routing\/|\/config\/(ins|rtns)rc$|\/rtnsw$/.test(address)) return "routing";
    if (/\/on$/.test(address) && /\/mix\/on$|^\/dca/.test(address)) return "mutes";
    if (/\/mix\/\d\d\//.test(address)) return "sends";
    if (/\/(fader|pan|lr)$/.test(address)) return "faders";
    if (address.includes("/eq")) return "eq";
    if (address.includes("/gate")) return "gate";
    if (address.includes("/dyn")) return "compressor";
    return "settings";
  };
  const spell = (address: string, value: Value | undefined) => {
    if (typeof value !== "number") return `"${value ?? ""}"`;
    if (/\/(on|phantom)$/.test(address)) return value ? "ON" : "OFF";
    if (address.endsWith("gain")) return (value * 72 - 12).toFixed(1);
    if (address.endsWith("fader") || address.endsWith("level")) return (value * 40 - 30).toFixed(1);
    return Number.isInteger(value) ? String(value) : value.toFixed(2);
  };
  const changes = (): Change[] =>
    [...file]
      .filter(([address, value]) => mixer.get(address) !== value)
      .map(([address, value]) => ({
        address,
        part: partOf(address),
        before: spell(address, mixer.get(address)),
        after: spell(address, value),
      }));
  const start = (name: string, kind: FileInfo["kind"], edits: [string, Value][]) => {
    const wanted = ([address]: [string, Value]) =>
      !address.startsWith("/-") && (kind === "scene" || /^\/ch\/01\/(config\/(name|color)|preamp\/[hi]|gate|eq|dyn)/.test(address));
    file = new Map([...mixer].filter(wanted));
    for (const [address, value] of edits) file.set(address, value);
    return (info = { name, kind, changed: false, missingLines: 0, unreadEffects: [] });
  };

  return {
    open: async (kind) =>
      kind === "preset"
        ? start("Beatbox.chn", "preset", [["/ch/01/config/name", "[VP] ONE"], ["/ch/01/eq/2/g", 0.7], ["/ch/01/dyn/thr", 0.6]])
        : start("Closer with a beatbox solo.scn", "scene", [
        ["/headamp/01/gain", 0.667],
        ["/ch/01/config/name", "[VP] ONE"],
        ["/ch/02/mix/on", 0],
        ["/ch/02/mix/fader", 0.6],
        ["/ch/04/mix/fader", 0.75],
        ["/ch/04/mix/08/level", 0.5],
        ["/ch/04/eq/2/g", 0.7],
        ["/lr/mix/fader", 0.75],
      ]),
    capture: async (channel) => ({ ...start(channel ? "New Channel Strip.chn" : "New Scene.scn", channel ? "preset" : "scene", []), changed: true }),
    save: async () => info && (info = { ...info, changed: false }),
    close: async () => void (info = undefined),
    values: async () => [...file],
    set: async (address, value) => {
      file.set(address, value);
      const slot = /^\/fx\/(\d)\/type$/.exec(address)?.[1];
      if (slot) for (const [key, start] of initialSettings(Number(slot), Number(value))) file.set(key, start);
    },
    compare: async () => changes(),
    check: async (_channel, addresses) =>
      addresses.includes("/headamp/01/gain")
        ? [{ type: "gainRises", input: 1, from: 12, to: 36, heardOn: { channels: [1, 2, 3], anyOpen: true } }]
        : [],
    send: async (_channel, addresses) => {
      stopped = false;
      let done = 0;
      for (const address of addresses) {
        await new Promise((resolve) => setTimeout(resolve, 120));
        if (stopped) return { end: "stopped", confirmed: done, total: addresses.length, failed: [] };
        mixer.set(address, file.get(address)!);
        onEvent(++done, addresses.length);
      }
      return { end: "finished", confirmed: done, total: done, failed: [] };
    },
    stop: async () => void (stopped = true),
  };
}
