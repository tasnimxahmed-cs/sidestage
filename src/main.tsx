import "@fontsource-variable/atkinson-hyperlegible-next/wght.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app";
import { initStore } from "./lib/store";
import { loadTransport } from "./lib/transport";
import "./styles/tokens.css";
import "./styles/app.css";

const store = initStore(await loadTransport());
// The design preview has no mixer to look for.
if (import.meta.env.MODE === "preview") await store.connect("demo");

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
