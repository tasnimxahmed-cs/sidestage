import { expect, test } from "vitest";
import { response, type Band } from "./eq";

const at = (band: Partial<Band>, hz: number) =>
  response([{ type: 2, frequency: 1000, gain: 0, q: 1, ...band }], [hz])[0]!;

test("a flat band changes nothing", () => {
  for (const type of [1, 2, 3, 4]) for (const hz of [20, 1000, 20000]) expect(at({ type }, hz)).toBeCloseTo(0, 4);
});

test("a bell reaches its gain at its center and fades away", () => {
  expect(at({ gain: 6 }, 1000)).toBeCloseTo(6, 3);
  expect(at({ gain: -12 }, 1000)).toBeCloseTo(-12, 3);
  expect(Math.abs(at({ gain: 6, q: 4 }, 50))).toBeLessThan(0.1);
});

test("shelves lift the correct side", () => {
  expect(at({ type: 1, gain: 6 }, 20)).toBeCloseTo(6, 1);
  expect(at({ type: 1, gain: 6 }, 18000)).toBeCloseTo(0, 1);
  expect(at({ type: 4, gain: 6 }, 20)).toBeCloseTo(0, 1);
  expect(at({ type: 4, gain: 6 }, 18000)).toBeCloseTo(6, 1);
});

test("cuts remove the correct side", () => {
  expect(at({ type: 0 }, 100)).toBeLessThan(-35);
  expect(at({ type: 0 }, 10000)).toBeCloseTo(0, 1);
  expect(at({ type: 5 }, 10000)).toBeLessThan(-35);
});
