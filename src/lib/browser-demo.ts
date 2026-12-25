import { demoFiles } from "./demo-files";
import { demoStrips } from "./demo-strips";
import openingState from "./demo-state.json";
import { initialSettings } from "./effects";
import { faderToDb } from "./scale";
import type { Invitation, MixerEvent, MixerInfo, RemoteAccess, Transport, Value } from "./types";

const INFO: MixerInfo = { ip: "127.0.0.1", name: "Demo Mixer", model: "XR18", firmware: "1.22" };

/** Looks like the remote, but a browser cannot serve a page to a phone. */
function demoRemote(): RemoteAccess {
  let invitation: Invitation | null = null;
  const path = Array.from({ length: 29 * 29 }, (_, i) => ((i * 7919) % 13 < 6 ? `M${i % 29} ${Math.floor(i / 29)}h1v1h-1z` : "")).join("");
  return {
    read: async () => invitation,
    turn: async (on) => (invitation = on ? { address: "http://192.168.1.20:1818", code: "ABCD2345", picture: { size: 29, path }, phones: 1 } : null),
    songs: async () => {},
  };
}

/** An in-browser stand-in for crates/xr18-sim, just rich enough to design against. */
export function browserDemo(): Transport {
  const params = new Map<string, Value>(Object.entries(openingState as Record<string, Value>));
  const saved = new Map<number, [string, Value][]>();
  let emit: (event: MixerEvent) => void = () => {};
  let timer: ReturnType<typeof setInterval> | undefined;
  let frame = 0;

  const number = (address: string) => Number(params.get(address) ?? 0);

  function change(values: [string, Value][]) {
    for (const [address, value] of values) params.set(address, value);
    emit({ type: "params", values });
  }

  function snapshot(slot: number): [string, Value][] {
    const own = saved.get(slot);
    if (own) return own;
    return Array.from({ length: 13 }, (_, i) => i + 1).flatMap((ch): [string, Value][] => {
      const live = slot === 1 || slot === 6 ? false : slot === 4 ? ch === 1 : true;
      const base = `/ch/${String(ch).padStart(2, "0")}/mix`;
      return [
        [`${base}/on`, live ? 1 : 0],
        [`${base}/fader`, 0.66 + Math.sin(ch * slot * 0.9) * 0.08],
      ];
    });
  }

  function levelOf(channel: number) {
    const t = frame * 0.05;
    if (channel === 0) return -8 - ((t * 2) % 1) * 38;
    if (channel === 1) return -17 + 4 * Math.sin(t * 1.1);
    if (channel > 12) return -85;
    const phrase = Math.sin(t * 0.35 + channel * 0.7);
    return phrase > -0.55 ? -20 + phrase * 7 + Math.sin(t * (3 + channel * 0.37)) * 2.5 : -58;
  }

  function sendMeters() {
    frame += 1;
    const levels = Array.from({ length: 16 }, (_, channel) => levelOf(channel));
    const sum = (leaf: string) => {
      const power = levels.reduce((total, level, i) => {
        const base = `/ch/${String(i + 1).padStart(2, "0")}/mix`;
        const position = number(`${base}/${leaf}`);
        const live = number(`${base}/on`) === 1 && position > 0;
        return live ? total + 10 ** ((level + faderToDb(position)) / 10) : total;
      }, 0);
      return power > 0 ? 10 * Math.log10(power) : -128;
    };
    const master = number("/lr/mix/on") ? faderToDb(number("/lr/mix/fader")) : -128;
    const main = sum("fader") + master;
    const sends = Array.from({ length: 10 }, (_, i) => sum(`${String(i + 1).padStart(2, "0")}/level`));
    const all = [...levels, -128, -128, -26, -27, -34, -33, -128, -128, -128, -128, ...sends];
    all.push(main, main - 0.8, main, main - 0.8);
    const raw = (db: number) => Math.round(Math.max(-128, Math.min(0, db)) * 256);
    emit({ type: "meters", id: 1, values: all.map(raw) });

    // In, ten meters of its own, and out, for each of the four effects.
    const effects = [1, 2, 3, 4].flatMap((slot) => {
      const inserted = number(`/fx/${slot}/insert`) === 1;
      const sides = [2 * slot - 1, 2 * slot].map((side) => {
        if (!inserted) return sends[5 + slot]!;
        const user = levels.findIndex((_, i) => number(`/ch/${String(i + 1).padStart(2, "0")}/insert/fxslot`) === side);
        return levels[user] ?? -128;
      });
      return [...sides, ...new Array<number>(10).fill(0), ...sides.map((level) => level - 3)];
    });
    emit({ type: "meters", id: 3, values: effects.map(raw) });

    const dynamics = new Array<number>(39).fill(0);
    levels.forEach((level, i) => {
      const base = `/ch/${String(i + 1).padStart(2, "0")}`;
      if (number(`${base}/gate/on`) && level < -45) dynamics[i] = raw(-24);
      if (number(`${base}/dyn/on`)) dynamics[16 + i] = raw(-Math.max(0, level + 22) * 0.6);
    });
    emit({ type: "meters", id: 6, values: dynamics });
  }

  async function start(onEvent: (event: MixerEvent) => void) {
    emit = onEvent;
    clearInterval(timer);
    timer = setInterval(sendMeters, 50);
    queueMicrotask(() => {
      emit({ type: "link", link: "online" });
      emit({ type: "params", values: [...params] });
      emit({ type: "sync", done: params.size, total: params.size });
      emit({ type: "health", health: { usual: 3, slowest: 18, lost: 0, levelGap: 60, reading: 1100 } });
    });
    return INFO;
  }

  return {
    discover: async () => [INFO],
    connect: (_ip, onEvent) => start(onEvent),
    connectDemo: start,
    disconnect: async () => clearInterval(timer),
    set: async (address, value) => {
      if (address === "/-snap/load") {
        const slot = Number(value);
        const name = params.get(`/-snap/${String(slot).padStart(2, "0")}/name`) ?? "";
        change([...snapshot(slot), ["/-snap/name", name], ["/-snap/index", slot]]);
      } else if (address === "/-snap/save") {
        const slot = Number(value);
        saved.set(slot, [...params].filter(([key]) => !key.startsWith("/-")));
        const name = params.get("/-snap/name") ?? "";
        change([[`/-snap/${String(slot).padStart(2, "0")}/name`, name], ["/-snap/index", slot]]);
      } else if (address === "/-action/clearsolo") {
        const solos = [...params.keys()].filter((key) => key.startsWith("/-stat/solosw/"));
        change(solos.map((key) => [key, 0]));
      } else {
        params.set(address, value);
        const slot = /^\/fx\/(\d)\/type$/.exec(address)?.[1];
        if (slot) setTimeout(() => change(initialSettings(Number(slot), Number(value))), 150);
      }
    },
    files: demoFiles(params, (done, total) => {
      emit({ type: "sending", done, total });
      emit({ type: "params", values: [...params] });
    }),
    remote: demoRemote(),
    system: { size: async () => {}, showBackups: async () => {} },
    setlist: { read: async () => [], save: async () => {} },
    strips: demoStrips(params, async (values) => {
      for (const done of [0.25, 0.5, 0.75]) {
        await new Promise((resolve) => setTimeout(resolve, 80));
        emit({ type: "sending", done, total: 1 });
      }
      change(values);
      return { end: "finished", confirmed: values.length, total: values.length, failed: [] };
    }),
  };
}
