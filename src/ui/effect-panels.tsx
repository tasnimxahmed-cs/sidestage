import { useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { delayParts, echoes, fitLength, fraction, octaveParts, reverbParts, ringing } from "../lib/effect-pictures";
import { positionOf, scaleOf, type Control } from "../lib/effects";
import { response } from "../lib/eq";
import { clamp, nudge, scales, snap } from "../lib/scale";
import { useDesk, useKnown, useNumber } from "../lib/store";
import { Readout, Toggle, Typed, useEditable } from "./controls";
import { useSlide } from "./drag";
import { Settings, Tap } from "./effect";

/** Panels for the effects used in every show: the sound as a picture whose parts can be dragged. */

/* ---- What the pictures are made of ------------------------------------------ */

function useSetting(control: Control) {
  const desk = useDesk();
  const { address } = control;
  const position = clamp(useNumber(address), 0, 1);
  const known = useKnown(address);
  const editable = useEditable(address);
  const spec = control.number!;
  const scale = scaleOf(spec);
  return {
    control,
    scale,
    position,
    known,
    editable,
    unit: scale.toUnit(position),
    move: (next: number) => desk.set(address, snap(scale, clamp(next, 0, 1))),
    set: (unit: number) => desk.set(address, positionOf(spec, clamp(unit, spec.min, spec.max))),
    reset: () => desk.set(address, positionOf(spec, control.start)),
  };
}
type Setting = ReturnType<typeof useSetting>;

/** Called with how far the pointer went, in parts of the picture's width and height. */
type Move = (right: number, down: number) => void;

/**
 * A point on a picture. Dragging is relative, so touching it changes nothing. Shift is finer,
 * a double-click goes back to the usual value, and the arrow keys work.
 */
function Point({ x, y, left, top, name, grab, onRelease }: {
  /** What moving it sideways or up and down changes. */
  x?: Setting;
  y?: Setting;
  /** Where it is, 0 to 1. */
  left: number;
  top: number;
  name: string;
  grab(): Move;
  onRelease?(): void;
}) {
  const drag = useRef<{ x: number; y: number; right: number; down: number; move: Move; grip: number } | undefined>(undefined);
  const desk = useDesk();
  const settings = [x, y].filter((setting) => setting !== undefined);
  if (settings.some((setting) => !setting.known)) return null;
  const disabled = settings.some((setting) => !setting.editable);
  const release = () => {
    if (!drag.current) return;
    drag.current = undefined;
    onRelease?.();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const sideways = event.key === "ArrowLeft" || event.key === "ArrowRight";
    const upright = event.key === "ArrowUp" || event.key === "ArrowDown";
    if (!sideways && !upright) return;
    // With one setting, all four keys change it.
    const setting = (sideways ? x : y) ?? x ?? y;
    if (!setting) return;
    event.preventDefault();
    const direction = event.key === "ArrowRight" || event.key === "ArrowUp" ? 1 : -1;
    setting.move(nudge(setting.scale, setting.position, direction, event.shiftKey));
  };
  return (
    <button
      className="pic-point"
      data-axis={x && y ? "both" : x ? "x" : "y"}
      data-far={left > 0.75}
      disabled={disabled}
      style={{ left: `${clamp(left, 0, 1) * 100}%`, top: `${clamp(top, 0, 1) * 100}%` }}
      aria-label={settings.map((s) => `${s.control.label} ${s.scale.format(s.unit)}`).join(", ")}
      onKeyDown={onKeyDown}
      onDoubleClick={() => settings.forEach((setting) => setting.reset())}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { x: event.clientX, y: event.clientY, right: 0, down: 0, move: grab(), grip: desk.grip };
      }}
      onPointerMove={(event: PointerEvent<HTMLElement>) => {
        const box = event.currentTarget.parentElement?.getBoundingClientRect();
        if (disabled || drag.current?.grip !== desk.grip) release();
        const now = drag.current;
        if (!now || !box?.width || !box.height || (event.clientX === now.x && event.clientY === now.y)) return;
        const fine = event.shiftKey ? 0.2 : 1;
        now.right += ((event.clientX - now.x) / box.width) * fine;
        now.down += ((event.clientY - now.y) / box.height) * fine;
        [now.x, now.y] = [event.clientX, event.clientY];
        now.move(now.right, now.down);
      }}
      onPointerUp={release}
      onPointerCancel={release}
      onLostPointerCapture={release}
    >
      <span>{name}</span>
    </button>
  );
}

