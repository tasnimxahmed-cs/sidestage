import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import type { FileInfo, MixerEvent, MixerInfo, Transport } from "./types";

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
  unmuteOnClose: (addresses) => invoke("unmute_on_close", { addresses }),
  files: {
    open: async (kind) => (await invoke<FileInfo | null>("open_file", { kind })) ?? undefined,
    capture: (channel) => invoke("capture_file", { channel }),
    save: async (ask) => (await invoke<FileInfo | null>("save_file", { ask })) ?? undefined,
    close: () => invoke("close_file"),
    values: () => invoke("file_values"),
    set: (address, value) => invoke("set_file_param", { address, value }),
    compare: (channel) => invoke("compare_file", { channel }),
    check: (channel, addresses) => invoke("check_file", { channel, addresses }),
    send: (channel, addresses) => invoke("send_file", { channel, addresses }),
    stop: () => invoke("stop_sending"),
  },
};

/** The browser version exists for design work. It is left out of the real app. */
export async function loadTransport(): Promise<Transport> {
  if (isTauri()) return desktop;
  if (import.meta.env.DEV || import.meta.env.MODE === "preview") {
    return (await import("./browser-demo")).browserDemo();
  }
  throw new Error("Open Sidestage as a desktop app.");
}
