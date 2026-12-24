import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import type { MixerEvent, MixerInfo, Transport } from "./types";

function channelFor(onEvent: (event: MixerEvent) => void) {
  const channel = new Channel<MixerEvent>();
  channel.onmessage = onEvent;
  return channel;
}

const desktop: Transport = {
  discover: () => invoke<MixerInfo[]>("discover"),
  connect: (ip, onEvent) => invoke("connect", { ip, events: channelFor(onEvent) }),
  connectDemo: (onEvent) => invoke("connect_demo", { events: channelFor(onEvent) }),
  disconnect: () => invoke("disconnect"),
  set: (address, value) => invoke("set_param", { address, value }),
};

/** The browser version exists for design work. It is left out of the real app. */
export async function loadTransport(): Promise<Transport> {
  if (isTauri()) return desktop;
  if (import.meta.env.DEV || import.meta.env.MODE === "preview") {
    return (await import("./browser-demo")).browserDemo();
  }
  throw new Error("Open Sidestage as a desktop app.");
}
