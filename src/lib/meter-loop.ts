import type { MixerStore } from "./store";
import { meterLength } from "./scale";

/**
 * Animates every meter from one loop, writing only transforms so the browser can
 * move them without redoing layout. React is not involved after setup.
 */

const FALL_PER_SECOND = 0.45;
const PEAK_HOLD_MS = 1200;
const TEXT_EVERY_MS = 120;
const REDUCTION_RANGE = 24;

interface Bar {
  packet: number;
  index: number;
  /** Covers the unlit part of the meter. */
  cover: HTMLElement;
  peak?: HTMLElement;
  /** Gain reduction grows from the top, or from the left if `sideways`. */
  reduction: boolean;
  sideways?: boolean;
  /** The reduction in dB that fills the bar. */
  range?: number;
  /** Shows the reduction in dB. */
  text?: HTMLElement;
  textTime?: number;
  shown: number;
  peakAt: number;
  peakTime: number;
}

const bars = new Set<Bar>();
const latest = new Map<number, number[]>();
let running = false;
let last = 0;

function draw(now: number) {
  const step = Math.min(0.1, (now - last) / 1000) * FALL_PER_SECOND;
  last = now;
  let moving = false;
  for (const bar of bars) {
    const raw = latest.get(bar.packet)?.[bar.index];
    const target =
      raw === undefined ? 0 : bar.reduction ? Math.min(1, -raw / 256 / (bar.range ?? REDUCTION_RANGE)) : meterLength(raw);
    const next = Math.max(target, bar.shown - step);
    if (next !== bar.shown) {
      bar.shown = next;
      const scale = bar.reduction ? next : 1 - next;
      bar.cover.style.transform = bar.sideways ? `scaleX(${scale})` : `scaleY(${scale})`;
      moving = true;
    }
    if (bar.text) {
      const text = `${(next * (bar.range ?? REDUCTION_RANGE)).toFixed(1)} dB`;
      if (bar.text.textContent !== text) {
        moving = true;
        // Faster than this, nobody can read it.
        if (now - (bar.textTime ?? 0) > TEXT_EVERY_MS) {
          bar.text.textContent = text;
          bar.textTime = now;
        }
      }
    }
    if (bar.peak) {
      if (next >= bar.peakAt || now - bar.peakTime > PEAK_HOLD_MS) {
        bar.peakAt = next;
        bar.peakTime = now;
        bar.peak.style.transform = `translateY(${(1 - next) * 100}%)`;
        bar.peak.dataset.clip = next > 0.985 ? "true" : "false";
      }
      moving ||= bar.peakAt > 0;
    }
  }
  running = moving;
  if (moving) requestAnimationFrame(draw);
}

function wake() {
  if (running) return;
  running = true;
  last = performance.now();
  requestAnimationFrame(draw);
}

export function attachBar(
  desk: MixerStore,
  options: Omit<Bar, "shown" | "peakAt" | "peakTime" | "textTime">,
) {
  const bar: Bar = { ...options, shown: 0, peakAt: 0, peakTime: 0 };
  bars.add(bar);
  const stop = desk.onMeters(options.packet, (values) => {
    latest.set(options.packet, values);
    wake();
  });
  return () => {
    bars.delete(bar);
    stop();
  };
}

export const clearMeters = () => {
  latest.clear();
  wake();
};
