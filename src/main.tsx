import "@fontsource-variable/atkinson-hyperlegible-next/wght.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app";
import { initFiles } from "./lib/files";
import { paSolo } from "./lib/pa-solo";
import { initRemote } from "./lib/remote";
import { initRoster } from "./lib/roster";
import { initSetlist } from "./lib/setlist";
import { initSettings } from "./lib/settings";
import { initStore } from "./lib/store";
import { loadTransport } from "./lib/transport";
import { Guard } from "./ui/guard";
import "./styles/tokens.css";
import "./styles/app.css";

const transport = await loadTransport();
const store = initStore(transport);
initSettings(transport.system);
initFiles(transport.files);
initRoster(transport.strips);
initRemote(transport.remote, initSetlist(transport.setlist));
// Before connecting, so that it sees the connection begin.
paSolo();
// The design preview has no mixer to look for.
if (import.meta.env.MODE === "preview") await store.connect("demo");

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Guard what="Sidestage" action={{ label: "Start Again", run: () => window.location.reload() }}>
      <App />
    </Guard>
  </StrictMode>,
);
