import type { Health } from "./types";

export type Verdict = "good" | "uneven" | "poor";

/** Levels come every 50 ms, and people notice a delay from about 100 ms. */
export function verdict({ usual, slowest, lost, levelGap }: Health): Verdict {
  if (usual === null || usual > 150 || lost >= 15 || (levelGap ?? 0) > 700) return "poor";
  if (usual > 50 || (slowest ?? 0) > 250 || lost > 0 || (levelGap ?? 0) > 250) return "uneven";
  return "good";
}

export const VERDICTS: Record<Verdict, { title: string; text: string }> = {
  good: { title: "Good", text: "Answers come quickly. If something still feels slow, it is not the network." },
  uneven: { title: "Uneven", text: "Levels can lag or jump now and then. Faders still arrive." },
  poor: {
    title: "Poor",
    text: "Levels and loading will lag. Move closer, use a cable, or use a router of your own instead of the mixer’s access point.",
  },
};

export const time = (ms: number | null) => (ms === null ? "–" : ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`);
