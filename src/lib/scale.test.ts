import { expect, test } from "vitest";
import { dbToFader, faderToDb, formatDb, meterLength, nudge, parseDb, parseUnit, scales, type Scale } from "./scale";

test("fader law matches the mixer at known points", () => {
  const points = [[1, 10], [0.75, 0], [0.5, -10], [0.25, -30], [0.0625, -60], [0, -90]] as const;
  for (const [position, db] of points) {
    expect(faderToDb(position)).toBeCloseTo(db);
    expect(dbToFader(db)).toBeCloseTo(position);
  }
});

test("fader law is reversible everywhere", () => {
  for (let i = 0; i <= 1023; i++) expect(dbToFader(faderToDb(i / 1023))).toBeCloseTo(i / 1023, 6);
});

test("levels read the way an engineer writes them", () => {
  expect(formatDb(-90)).toBe("-∞");
  expect(formatDb(-0.01)).toBe("0.0");
  expect(formatDb(3)).toBe("+3.0");
  expect(formatDb(-10.5)).toBe("-10.5");
  expect(formatDb(-60)).toBe("-60.0");
  expect(formatDb(-72.4)).toBe("-72");
});

test("typed levels are understood or refused", () => {
  expect(parseDb("-6")).toBe(-6);
  expect(parseDb(" +3 dB ")).toBe(3);
  expect(parseDb("-7,5")).toBe(-7.5);
  expect(parseDb("off")).toBe(-90);
  expect(parseDb("40")).toBe(10);
  for (const bad of ["", "loud", "1e9", "--3", "-", "1,2,3"]) expect(parseDb(bad)).toBeUndefined();
});

test("every scale converts both ways", () => {
  for (const [name, scale] of Object.entries(scales)) {
    if (name === "level") continue; // Rounds to silence below -60 dB on purpose.
    for (const position of [0, 0.3, 0.5, 1]) {
      expect(scale.toPosition(scale.toUnit(position)), name).toBeCloseTo(position, 6);
    }
  }
  expect(scales.eqFrequency.toUnit(1)).toBeCloseTo(20000);
  expect(scales.eqQ.toUnit(0)).toBeCloseTo(10);
});

test("meters cover -60 to 0 dBFS", () => {
  expect(meterLength(0)).toBe(1);
  expect(meterLength(-30 * 256)).toBeCloseTo(0.5);
  expect(meterLength(-128 * 256)).toBe(0);
});

const stepped = (db: number, direction: 1 | -1, fine = false) =>
  faderToDb(nudge(scales.level, dbToFader(db), direction, fine));

test("levels step to multiples of 1.5 dB", () => {
  expect(stepped(0, 1)).toBeCloseTo(1.5);
  expect(stepped(0, -1)).toBeCloseTo(-1.5);
  // Off the grid: go to the next multiple, not 1.5 further.
  expect(stepped(-4.2, 1)).toBeCloseTo(-3);
  expect(stepped(-4.2, -1)).toBeCloseTo(-4.5);
  // The mixer's rounding must not cause a tiny step or a skipped one.
  expect(stepped(-8.97, 1)).toBeCloseTo(-7.5);
  expect(stepped(-9.03, -1)).toBeCloseTo(-10.5);
  expect(stepped(0, 1, true)).toBeCloseTo(0.5);
});

test("levels step cleanly at both ends", () => {
  expect(stepped(9, 1)).toBeCloseTo(10);
  expect(stepped(10, -1)).toBeCloseTo(9);
  expect(nudge(scales.level, dbToFader(-60), -1)).toBe(0);
  expect(nudge(scales.level, 0, -1)).toBe(0);
  expect(stepped(-90, 1)).toBeCloseTo(-60);
});

test("gains step in 1.5 dB too", () => {
  const up = nudge(scales.micGain, scales.micGain.toPosition(12), 1);
  expect(scales.micGain.toUnit(up)).toBeCloseTo(13.5);
  const down = nudge(scales.eqGain, 0.5, -1);
  expect(scales.eqGain.toUnit(down)).toBeCloseTo(-1.5);
});

test("typed values are read in the control's own unit", () => {
  const at = (scale: Scale, text: string) => {
    const position = parseUnit(scale, text);
    return position === undefined ? undefined : scale.format(scale.toUnit(position));
  };
  expect(at(scales.eqFrequency, "2k5")).toBe("2.50 kHz");
  expect(at(scales.eqFrequency, "2.5 kHz")).toBe("2.50 kHz");
  expect(at(scales.eqFrequency, "6")).toBe("6.00 kHz");
  expect(at(scales.eqFrequency, "440")).toBe("440 Hz");
  expect(at(scales.release, "1.5 s")).toBe("1.50 s");
  expect(at(scales.micGain, "-7,5")).toBe("-7.5 dB");
  expect(at(scales.micGain, "99")).toBe("+60.0 dB");
  expect(at(scales.level, "off")).toBe("-∞");
  expect(at(scales.eqQ, "2")).toBe("2.0");
  expect(at(scales.percent, "40%")).toBe("40%");
  for (const nonsense of ["", "loud", "1.2.3", "--4", "k"]) expect(at(scales.micGain, nonsense)).toBeUndefined();
});
