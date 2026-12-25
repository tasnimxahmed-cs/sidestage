import { expect, test } from "vitest";
import demo from "./demo-state.json";
import { allStrips, canSend, colorOf, layers, lineIn, nameOf, sendLevel, sendTargets } from "./strips";
import { paginate } from "./pages";

test("every address a strip uses exists on the mixer", () => {
  // The fixture is generated from the Rust registry, so this ties the two together.
  const known = new Set(Object.keys(demo));
  for (const strip of allStrips) {
    const used = [strip.fader, strip.on, strip.solo, strip.pan, nameOf(strip), colorOf(strip)];
    if (canSend(strip)) used.push(...sendTargets.map((t) => sendLevel(strip, t.send)));
    for (let band = 1; band <= strip.eqBands; band++) used.push(`${strip.base}/eq/${band}/f`);
    for (const address of used) if (address) expect(known, address).toContain(address);
  }
});

test("17/18 is an input and a return, and still one strip", () => {
  const shown = (id: string) => layers.find((layer) => layer.id === id)!.strips;
  expect(shown("inputs").at(-1)).toBe(lineIn);
  expect(shown("returns")[0]).toBe(lineIn);
  expect(allStrips.filter((strip) => strip.id === lineIn.id)).toHaveLength(1);
});

test("meters and solos are never shared by two strips", () => {
  const meters = allStrips.flatMap((strip) => strip.meters);
  const solos = allStrips.map((strip) => strip.solo);
  expect(new Set(meters).size).toBe(meters.length);
  expect(new Set(solos).size).toBe(solos.length);
});

test("strips split into even pages and none go missing", () => {
  const strips = Array.from({ length: 16 }, (_, i) => i);
  expect(paginate(strips, 16).map((p) => p.length)).toEqual([16]);
  expect(paginate(strips, 12).map((p) => p.length)).toEqual([8, 8]);
  for (let fits = 0; fits < 20; fits++) {
    const pages = paginate(strips, fits);
    expect(pages.flat()).toEqual(strips);
    expect(Math.max(...pages.map((p) => p.length))).toBeLessThanOrEqual(Math.max(1, fits));
  }
});
