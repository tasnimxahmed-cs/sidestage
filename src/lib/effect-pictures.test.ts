import { expect, test } from "vitest";
import { delayParts, echoes, fitLength, fraction, octaveParts, reverbParts, ringing } from "./effect-pictures";
import { EFFECTS, controlsOf, type Control } from "./effects";

const controls = (code: string) => controlsOf(EFFECTS.find((effect) => effect.code === code)!, 1);

/** Every setting has to be somewhere, and only once. */
function covers(parts: Record<string, Control | Control[]>, all: Control[]) {
  const found = Object.values(parts).flat().map((control) => control.address);
  expect(found.toSorted()).toEqual(all.map((control) => control.address).toSorted());
}

test("the drawn panels leave no setting out", () => {
  covers(reverbParts(controls("HALL")), controls("HALL"));
  covers(reverbParts(controls("ROOM")), controls("ROOM"));
  covers(delayParts(controls("DLY")), controls("DLY"));
  for (const side of ["A", "B"]) {
    const own = controls("SUB").filter((control) => control.side === side);
    covers(octaveParts(own), own);
  }
  expect(() => reverbParts(controls("SUB"))).toThrow();
});

const base = { ms: 200, leftFactor: 1, rightFactor: 1.5, offset: 0, left: 0.5, right: 0.25, crossed: false };

test("echoes repeat on their own side", () => {
  const left = echoes(base, 700).filter((echo) => echo.side === "Left");
  expect(left.map((echo) => [echo.ms, echo.level])).toEqual([[200, 1], [400, 0.5], [600, 0.25]]);
  const right = echoes(base, 700).filter((echo) => echo.side === "Right");
  expect(right.map((echo) => [echo.ms, echo.level])).toEqual([[300, 1], [600, 0.25]]);
});

test("crossed echoes change sides, and keep the level of the side they left", () => {
  const second = echoes({ ...base, crossed: true }, 700).filter((echo) => echo.turn === 2);
  expect(second).toEqual([
    { side: "Right", ms: 500, level: 0.5, turn: 2, from: "Left" },
    { side: "Left", ms: 500, level: 0.25, turn: 2, from: "Right" },
  ]);
});

test("an offset holds back one side, and full feedback still ends", () => {
  expect(echoes({ ...base, offset: 20 }, 330).find((echo) => echo.side === "Right")!.ms).toBe(320);
  expect(echoes({ ...base, offset: -20 }, 330).find((echo) => echo.side === "Left")!.ms).toBe(220);
  expect(echoes({ ...base, ms: 1, left: 1, right: 1 }, 40000).length).toBeLessThanOrEqual(120);
});

test("small things the pictures need", () => {
  expect(["1/4", "3/8", "1", "4/3", "3"].map(fraction)).toEqual([0.25, 0.375, 1, 4 / 3, 3]);
  expect([50, 1000, 1577, 29200].map(fitLength)).toEqual([100, 2000, 2000, 40000]);
  expect(ringing(20, 2, 5000)).toBeCloseTo(2, 1);
  expect(ringing(1000, 2, 20000)).toBeCloseTo(1, 1);
  expect(ringing(5000, 1, 5000)).toBeCloseTo(0.71, 2);
});
