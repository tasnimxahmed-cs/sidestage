import { expect, test } from "vitest";
import { time, verdict } from "./health";

const GOOD = { usual: 4, slowest: 30, lost: 0, levelGap: 60, reading: 1100 };

test("a connection is only good if nothing lags or gets lost", () => {
  expect(verdict(GOOD)).toBe("good");
  expect(verdict({ ...GOOD, levelGap: 400 })).toBe("uneven");
  expect(verdict({ ...GOOD, lost: 5 })).toBe("uneven");
  expect(verdict({ ...GOOD, usual: 200 })).toBe("poor");
  expect(verdict({ ...GOOD, usual: null, slowest: null, lost: 100 })).toBe("poor");
});

test("times read naturally", () => {
  expect([time(4), time(1140), time(null)]).toEqual(["4 ms", "1.1 s", "–"]);
});
