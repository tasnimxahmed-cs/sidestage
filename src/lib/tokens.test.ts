import { expect, test } from "vitest";
import phone from "../../crates/phone-remote/page/index.html?raw";
import shell from "../../src-tauri/tauri.conf.json";
import css from "../styles/tokens.css?raw";

const read = (block: string) => Object.fromEntries([...block.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6});/g)].map((m) => [m[1]!, m[2]!]));
const [darkBlock, lightBlock] = css.split(':root[data-theme="light"]');
const dark = read(darkBlock!);
const light = { ...dark, ...read(lightBlock!) };

function brightness(color: string) {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const part = parseInt(color.slice(at, at + 2), 16) / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}

function contrast(a: string, b: string) {
  const [high, low] = [brightness(a), brightness(b)].sort((x, y) => y - x);
  return (high! + 0.05) / (low! + 0.05);
}

/** Text, and what it is on. 4.5 to 1 is the accepted minimum for small text. */
const WORDS: [string, string][] = [
  ...["floor", "surface", "raised", "well"].flatMap((on): [string, string][] => [["text", on], ["text-quiet", on]]),
  ["accent", "floor"],
  ["accent", "accent-dim"],
  ["text", "accent-dim"],
  ["mute", "surface"],
  ["on-accent", "accent"],
  ["on-mute", "mute"],
  ["on-solo", "solo"],
  ["file", "file-dim"],
  ...[1, 2, 3, 4, 5, 6, 7].map((label): [string, string] => ["on-label", `label-${label}`]),
  ["text", "label-0"],
];
/** Shapes that carry a meaning need 3 to 1. */
const SHAPES: [string, string][] = [
  ["accent", "well"],
  ["accent", "raised"],
  ["signal", "well"],
  ["signal-hot", "well"],
  ["reduction", "well"],
  ["handle-line", "handle"],
];

test.each([["dark", dark], ["light", light]] as const)("everything can be read in the %s theme", (_, colors) => {
  const poor = [...WORDS.map((pair) => [...pair, 4.5] as const), ...SHAPES.map((pair) => [...pair, 3] as const)]
    .map(([a, b, least]) => ({ pair: `${a} on ${b}`, contrast: contrast(colors[a]!, colors[b]!), least }))
    .filter((found) => !(found.contrast >= found.least));
  expect(poor).toEqual([]);
});

test("a control never looks like sound", () => {
  // Both are green, so they have to differ in how bright they are.
  for (const colors of [dark, light]) expect(contrast(colors["accent"]!, colors["signal"]!)).toBeGreaterThan(1.7);
});

test("the window and the phone start in the color of the app", () => {
  expect(shell.app.windows[0]!.backgroundColor).toBe(dark["floor"]);
  expect(phone).toContain(`name="theme-color" content="${dark["floor"]}"`);
});
