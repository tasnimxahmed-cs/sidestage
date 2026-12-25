// @ts-check
/**
 * The page on the phone. It shows what the laptop says, and never what it hopes for: a song counts as
 * loaded only when the mixer has said so.
 *
 * @typedef {{ slot: number, name: string }} Song
 * @typedef {{ link: "online" | "lost" | "none", ready: boolean, previous: Song | null, now: Song | null, next: Song | null,
 *   current: number | null, version: number, clock: number }} View
 */

/** The laptop answers at least once a second. */
const NO_CONTACT_MS = 2500;
const PRESS_MS = 2000;
/** Longer than the laptop waits for the mixer, so that pressing again is then allowed. */
const CONFIRM_MS = 3000;
/** The second tap of a double tap must not hit the song that has just moved under the finger. */
const REST_MS = 1000;
const GREEN_MS = 2000;

/** @type {<T extends HTMLElement>(id: string) => T} */
const el = (id) => /** @type {any} */ (document.getElementById(id));
const remote = el("remote");
const ask = el("ask");
const buttons = { previous: /** @type {HTMLButtonElement} */ (el("previous")), next: /** @type {HTMLButtonElement} */ (el("next")) };

const codeInAddress = () => location.hash.slice(1).toUpperCase().replace(/[^A-Z0-9]/g, "");

/** @type {View | undefined} */
let view;
let contact = false;
/** Only just began to ask, so there is no reason for alarm yet. */
let searching = true;
/** The song that was asked for and not confirmed yet. @type {Song | undefined} */
let waiting;
let problem = "";
let restUntil = 0;
let greenUntil = 0;
/** What to add to this phone's clock to get the laptop's. Never more than that, or a press would come from the future. */
let ahead = -Infinity;
/** Ends the question that is under way, for example when the phone was asleep meanwhile. */
let hurry = new AbortController();
/** One round of asking at a time. */
let round = 0;

const wait = (/** @type {number} */ ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** @param {string} path @param {number} ms @param {RequestInit} [more] */
async function call(path, ms, more) {
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), ms);
  const now = () => stop.abort();
  const { signal } = hurry;
  if (!more) signal.addEventListener("abort", now);
  try {
    const answer = await fetch(path, { ...more, cache: "no-store", headers: { "X-Code": codeInAddress() }, signal: stop.signal });
    // Read here, because the answer can also break off in the middle.
    return { status: answer.status, text: await answer.text() };
  } finally {
    clearTimeout(timer);
    signal.removeEventListener("abort", now);
  }
}

function render() {
  const now = performance.now();
  const online = contact && view?.link === "online";
  const status = !contact
    ? searching ? "Looking for the Laptop…" : "No Contact With the Laptop"
    : view?.link === "lost" ? "The Laptop Lost the Mixer"
    : view?.link === "none" ? "The Laptop Is Not Connected to a Mixer"
    : view?.ready ? "Connected" : "Reading the Songs…";
  remote.dataset.contact = online ? "ok" : searching ? "none" : "lost";
  el("status-text").textContent = status;
  el("now-label").textContent = waiting ? "Loading" : "Now";
  el("now-name").textContent = waiting?.name ?? view?.now?.name ?? "–";
  el("now").dataset.confirmed = String(online && !waiting && now < greenUntil);
  el("problem").textContent = problem;
  const resting = Boolean(waiting) || now < restUntil;
  for (const [which, end] of /** @type {const} */ ([["previous", "Start of List"], ["next", "End of List"]])) {
    const song = view?.[which];
    buttons[which].disabled = !online || resting || !song;
    const name = buttons[which].querySelector("strong");
    if (name) name.textContent = song?.name ?? (view?.ready ? end : "–");
  }
}

/** Draws again when something is over that no news will tell of. @param {number} ms */
const renderIn = (ms) => setTimeout(render, ms + 20);

/** @param {View} news */
function hear(news) {
  const changed = view && news.current !== view.current;
  view = news;
  contact = true;
  searching = false;
  ahead = Math.max(ahead, news.clock - performance.now());
  if (waiting && news.current === waiting.slot) {
    waiting = undefined;
    problem = "";
    greenUntil = performance.now() + GREEN_MS;
    renderIn(GREEN_MS);
  }
  if (changed) {
    problem = "";
    restUntil = performance.now() + REST_MS;
    renderIn(REST_MS);
  }
  render();
}

/** @param {boolean} asking */
function lose(asking) {
  contact = false;
  searching = asking;
  ahead = -Infinity;
  render();
}

async function listen() {
  const mine = ++round;
  while (mine === round) {
    const asked = hurry;
    try {
      const { status, text } = await call(`/state?seen=${contact && view ? view.version : ""}`, NO_CONTACT_MS);
      if (mine !== round) return;
      if (status === 403) return askForCode(true);
      if (status !== 200) throw new Error(String(status));
      hear(JSON.parse(text));
    } catch {
      if (mine !== round) return;
      // Woken up: ask again at once.
      if (asked !== hurry) continue;
      lose(false);
      await wait(300);
    }
  }
}

/** @type {Record<string, string>} */
const REFUSED = {
  offline: "Nothing was loaded. The laptop has no contact with the mixer.",
  late: "That took too long, so nothing was loaded. Press again.",
  moved: "The song changed in the meantime. Nothing was loaded.",
};

/** Asks for the song on this button, once. @param {"previous" | "next"} which */
async function press(which) {
  const song = view?.[which];
  if (!view || !song || buttons[which].disabled) return;
  const asked = (waiting = song);
  problem = "";
  render();
  /** @param {string} why */
  const giveUp = (why) => {
    if (waiting !== asked) return;
    waiting = undefined;
    problem = why;
    render();
  };
  setTimeout(() => giveUp(`The mixer did not confirm “${song.name}”.`), CONFIRM_MS);
  const body = JSON.stringify({ slot: song.slot, from: view.current, at: Math.max(0, Math.floor(performance.now() + ahead)) });
  try {
    const { status, text } = await call("/load", PRESS_MS, { method: "POST", body });
    if (status === 409) giveUp(REFUSED[JSON.parse(text)] ?? "Nothing was loaded. Press again.");
  } catch {
    // It may have arrived all the same. The mixer's answer decides, or the time that it has for one.
  }
}

/** @param {boolean} wrong */
function askForCode(wrong) {
  round += 1;
  remote.hidden = true;
  ask.hidden = false;
  if (wrong && codeInAddress()) el("ask-why").textContent = "This code is no longer valid. Scan the new one on the laptop, or type it here.";
}

function start() {
  if (!codeInAddress()) return askForCode(false);
  ask.hidden = true;
  remote.hidden = false;
  view = undefined;
  lose(true);
  void listen();
}

buttons.previous.addEventListener("click", () => void press("previous"));
buttons.next.addEventListener("click", () => void press("next"));
ask.addEventListener("submit", (event) => {
  event.preventDefault();
  const typed = /** @type {HTMLInputElement} */ (el("code")).value.replace(/[^a-z0-9]/gi, "");
  if (!typed) return;
  if (typed.toUpperCase() === codeInAddress()) start();
  else location.hash = typed;
});
window.addEventListener("hashchange", start);

/** While the phone was locked, another song may have been loaded. Nothing can be pressed until that is known. */
function wake() {
  lose(true);
  const old = hurry;
  hurry = new AbortController();
  old.abort();
}
document.addEventListener("visibilitychange", wake);
window.addEventListener("pageshow", (event) => event.persisted && wake());
window.addEventListener("online", wake);

start();