function Fact({ control, label = control.label }: { control: Control; label?: string }) {
  return (
    <div className="fact">
      <span className="param-label">{label}</span>
      <Readout address={control.address} label={label} scale={scaleOf(control.number!)} />
    </div>
  );
}

function Panel({ title, wide, tools, picture, children }: {
  title: string;
  wide?: boolean;
  tools?: ReactNode;
  picture: ReactNode;
  children?: ReactNode;
}) {
  return (
    <section className={`card pic-card ${wide ? "pic-wide" : ""}`}>
      <header>
        <h2>{title}</h2>
        {tools}
      </header>
      <div className="pic">{picture}</div>
      {children}
    </section>
  );
}

/** Draws in a square of 100 by 100 that is stretched to fit. */
const Drawing = ({ children }: { children: ReactNode }) => (
  <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
    {children}
  </svg>
);

const path = (points: [x: number, y: number][]) =>
  points.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(2)} ${y.toFixed(2)}`).join("");

const shortTime = (ms: number) => (ms >= 1000 ? `${ms / 1000} s` : `${ms} ms`);

function TimeLabels({ length }: { length: number }) {
  return [0.25, 0.5, 0.75].map((part) => (
    <span key={part} className="pic-label" style={{ left: `${part * 100}%`, bottom: 4 }}>
      {shortTime(part * length)}
    </span>
  ));
}

const TimeLines = () => [25, 50, 75].map((x) => <line key={x} x1={x} x2={x} y1={0} y2={100} />);

/** Keeps the scale still while something on it is being dragged. */
function useLength(ms: number) {
  const [held, setHeld] = useState<number>();
  const length = held ?? fitLength(ms);
  return { length, hold: () => setHeld(length), free: () => setHeld(undefined) };
}

const HZ_LABELS = [100, 1000, 10000];
const pitchAt = scales.eqFrequency;
const PITCHES = Array.from({ length: 81 }, (_, i) => i / 80);

const PitchLabels = () =>
  HZ_LABELS.map((hz) => (
    <span
      key={hz}
      className="pic-label"
      style={{
        left: `${pitchAt.toPosition(hz) * 100}%`,
        bottom: 4,
        transform: hz === 10000 ? "translateX(-100%)" : undefined,
      }}
    >
      {hz >= 1000 ? `${hz / 1000} kHz` : `${hz} Hz`}
    </span>
  ));

const PitchLines = () =>
  HZ_LABELS.map((hz) => {
    const x = pitchAt.toPosition(hz) * 100;
    return <line key={hz} x1={x} x2={x} y1={0} y2={100} />;
  });

const dragPitch = (setting: Setting) => () => {
  const from = pitchAt.toPosition(setting.unit);
  return (right: number) => setting.set(pitchAt.toUnit(clamp(from + right, 0, 1)));
};

/** Which pitches get through between a low cut and a high cut. */
function Cuts({ title, low, high }: { title: string; low: Control; high: Control }) {
  const [bottom, top] = [useSetting(low), useSetting(high)];
  const levels = response(
    [
      { type: 0, frequency: bottom.unit, gain: 0, q: 1 },
      { type: 5, frequency: top.unit, gain: 0, q: 1 },
    ],
    PITCHES.map(pitchAt.toUnit),
  );
  const yOf = (db: number) => 22 - db * 3;
  const curve = path(PITCHES.map((x, i) => [x * 100, clamp(yOf(levels[i]!), 0, 110)]));
  return (
    <Panel
      title={title}
      picture={
        <>
          <Drawing>
            <PitchLines />
            {bottom.known && top.known && (
              <>
                <path className="eq-fill" d={`${curve}L100 100L0 100Z`} />
                <path className="eq-line" d={curve} />
              </>
            )}
          </Drawing>
          <PitchLabels />
          {[bottom, top].map((cut) => (
            <Point
              key={cut.control.address}
              x={cut}
              left={pitchAt.toPosition(cut.unit)}
              top={yOf(-3) / 100}
              name={cut.control.label}
              grab={dragPitch(cut)}
            />
          ))}
        </>
      }
    >
      <div className="facts">
        <Fact control={low} />
        <Fact control={high} />
      </div>
    </Panel>
  );
}

/** What has no picture keeps its slider, one card per heading. */
function Rest({ controls }: { controls: Control[] }) {
  return [...new Set(controls.map((control) => control.section))].map((section) => (
    <section key={section} className="card">
      <header>
        <h2>{section || "More"}</h2>
      </header>
      <Settings controls={controls.filter((control) => control.section === section)} />
    </section>
  ));
}

/* ---- Hall and Room ------------------------------------------------------------ */

/** The part of the height that the level moves the reverb through. */
const LEVEL_FROM = 0.3;
const LEVEL_RANGE = 0.56;

function Tail({ preDelay, decay, level, size }: { preDelay: Control; decay: Control; level: Control; size: Control }) {
  const [pre, end, loud, space] = [useSetting(preDelay), useSetting(decay), useSetting(level), useSetting(size)];
  const decayMs = end.unit * 1000;
  const { length, hold, free } = useLength(pre.unit + decayMs);
  const known = pre.known && end.known && loud.known;
  const height = LEVEL_FROM + LEVEL_RANGE * loud.position;
  const start = pre.unit / length;
  const stop = (pre.unit + decayMs) / length;
  const heightAt = (part: number) => height * (1 - part) ** 2;
  const curve = path(
    PITCHES.map((part) => [(start + (stop - start) * part) * 100, (1 - heightAt(part)) * 100] as [number, number]),
  );
  // Sound takes about 3 ms per meter, so the walls of a bigger room answer further apart.
  const apart = Math.max((space.unit * 3) / decayMs, 0.02);
  const walls = Array.from({ length: Math.min(50, Math.floor(1 / apart)) }, (_, i) => i * apart);
  return (
    <Panel
      title="Tail"
      wide
      picture={
        <>
          <Drawing>
            <TimeLines />
            <line className="pic-voice" x1={0.4} x2={0.4} y1={14} y2={100} />
            {known && (
              <>
                <path className="eq-fill" d={`${curve}L${start * 100} 100Z`} />
                {walls.map((part) => {
                  const x = (start + (stop - start) * part) * 100;
                  return <line key={part} className="pic-wall" x1={x} x2={x} y1={(1 - heightAt(part)) * 100} y2={100} />;
                })}
                <path className="eq-line" d={curve} />
              </>
            )}
          </Drawing>
          <span className="pic-label" style={{ left: 4, top: 4 }}>
            Voice
          </span>
          <TimeLabels length={length} />
          <Point
            x={pre}
            y={loud}
            left={start}
            top={1 - height}
            name="Pre-Delay and Level"
            grab={() => {
              hold();
              const [ms, up] = [pre.unit, loud.position];
              return (right, down) => {
                pre.set(ms + right * length);
                loud.move(up - down / LEVEL_RANGE);
              };
            }}
            onRelease={free}
          />
          <Point
            x={end}
            left={stop}
            top={0.9}
            name="Decay"
            grab={() => {
              hold();
              const seconds = end.unit;
              return (right) => end.set(seconds + (right * length) / 1000);
            }}
            onRelease={free}
          />
        </>
      }
    >
      <div className="facts">
        <Fact control={preDelay} />
        <Fact control={decay} />
        <Fact control={level} />
      </div>
    </Panel>
  );
}

/** The room from above. Its corner sets the size. */
function RoomSize({ size }: { size: Control }) {
  const space = useSetting(size);
  const side = 0.16 + 0.76 * space.position;
  return (
    <Panel
      title="Size"
      picture={
        <>
          <Drawing>
            {space.known && (
              <>
                <rect className="pic-room" x={4} y={(0.96 - side) * 100} width={side * 100} height={side * 100} />
                {[0.35, 0.65].map((part) => (
                  <rect
                    key={part}
                    className="pic-ring"
                    x={4 + side * 50 * (1 - part)}
                    y={(0.96 - side / 2 - (side / 2) * part) * 100}
                    width={side * 100 * part}
                    height={side * 100 * part}
                    rx={side * 50 * part}
                  />
                ))}
              </>
            )}
          </Drawing>
          <Point
            x={space}
            left={0.04 + side}
            top={0.96 - side}
            name="Size"
            grab={() => {
              const from = space.position;
              return (right, down) => space.move(from + (right - down) / 2 / 0.76);
            }}
          />
        </>
      }
    >
      <div className="facts">
        <Fact control={size} />
      </div>
    </Panel>
  );
}

const BASS_AT = 0.13;

/** How long low, middle and high pitches ring. */
function Ringing({ decay, bass, damping }: { decay: Control; bass: Control; damping: Control }) {
  const [whole, low, high] = [useSetting(decay), useSetting(bass), useSetting(damping)];
  const most = Math.log(bass.number!.max);
  const yOf = (times: number) => 0.46 - (Math.log(times) / most) * 0.32;
  const at = (x: number) => yOf(ringing(pitchAt.toUnit(x), low.unit, high.unit));
  const curve = path(PITCHES.map((x) => [x * 100, clamp(at(x), 0, 1.1) * 100]));
  const corner = pitchAt.toPosition(high.unit);
  return (
    <Panel
      title="Length by Pitch"
      picture={
        <>
          <Drawing>
            <PitchLines />
            <line className="zero" x1={0} x2={100} y1={46} y2={46} />
            {low.known && high.known && (
              <>
                <path className="eq-fill" d={`${curve}L100 100L0 100Z`} />
                <path className="eq-line" d={curve} />
              </>
            )}
          </Drawing>
          {whole.known && (
            <span className="pic-label" style={{ right: 6, top: "46%", transform: "translateY(-110%)" }}>
              {whole.scale.format(whole.unit)}
            </span>
          )}
          <PitchLabels />
          <Point
            y={low}
            left={BASS_AT}
            top={at(BASS_AT)}
            name="Bass Decay"
            grab={() => {
              const from = Math.log(low.unit);
              return (_, down) => low.set(Math.exp(from - (down / 0.32) * most));
            }}
          />
          <Point x={high} left={corner} top={at(corner)} name="Damping" grab={dragPitch(high)} />
        </>
      }
    >
      <div className="facts">
        <Fact control={bass} />
        <Fact control={damping} />
      </div>
    </Panel>
  );
}

export function ReverbPanel({ controls }: { controls: Control[] }) {
  const parts = reverbParts(controls);
  return (
    <div className="pics">
      <Tail {...parts} />
      <RoomSize size={parts.size} />
      <Cuts title="Tone" low={parts.lowCut} high={parts.highCut} />
      <Ringing decay={parts.decay} bass={parts.bass} damping={parts.damping} />
      <Rest controls={parts.rest} />
    </div>
  );
}

/* ---- Stereo Delay --------------------------------------------------------------- */

const BPM_FROM_MS = 60000;
/** Each side has half the height, less some room for the labels. */
const HALF = 0.4;
/** Quiet echoes stay visible: a quarter of the level is half the height. */
const tall = (level: number) => HALF * Math.sqrt(level);

function useFactor(control: Control) {
  return fraction(control.choice!.names[useNumber(control.address)] ?? "1");
}

function Tempo({ time }: { time: Control }) {
  const { unit, known } = useSetting(time);
  return (
    <div className="fact">
      <span className="param-label">Tempo</span>
      <Typed
        className="param-value"
        address={time.address}
        label="Tempo in beats per minute"
        text={known ? `${Math.round(BPM_FROM_MS / unit)} BPM` : "–"}
        parse={(typed) => {
          const bpm = Number.parseFloat(typed.replace(",", "."));
          return bpm > 0 ? positionOf(time.number!, BPM_FROM_MS / bpm) : undefined;
        }}
      />
    </div>
  );
}

function Echoes({ parts, slot }: { parts: ReturnType<typeof delayParts>; slot: number }) {
  const time = useSetting(parts.time);
  const [left, right, offset] = [useSetting(parts.left), useSetting(parts.right), useSetting(parts.offset)];
  const [leftFactor, rightFactor] = [useFactor(parts.leftFactor), useFactor(parts.rightFactor)];
  const crossed = parts.mode.choice!.names[useNumber(parts.mode.address)] === "Crossed";
  const settings = {
    ms: time.unit,
    leftFactor,
    rightFactor,
    offset: offset.unit,
    left: left.unit / 100,
    right: right.unit / 100,
    crossed,
  };
  // Always at least the first repeat of each side, because that is what gets dragged.
  const slowest = time.unit * Math.max(leftFactor, rightFactor) + Math.abs(offset.unit);
  const { length, hold, free } = useLength(slowest * 3.2);
  const known = time.known && left.known && right.known;
  const all = known ? echoes(settings, length) : [];
  const first = all.find((echo) => echo.side === "Left" && echo.turn === 1);
  const placeOf = (side: string, level: number) => 0.5 + (side === "Left" ? -1 : 1) * tall(level);
  const repeat = (feedback: Setting, from: "Left" | "Right") => {
    const silent = echoes({ ...settings, left: 1, right: 1 }, length);
    // Taken from full feedback, so that the point is still there at 0%.
    const echo = silent.find((e) => e.turn === 2 && e.from === from);
    if (!echo) return null;
    const up = echo.side === "Left" ? 1 : -1;
    return (
      <Point
        key={from}
        y={feedback}
        left={echo.ms / length}
        top={placeOf(echo.side, feedback.unit / 100)}
        name={`${from} Feedback`}
        grab={() => {
          const height = tall(feedback.unit / 100);
          return (_, down) => feedback.set(clamp((height - down * up) / HALF, 0, 1) ** 2 * 100);
        }}
      />
    );
  };
  return (
    <Panel
      title="Echoes"
      wide
      tools={<Tap control={parts.time} slot={slot} />}
      picture={
        <>
          <Drawing>
            <TimeLines />
            <line className="zero" x1={0} x2={100} y1={50} y2={50} />
            <line className="pic-voice" x1={0.4} x2={0.4} y1={10} y2={90} />
            {all.map((echo) => {
              const x = (echo.ms / length) * 100;
              const key = `${echo.side} ${echo.turn}`;
              return <line key={key} className="pic-echo" x1={x} x2={x} y1={50} y2={placeOf(echo.side, echo.level) * 100} />;
            })}
          </Drawing>
          <span className="pic-label" style={{ right: 8, top: 4 }}>
            Left
          </span>
          <span className="pic-label" style={{ right: 8, bottom: 4 }}>
            Right
          </span>
          <TimeLabels length={length} />
          {first && (
            <Point
              x={time}
              left={first.ms / length}
              top={placeOf("Left", 1)}
              name="Time"
              grab={() => {
                hold();
                const ms = time.unit;
                return (moved) => time.set(ms + (moved * length) / leftFactor);
              }}
              onRelease={free}
            />
          )}
          {known && repeat(left, "Left")}
          {known && repeat(right, "Right")}
        </>
      }
    >
      <div className="facts">
        <Fact control={parts.time} />
        <Tempo time={parts.time} />
        <Fact control={parts.left} label="Left Feedback" />
        <Fact control={parts.right} label="Right Feedback" />
      </div>
    </Panel>
  );
}

export function DelayPanel({ controls, slot }: { controls: Control[]; slot: number }) {
  const parts = delayParts(controls);
  return (
    <div className="pics">
      <Echoes parts={parts} slot={slot} />
      <section className="card">
        <header>
          <h2>Rhythm</h2>
        </header>
        <Settings controls={[parts.mix, parts.offset, parts.mode, parts.leftFactor, parts.rightFactor]} />
      </section>
      <Cuts title="Tone" low={parts.lowCut} high={parts.highCut} />
      <Cuts title="Tone of the Repeats" low={parts.repeatLowCut} high={parts.repeatHighCut} />
      <Rest controls={parts.rest} />
    </div>
  );
}

/* ---- Sub Octaver ------------------------------------------------------------------ */

/** A level whose surface is a wave: an octave down is a wave twice as long. */
function Wave({ control, name, waves }: { control: Control; name: string; waves: number }) {
  const setting = useSetting(control);
  const { position, known, editable, scale, unit } = setting;
  const slide = useSlide({
    axis: "y",
    value: position,
    scale,
    neutral: positionOf(control.number!, control.start),
    disabled: !editable,
    onChange: setting.move,
  });
  const swing = Math.min(5, position * 40);
  const surface = path(
    PITCHES.map((x) => [x * 100, 94 - position * 84 + Math.sin(x * waves * 2 * Math.PI) * swing] as [number, number]),
  );
  return (
    <div className="wave">
      <div {...slide} className="pic" aria-label={name} aria-valuetext={known ? scale.format(unit) : "Not known yet"}>
        <Drawing>
          {[10, 52].map((y) => (
            <line key={y} x1={0} x2={100} y1={y} y2={y} />
          ))}
          {known && (
            <>
              <path className="eq-fill" d={`${surface}L100 100L0 100Z`} />
              <path className="eq-line" d={surface} />
            </>
          )}
        </Drawing>
      </div>
      <Fact control={control} label={name} />
    </div>
  );
}

function RangePicker({ control }: { control: Control }) {
  const desk = useDesk();
  const value = useNumber(control.address);
  const known = useKnown(control.address);
  const editable = useEditable(control.address);
  return (
    <div className="segments" role="group" aria-label="Range of the Voice">
      {control.choice!.names.map((name, i) => (
        <button
          key={name}
          className="segment"
          aria-pressed={known && value === i}
          disabled={!editable}
          onClick={() => desk.set(control.address, i)}
        >
          {name}
        </button>
      ))}
    </div>
  );
}

function Octaves({ title, controls }: { title: string; controls: Control[] }) {
  const parts = octaveParts(controls);
  const on = useNumber(parts.on.address) === 1;
  return (
    <section className="card octaves" data-on={on}>
      <header>
        <h2>{title}</h2>
        <Toggle address={parts.on.address} label={`${title} On`} />
      </header>
      <div className="waves">
        <Wave control={parts.dry} name="Voice" waves={8} />
        <Wave control={parts.one} name="1 Octave Down" waves={4} />
        <Wave control={parts.two} name="2 Octaves Down" waves={2} />
      </div>
      <div className="octave-range">
        <span className="param-label">Voice Range</span>
        <RangePicker control={parts.range} />
      </div>
      {parts.rest.length > 0 && <Settings controls={parts.rest} />}
    </section>
  );
}

export function OctavePanel({ controls, title }: { controls: Control[]; title(side: "A" | "B"): string }) {
  return (
    <div className="pics pics-halves">
      {(["A", "B"] as const).map((side) => (
        <Octaves key={side} title={title(side)} controls={controls.filter((control) => control.side === side)} />
      ))}
    </div>
  );
}
