import { useEffect, useRef, useState, type ReactNode } from "react";
import { useDesk, useFresh, useKnown, useNumber, useStatus, useText } from "../lib/store";
import { DB_STEP, dbToFader, faderToDb, formatDb, nudge, parseDb, parseUnit, scales, snap, type Scale } from "../lib/scale";
import { colorOf, nameOf, type Strip } from "../lib/strips";
import { attachBar } from "../lib/meter-loop";
import { useSlide } from "./drag";

export function useEditable(address?: string) {
  const status = useStatus();
  const fresh = useFresh(address ?? "");
  return status.phase === "connected" && status.link === "online" && (address ? fresh : true);
}

/** Shown for anything the mixer has not reported, so that nobody trusts a guess. */
const UNKNOWN = "–";

export const useStripName = (strip: Strip) => useText(nameOf(strip)) || strip.fallback;

/** The mixer's label color as a CSS class. Colors 8 to 15 are the inverted set. */
export function useStripColor(strip: Strip) {
  const color = useNumber(colorOf(strip));
  return `label-${color % 8}${color >= 8 ? " label-inverted" : ""}`;
}

export function Meter({
  packet,
  index,
  reduction = false,
}: {
  packet: number;
  index: number;
  reduction?: boolean;
}) {
  const desk = useDesk();
  const cover = useRef<HTMLDivElement>(null);
  const peak = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!cover.current) return;
    return attachBar(desk, {
      packet,
      index,
      reduction,
      cover: cover.current,
      peak: peak.current ?? undefined,
    });
  }, [desk, packet, index, reduction]);
  return (
    <div className={reduction ? "meter meter-reduction" : "meter"} aria-hidden="true">
      <div className="meter-cover" ref={cover} />
      {!reduction && <div className="meter-peak" ref={peak} />}
    </div>
  );
}

/** How much a compressor or gate turns down right now, with a scale and the number. */
export function Reduction({ index, marks }: { index: number; marks: number[] }) {
  const desk = useDesk();
  const cover = useRef<HTMLDivElement>(null);
  const text = useRef<HTMLSpanElement>(null);
  const range = marks.at(-1)!;
  useEffect(() => {
    if (!cover.current) return;
    return attachBar(desk, {
      packet: 6,
      index,
      reduction: true,
      sideways: true,
      range,
      cover: cover.current,
      text: text.current ?? undefined,
    });
  }, [desk, index, range]);
  return (
    <div className="reduction" aria-hidden="true">
      <span className="param-label">Turned Down By</span>
      <span className="param-value" ref={text}>
        0.0 dB
      </span>
      <div className="reduction-bar">
        <div ref={cover} />
      </div>
      <div className="reduction-marks">
        {marks.map((db) => (
          <span key={db} style={{ left: `${(db / range) * 100}%` }}>
            {db}
          </span>
        ))}
      </div>
    </div>
  );
}

const TICKS = [10, 5, 0, -5, -10, -20, -30, -40, -60];
const LABELED = new Set([10, 0, -10, -30, -60]);

export function Fader({ address, label }: { address: string; label: string }) {
  const desk = useDesk();
  const value = useNumber(address);
  const known = useKnown(address);
  const editable = useEditable(address);
  const slide = useSlide({
    axis: "y",
    value,
    scale: scales.level,
    neutral: dbToFader(0),
    disabled: !editable,
    onChange: (next) => desk.set(address, next),
  });
  return (
    <div className="fader">
      <div className="fader-travel" aria-hidden="true">
        {TICKS.map((db) => (
          <span
            key={db}
            className={db === 0 ? "tick tick-unity" : "tick"}
            style={{ bottom: `${dbToFader(db) * 100}%` }}
          >
            {LABELED.has(db) ? (db > 0 ? `+${db}` : db) : ""}
          </span>
        ))}
        <div className="fader-groove" />
        {known && <div className="fader-handle" style={{ bottom: `${value * 100}%` }} />}
      </div>
      <div
        {...slide}
        className="fader-touch"
        aria-label={`${label} level`}
        aria-valuetext={known ? `${formatDb(faderToDb(value))} dB` : "Not known yet"}
      />
    </div>
  );
}

/** A value that can be typed after clicking it. */
export function Typed({ className, address, label, text, start = text, parse }: {
  className: string;
  address: string;
  label: string;
  text: string;
  /** What is in the box at first. */
  start?: string;
  /** The position for what was typed, or nothing if it makes no sense. */
  parse(typed: string): number | undefined;
}) {
  const desk = useDesk();
  const editable = useEditable(address);
  const [draft, setDraft] = useState<string>();
  if (draft === undefined) {
    return (
      <button
        className={className}
        disabled={!editable}
        onClick={() => setDraft(start)}
        aria-label={`${label} ${text}. Type a value`}
      >
        {text}
      </button>
    );
  }
  const save = () => {
    const next = draft === start ? undefined : parse(draft);
    if (next !== undefined) desk.set(address, next);
    setDraft(undefined);
  };
  return (
    <input
      className={className}
      autoFocus
      value={draft}
      aria-label={label}
      onFocus={(event) => event.target.select()}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={save}
      onKeyDown={(event) => {
        if (event.key === "Enter") event.currentTarget.blur();
        if (event.key === "Escape") setDraft(undefined);
      }}
    />
  );
}

