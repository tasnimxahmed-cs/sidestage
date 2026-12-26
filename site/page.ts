import { deskIn } from "./desk";

const el = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const frames = [...document.querySelectorAll("iframe")];

/* ---- Only what is on screen works, so that the page stays light ---------- */

const visible = new Set<Element>();
let singing = !matchMedia("(prefers-reduced-motion: reduce)").matches;
const conduct = () => frames.forEach((frame) => deskIn(frame)?.sing(singing && visible.has(frame)));

const soon = new IntersectionObserver(
  (entries) => {
    for (const { isIntersecting, target } of entries) {
      if (!isIntersecting) continue;
      const frame = target as HTMLIFrameElement;
      if (frame.dataset.src) frame.src = frame.dataset.src;
      soon.unobserve(frame);
    }
  },
  { rootMargin: "700px" },
);
const now = new IntersectionObserver((entries) => {
  for (const { isIntersecting, target } of entries) visible[isIntersecting ? "add" : "delete"](target);
  conduct();
});
for (const frame of frames) {
  if (frame.dataset.src) soon.observe(frame);
  now.observe(frame);
}
// A frame says when it is ready to be told.
window.addEventListener("message", (event) => {
  if (event.origin === location.origin && event.data === "desk ready") conduct();
});

const singers = el<HTMLButtonElement>("singers");
const showSinging = () => {
  singers.textContent = singing ? "Stop the Singers" : "Start the Singers";
  singers.setAttribute("aria-pressed", String(singing));
};
showSinging();
singers.addEventListener("click", () => {
  singing = !singing;
  showSinging();
  conduct();
});

/* ---- A window of any width ------------------------------------------------ */

const fit = el("fit");
const edge = el<HTMLButtonElement>("fit-edge");
const NARROWEST = 334;
let share = 100;

function resize(to: number) {
  share = Math.min(100, Math.max(0, to));
  const room = fit.parentElement!.clientWidth;
  fit.style.width = share === 100 ? "" : `${Math.min(room, NARROWEST + ((room - NARROWEST) * share) / 100)}px`;
  edge.setAttribute("aria-valuenow", String(Math.round(share)));
  edge.setAttribute("aria-valuetext", `${fit.clientWidth} pixels`);
}

edge.addEventListener("pointerdown", (event) => {
  event.preventDefault();
  edge.focus();
  edge.setPointerCapture(event.pointerId);
  fit.dataset.dragging = "";
  const room = fit.parentElement!.clientWidth - NARROWEST;
  const start = event.clientX - (room * share) / 100;
  const move = (moved: PointerEvent) => room > 0 && resize(((moved.clientX - start) / room) * 100);
  const end = () => {
    edge.removeEventListener("pointermove", move);
    edge.removeEventListener("pointerup", end);
    edge.removeEventListener("pointercancel", end);
    delete fit.dataset.dragging;
  };
  edge.addEventListener("pointermove", move);
  edge.addEventListener("pointerup", end);
  edge.addEventListener("pointercancel", end);
});
edge.addEventListener("keydown", (event) => {
  const step = { ArrowLeft: -5, ArrowDown: -5, ArrowRight: 5, ArrowUp: 5, Home: -100, End: 100 }[event.key];
  if (!step) return;
  event.preventDefault();
  resize(share + step);
});

/* ---- Cutting the network -------------------------------------------------- */

const shaky = el<HTMLIFrameElement>("shaky");
const network = el<HTMLButtonElement>("network");
const says = el("network-says");
let up = true;
let started = 0;
let watching: ReturnType<typeof setInterval> | undefined;

network.addEventListener("click", () => {
  const desk = deskIn(shaky);
  if (!desk) return;
  up = !up;
  started = performance.now();
  desk.network(up);
  network.textContent = up ? "Cut the Network" : "Bring It Back";
  clearInterval(watching);
  const wasLost = desk.view().link === "lost";
  const look = () => {
    const seconds = ((performance.now() - started) / 1000).toFixed(1);
    if (!up) {
      const lost = desk.view().link === "lost";
      says.textContent = lost ? "The app has noticed. Try to move a fader." : "Cut. Levels have stopped coming in.";
      if (lost) clearInterval(watching);
    } else if (Number(seconds) >= 1.3 || !wasLost) {
      says.textContent = "Connected, and read again.";
      clearInterval(watching);
    } else says.textContent = "Back. Reading the mixer again.";
  };
  watching = setInterval(look, 100);
  look();
});

/* ---- Screens -------------------------------------------------------------- */

const SAYS: Record<string, string> = {
  channel: "Input, low cut, gate, EQ, compressor, groups, inserts and sends of one strip, on one page. The numbered points of the EQ can be dragged.",
  lineup: "Who sings what, into which mic. Each person has a strip for each role and a gain for each mic, and one button loads them all.",
  routing: "What every input listens to, and what Main Out, the aux outputs, phones, USB and Ultranet play.",
  snapshots: "The mixer’s snapshots in the order of your show. Drag them into another order. Previous, Next and the phone follow it.",
  file: "Opens scenes and channel strips from X AIR Edit, and shows what they would change before anything is sent. You choose which parts to send.",
  "mixer-light": "The same mixer for daylight.",
};
const tabs = [...document.querySelectorAll<HTMLButtonElement>(".screens-tabs [role=tab]")];
const image = el<HTMLImageElement>("screen-image");
const images = import.meta.glob<string>("./images/*.webp", { eager: true, query: "?url", import: "default" });

function show(tab: HTMLButtonElement) {
  const name = tab.dataset.image!;
  for (const other of tabs) {
    other.setAttribute("aria-selected", String(other === tab));
    other.tabIndex = other === tab ? 0 : -1;
  }
  image.src = images[`./images/${name}.webp`]!;
  image.alt = `The ${tab.textContent} tab of Sidestage`;
  if (name === "mixer-light") image.alt = "The Mixer tab of Sidestage in its light theme";
  el("screen-says").textContent = SAYS[name]!;
  el("screen").setAttribute("aria-labelledby", tab.id);
}
tabs.forEach((tab, i) => {
  tab.addEventListener("click", () => show(tab));
  tab.addEventListener("keydown", (event) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    const next = step && tabs[(i + step + tabs.length) % tabs.length];
    if (!next) return;
    event.preventDefault();
    next.focus();
    show(next);
  });
});
