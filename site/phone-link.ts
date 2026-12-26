import page from "../crates/phone-remote/page/index.html?raw";
import { deskIn } from "./desk";

document.body.replaceChildren(...new DOMParser().parseFromString(page, "text/html").body.childNodes);

/** The laptop answers at least once a second. */
const ANSWER_MS = 1000;
/** About as long as a press takes over Wi-Fi. */
const TRAVEL_MS = 120;

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));

async function laptop(path: string, options?: RequestInit): Promise<Response> {
  const desk = deskIn(window.parent.document.querySelector<HTMLIFrameElement>("#desk"));
  if (!desk) throw new Error("The laptop is not there yet.");
  if (path.startsWith("/state")) {
    await desk.news(Number(new URLSearchParams(path.split("?")[1]).get("seen")), ANSWER_MS);
    return Response.json(desk.view());
  }
  await wait(TRAVEL_MS);
  const { slot, from } = JSON.parse(String(options?.body)) as { slot: number; from: number | null };
  const refusal = desk.load(slot, from);
  return refusal ? Response.json(refusal, { status: 409 }) : new Response(null, { status: 202 });
}

/** Stands in for the network between phone and laptop. */
window.fetch = (path, options) =>
  Promise.race([
    laptop(String(path), options),
    new Promise<never>((_, stop) => options?.signal?.addEventListener("abort", () => stop(new Error("Stopped")))),
  ]);