/** Shows a level in dB. Click it to type an exact one. */
export function LevelReadout({ address, label }: { address: string; label: string }) {
  const value = useNumber(address);
  const text = useKnown(address) ? formatDb(faderToDb(value)) : UNKNOWN;
  return (
    <Typed
      className="readout"
      address={address}
      label={`${label} level in dB`}
      text={text}
      start={value === 0 ? "" : text}
      parse={(typed) => {
        const db = parseDb(typed);
        return db === undefined ? undefined : dbToFader(db);
      }}
    />
  );
}

/** A parameter's value in its own unit. Click it to type another. */
export function Readout({ address, label, scale, className = "param-value" }: {
  address: string;
  label: string;
  scale: Scale;
  className?: string;
}) {
  const value = useNumber(address);
  const known = useKnown(address);
  return (
    <Typed
      className={className}
      address={address}
      label={label}
      text={known ? scale.format(scale.toUnit(value)) : UNKNOWN}
      parse={(typed) => parseUnit(scale, typed)}
    />
  );
}

/** Moves a level or gain to the next or previous multiple of 1.5 dB. */
export function StepButton({ address, label, direction, scale = scales.level }: {
  address: string;
  label: string;
  direction: 1 | -1;
  scale?: Scale;
}) {
  const desk = useDesk();
  const value = useNumber(address);
  const editable = useEditable(address);
  return (
    <button
      className={`step ${direction > 0 ? "step-up" : "step-down"}`}
      disabled={!editable}
      aria-label={`${label} ${direction > 0 ? "up" : "down"} ${DB_STEP} dB`}
      title={`${direction > 0 ? "Up" : "Down"} ${DB_STEP} dB`}
      onClick={() => desk.set(address, nudge(scale, value, direction))}
    >
      {direction > 0 ? "+" : "−"}
    </button>
  );
}

/** A labeled horizontal slider for one parameter. */
export function ParamSlider({
  address,
  label,
  scale,
  centered = false,
  neutral = centered ? 0.5 : undefined,
  buttons = false,
  children,
}: {
  address: string;
  label: string;
  scale: Scale;
  centered?: boolean;
  neutral?: number;
  /** Adds - and + at the ends. */
  buttons?: boolean;
  /** Goes between the label and the value. */
  children?: ReactNode;
}) {
  const desk = useDesk();
  const value = useNumber(address);
  const known = useKnown(address);
  const editable = useEditable(address);
  const slide = useSlide({
    axis: "x",
    value,
    scale,
    neutral,
    disabled: !editable,
    onChange: (next) => desk.set(address, snap(scale, next)),
  });
  const from = centered ? Math.min(0.5, value) : 0;
  const to = centered ? Math.max(0.5, value) : value;
  return (
    <div className="param">
      <span className="param-label">{label}</span>
      {children}
      <Readout address={address} label={label} scale={scale} />
      <div className="param-row">
        {buttons && <StepButton address={address} label={label} direction={-1} scale={scale} />}
        <div
          {...slide}
          className="param-track"
          aria-label={label}
          aria-valuetext={known ? scale.format(scale.toUnit(value)) : "Not known yet"}
        >
          {known && (
            <>
              <div className="param-fill" style={{ left: `${from * 100}%`, right: `${(1 - to) * 100}%` }} />
              <div className="param-thumb" style={{ left: `${value * 100}%` }} />
            </>
          )}
        </div>
        {buttons && <StepButton address={address} label={label} direction={1} scale={scale} />}
      </div>
    </div>
  );
}

export function PanSlider({ address, label }: { address: string; label: string }) {
  const desk = useDesk();
  const value = useNumber(address);
  const known = useKnown(address);
  const editable = useEditable(address);
  const slide = useSlide({
    axis: "x",
    value,
    scale: scales.pan,
    neutral: 0.5,
    disabled: !editable,
    onChange: (next) => desk.set(address, Math.abs(next - 0.5) < 0.012 ? 0.5 : next),
  });
  const amount = Math.round((value - 0.5) * 200);
  const text = !known ? "Not known yet" : amount === 0 ? "Center" : `${Math.abs(amount)}% ${amount < 0 ? "left" : "right"}`;
  return (
    <div {...slide} className="pan" aria-label={`${label} pan`} aria-valuetext={text} title={`Pan: ${text}`}>
      {known && <div className="pan-thumb" style={{ left: `${value * 100}%` }} />}
    </div>
  );
}

