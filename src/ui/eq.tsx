import { useCallback, useRef, useSyncExternalStore, type PointerEvent } from "react";
import { curvePath, type Band } from "../lib/eq";
import { clamp, formatHz, scales } from "../lib/scale";
import { useDesk, useNumber } from "../lib/store";
import type { Strip } from "../lib/strips";
import { useEditable } from "./controls";

/** Reads all of a strip's EQ as one string, so a change redraws the curve once. */
function useBands(strip: Strip): Band[] {
  const store = useDesk();
  const addresses = Array.from({ length: strip.eqBands }, (_, i) =>
    ["type", "f", "g", "q"].map((leaf) => `${strip.base}/eq/${i + 1}/${leaf}`),
  );
  const subscribe = useCallback(
    (listener: () => void) => {
      const stops = addresses.flat().map((address) => store.subscribe(address, listener));
      return () => stops.forEach((stop) => stop());
    },
    // The addresses follow from the strip.
    [store, strip.id],
  );
  const key = useSyncExternalStore(subscribe, () =>
    addresses.map((band) => band.map((address) => store.get(address) ?? "").join()).join(";"),
  );
  if (!key) return [];
  return key
    .split(";")
    .map((band) => band.split(","))
    .filter((band) => band.every((value) => value !== ""))
    .map(([type, f, g, q]) => ({
      type: Number(type),
      frequency: scales.eqFrequency.toUnit(Number(f)),
      gain: scales.eqGain.toUnit(Number(g)),
      q: scales.eqQ.toUnit(Number(q)),
    }));
}

export function EqThumbnail({ strip }: { strip: Strip }) {
  const bands = useBands(strip);
  const on = useNumber(`${strip.base}/eq/on`) === 1;
  return (
    <svg className="eq-thumbnail" data-on={on} viewBox="0 0 100 36" preserveAspectRatio="none" aria-hidden="true">
      {bands.length > 0 && <path d={curvePath(bands, 100, 36, 40)} />}
    </svg>
  );
}

const WIDTH = 1000;
const HEIGHT = 360;
const GRID_HZ = [50, 100, 200, 500, 1000, 2000, 5000, 10000];
const GRID_DB = [12, 6, 0, -6, -12];

const xOf = (hz: number) => scales.eqFrequency.toPosition(hz);
const yOf = (db: number) => 0.5 - db / 36;

export function EqGraph({
  strip,
  selected,
  onSelect,
}: {
  strip: Strip;
  selected: number;
  onSelect(band: number): void;
}) {
  const desk = useDesk();
  const bands = useBands(strip);
  const on = useNumber(`${strip.base}/eq/on`) === 1;
  const editable = useEditable();
  const area = useRef<HTMLDivElement>(null);
  const dragging = useRef<{ x: number; y: number; grip: number } | undefined>(undefined);
  const curve = curvePath(bands, WIDTH, HEIGHT);

  const move = (event: PointerEvent, index: number) => {
    const box = area.current?.getBoundingClientRect();
    const band = bands[index];
    const base = `${strip.base}/eq/${index + 1}`;
    if (!editable || dragging.current?.grip !== desk.grip || !desk.isFresh(`${base}/f`)) dragging.current = undefined;
    if (!dragging.current || !box || !band) return;
    const x = (event.clientX - box.left) / box.width - dragging.current.x;
    const y = (event.clientY - box.top) / box.height - dragging.current.y;
    desk.set(`${base}/f`, clamp(x, 0, 1));
    // Cuts have no gain to move.
    if (band.type !== 0 && band.type !== 5) {
      desk.set(`${base}/g`, scales.eqGain.toPosition((0.5 - y) * 36));
    }
  };

  return (
    <div className="eq-graph" data-on={on} ref={area}>
      <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
        {GRID_HZ.map((hz) => (
          <line key={hz} x1={xOf(hz) * WIDTH} x2={xOf(hz) * WIDTH} y1={0} y2={HEIGHT} />
        ))}
        {GRID_DB.map((db) => (
          <line key={db} className={db === 0 ? "zero" : ""} x1={0} x2={WIDTH} y1={yOf(db) * HEIGHT} y2={yOf(db) * HEIGHT} />
        ))}
        {bands.length > 0 && (
          <>
            <path className="eq-fill" d={`${curve}L${WIDTH} ${HEIGHT / 2}L0 ${HEIGHT / 2}Z`} />
            <path className="eq-line" d={curve} />
          </>
        )}
      </svg>
      {[100, 1000, 10000].map((hz) => (
        <span key={hz} className="eq-hz" style={{ left: `${xOf(hz) * 100}%` }}>
          {hz >= 1000 ? `${hz / 1000} kHz` : `${hz} Hz`}
        </span>
      ))}
      {[12, -12].map((db) => (
        <span key={db} className="eq-db" style={{ top: `${yOf(db) * 100}%` }}>
          {db > 0 ? `+${db}` : db} dB
        </span>
      ))}
      {bands.map((band, i) => {
        const isCut = band.type === 0 || band.type === 5;
        return (
          <button
            key={i}
            className="eq-point"
            aria-pressed={selected === i}
            aria-label={`Band ${i + 1}, ${formatHz(band.frequency)}, ${band.gain.toFixed(1)} dB`}
            style={{ left: `${xOf(band.frequency) * 100}%`, top: `${yOf(isCut ? 0 : band.gain) * 100}%` }}
            onClick={() => onSelect(i)}
            onDoubleClick={() => editable && !isCut && desk.set(`${strip.base}/eq/${i + 1}/g`, 0.5)}
            onPointerDown={(event) => {
              const box = area.current?.getBoundingClientRect();
              if (!box) return;
              event.currentTarget.setPointerCapture(event.pointerId);
              onSelect(i);
              dragging.current = {
                x: (event.clientX - box.left) / box.width - xOf(band.frequency),
                y: (event.clientY - box.top) / box.height - yOf(isCut ? 0 : band.gain),
                grip: desk.grip,
              };
            }}
            onPointerMove={(event) => move(event, i)}
            onLostPointerCapture={() => void (dragging.current = undefined)}
          >
            {i + 1}
          </button>
        );
      })}
    </div>
  );
}
