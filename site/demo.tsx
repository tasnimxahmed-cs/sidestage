import "@fontsource-variable/atkinson-hyperlegible-next/wght.css";
import { StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { App } from "../src/app";
import { browserDemo } from "../src/lib/browser-demo";
import { initFiles } from "../src/lib/files";
import { clearMeters } from "../src/lib/meter-loop";
import { paSolo } from "../src/lib/pa-solo";
import { initRemote } from "../src/lib/remote";
import { initRoster } from "../src/lib/roster";
import { initSetlist } from "../src/lib/setlist";
import { initSettings } from "../src/lib/settings";
import { initStore } from "../src/lib/store";
import type { MixerEvent, Song, Transport } from "../src/lib/types";
import { FxView } from "../src/views/fx";
import { Guard } from "../src/ui/guard";
import "../src/styles/tokens.css";
import "../src/styles/app.css";
import "./demo.css";

/** As long as the app waits before it says so, and about as long as it reads a mixer on a good network. */
const NOTICE_MS = 2500;
const READ_MS = 1200;

const demo = browserDemo();
let tell: (event: MixerEvent) => void = () => {};
let up = true;
let singing = true;
let songs: Song[] = [];
let version = 1;
let waiting: (() => void)[] = [];
let change: ReturnType<typeof setTimeout> | undefined;

/** The demo that is used for design work, with a network that can be cut. */
const transport: Transport = {
  ...demo,
  connectDemo: (onEvent) => {
    tell = onEvent;
    return demo.connectDemo((event) => {
      if (up && (singing || event.type !== "meters")) onEvent(event);
    });
  },
  set: async (address, value) => {
    if (up) await demo.set(address, value);
  },
  remote: {
    ...demo.remote,
    songs: async (order) => {
      songs = order;
      announce();
    },
  },
};

const store = initStore(transport);
const settings = initSettings(transport.system);
initFiles(transport.files);
initRoster(transport.strips);
initRemote(transport.remote, initSetlist(transport.setlist));
paSolo();
// Not kept: the frames on the page share one storage.
settings.state = { ...settings.state, theme: "dark", size: "100", firstTab: "mixer" };
document.documentElement.dataset.theme = "dark";

function announce() {
  version += 1;
  waiting.forEach((done) => done());
  waiting = [];
}
store.watch(/^\/-snap\/index$/, announce);

const current = () => Number(store.get("/-snap/index") ?? 0) || null;
function around() {
  const at = songs.findIndex(({ slot }) => slot === current());
  return { previous: songs[at - 1] ?? null, now: songs[at] ?? null, next: songs[at + 1] ?? null };
}

window.desk = {
  view: () => ({
    link: store.status.link,
    ready: songs.length > 0,
    ...around(),
    current: current(),
    version,
    clock: Math.floor(performance.now()),
  }),
  news: (seen, ms) =>
    seen !== version ? Promise.resolve() : new Promise((done) => {
      waiting.push(done);
      setTimeout(done, ms);
    }),
  load: (slot, from) => {
    if (!store.editable) return "offline";
    const { previous, next } = around();
    if (from !== current() || ![previous, next].some((song) => song?.slot === slot)) return "moved";
    paSolo().turnOff();
    store.trigger("/-snap/load", slot);
    return undefined;
  },
  network: (on) => {
    clearTimeout(change);
    if (!on) {
      up = false;
      change = setTimeout(() => {
        tell({ type: "link", link: "lost" });
        announce();
      }, NOTICE_MS);
      return;
    }
    const started = performance.now();
    if (store.status.link === "lost") tell({ type: "link", link: "online" });
    const read = () => {
      const done = Math.min(1, (performance.now() - started) / READ_MS);
      tell({ type: "sync", done, total: 1 });
      if (done < 1) {
        change = setTimeout(read, 80);
        return;
      }
      up = true;
      void transport.connectDemo(tell);
      announce();
    };
    read();
  },
  sing: (on) => {
    singing = on;
    if (!on) clearMeters();
  },
};

/** The effects without the rest of the app, beginning with the hall. */
function Effects() {
  const [slot, setSlot] = useState(2);
  return (
    <div className="app">
      <main className="view">
        <FxView slot={slot} onPick={setSlot} />
      </main>
    </div>
  );
}

const effects = new URLSearchParams(location.search).get("show") === "effects";
await store.connect("demo");
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Guard what="The Demo" action={{ label: "Start Again", run: () => window.location.reload() }}>
      {effects ? <Effects /> : <App />}
    </Guard>
  </StrictMode>,
);
window.parent.postMessage("desk ready", location.origin);