/**
 * An on/off button. Without text it reads "On" or "Off". `inverted` suits mutes,
 * where the mixer stores the opposite: whether the strip is on.
 */
export function Toggle({
  address,
  children,
  label,
  tone = "accent",
  inverted = false,
  confirm,
}: {
  address: string;
  children?: ReactNode;
  label?: string;
  tone?: "accent" | "mute" | "solo";
  inverted?: boolean;
  /** Asks first. */
  confirm?: { title: string; note: string };
}) {
  const desk = useDesk();
  const value = useNumber(address);
  const editable = useEditable(address);
  const [asking, setAsking] = useState(false);
  // Still shown while disconnected: a muted channel must never look live.
  const known = useKnown(address);
  const active = known && (inverted ? value === 0 : value === 1);
  const flip = () => desk.set(address, value === 1 ? 0 : 1);
  return (
    <>
      <button
        className={`toggle toggle-${tone}`}
        aria-pressed={active}
        aria-label={label}
        disabled={!editable}
        onClick={() => (confirm ? setAsking(true) : flip())}
      >
        {children ?? (!known ? UNKNOWN : active ? "On" : "Off")}
      </button>
      {asking && confirm && (
        <Confirm
          title={confirm.title}
          action={active ? "Turn Off" : "Turn On"}
          onConfirm={flip}
          onClose={() => setAsking(false)}
        >
          <p className="quiet">{confirm.note}</p>
        </Confirm>
      )}
    </>
  );
}

/** In or out of a DCA or mute group: one bit of a number. */
export function GroupToggle({ address, group, tone, label, children }: {
  address: string;
  group: number;
  tone?: "accent" | "mute";
  label?: string;
  children: ReactNode;
}) {
  const desk = useDesk();
  const bits = useNumber(address);
  const editable = useEditable(address);
  const bit = 1 << (group - 1);
  return (
    <button
      className={`toggle toggle-${tone ?? "accent"}`}
      aria-label={label}
      aria-pressed={(bits & bit) !== 0}
      disabled={!editable}
      onClick={() => desk.set(address, bits ^ bit)}
    >
      {children}
    </button>
  );
}

/** A menu for one parameter. `groups` puts a heading above each run of options that share one. */
export function Menu({ address, label, options, groups, className, title, onPick }: {
  address: string;
  label: string;
  options: string[];
  groups?: string[];
  className?: string;
  title?: string;
  /** Instead of setting it at once. */
  onPick?(value: number): void;
}) {
  const desk = useDesk();
  const value = useNumber(address);
  const known = useKnown(address);
  const editable = useEditable(address);
  const items = options.map((option, i) => (
    <option key={option} value={i}>
      {option}
    </option>
  ));
  return (
    <select
      className={className}
      aria-label={label}
      title={title}
      value={known ? value : ""}
      disabled={!editable}
      onChange={(event) => {
        const next = Number(event.target.value);
        if (onPick) onPick(next);
        else desk.set(address, next);
      }}
    >
      {!known && <option value="">{UNKNOWN}</option>}
      {!groups
        ? items
        : [...new Set(groups.slice(0, options.length))].map((group) => (
            <optgroup key={group} label={group}>
              {items.filter((_, i) => groups[i] === group)}
            </optgroup>
          ))}
    </select>
  );
}

export const Choice = ({ address, label, options }: { address: string; label: string; options: string[] }) => (
  <div className="choice">
    <span className="param-label">{label}</span>
    <Menu address={address} label={label} options={options} />
  </div>
);

export function Confirm({
  title,
  action,
  cancel = "Cancel",
  onConfirm,
  onClose,
  ready = true,
  wide = false,
  children,
}: {
  title: string;
  action: string;
  /** The other answer, if it is more than closing this. */
  cancel?: string;
  /** False while something still has to be chosen. */
  ready?: boolean;
  wide?: boolean;
  /** Left out when everything inside acts at once, so there is nothing to cancel. */
  onConfirm?(): void;
  onClose(): void;
  children?: ReactNode;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  return (
    <dialog
      ref={dialog}
      className={wide ? "dialog dialog-wide" : "dialog"}
      onClose={onClose}
      onClick={(event) => event.target === dialog.current && dialog.current.close()}
    >
      <form
        method="dialog"
        onSubmit={() => {
          onConfirm?.();
          // Not left to the close event: it never comes if the dialog is removed first.
          dialog.current?.close();
          onClose();
        }}
      >
        <h2>{title}</h2>
        {children}
        <div className="dialog-actions">
          {onConfirm && (
            <button type="button" className="button" onClick={() => dialog.current?.close()}>
              {cancel}
            </button>
          )}
          <button type="submit" className="button button-primary" disabled={!ready}>
            {action}
          </button>
        </div>
      </form>
    </dialog>
  );
}
