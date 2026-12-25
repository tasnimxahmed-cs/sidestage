import { useEffect, useRef, useState, type ReactNode } from "react";
import { useDesk, useKnown, useNumber, useStatus, useText } from "../lib/store";
import { DB_STEP, dbToFader, faderToDb, formatDb, nudge, parseDb, scales, snap, type Scale } from "../lib/scale";
import { colorOf, nameOf, type Strip } from "../lib/strips";
import { attachBar } from "../lib/meter-loop";
import { useSlide } from "./drag";

export function useEditable(address?: string) {
  const status = useStatus();
  const known = useKnown(address ?? "");
  return status.phase === "connected" && status.link === "online" && (address ? known : true);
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

/** Shows a level in dB. Click it to type an exact one. */
export function LevelReadout({ address, label }: { address: string; label: string }) {
  const desk = useDesk();
  const value = useNumber(address);
  const editable = useEditable(address);
  const [draft, setDraft] = useState<string>();
  const text = useKnown(address) ? formatDb(faderToDb(value)) : UNKNOWN;

  if (draft === undefined) {
    return (
      <button
        className="readout"
        disabled={!editable}
        onClick={() => setDraft(value === 0 ? "" : text)}
        aria-label={`${label} level ${text} dB. Type a level`}
      >
        {text}
      </button>
    );
  }
  const save = () => {
    const db = parseDb(draft);
    if (db !== undefined) desk.set(address, dbToFader(db));
    setDraft(undefined);
  };
  return (
    <input
      className="readout"
      autoFocus
      value={draft}
      aria-label={`${label} level in dB`}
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

/** Moves a level to the next or previous multiple of 1.5 dB. */
export function StepButton({ address, label, direction }: { address: string; label: string; direction: 1 | -1 }) {
  const desk = useDesk();
  const value = useNumber(address);
  const editable = useEditable(address);
  return (
    <button
      className={`step ${direction > 0 ? "step-up" : "step-down"}`}
      disabled={!editable}
      aria-label={`${label} ${direction > 0 ? "up" : "down"} ${DB_STEP} dB`}
      title={`${direction > 0 ? "Up" : "Down"} ${DB_STEP} dB`}
      onClick={() => desk.set(address, nudge(scales.level, value, direction))}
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
}: {
  address: string;
  label: string;
  scale: Scale;
  centered?: boolean;
  neutral?: number;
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
  const text = known ? scale.format(scale.toUnit(value)) : UNKNOWN;
  const from = centered ? Math.min(0.5, value) : 0;
  const to = centered ? Math.max(0.5, value) : value;
  return (
    <div className="param">
      <span className="param-label">{label}</span>
      <span className="param-value">{text}</span>
      <div {...slide} className="param-track" aria-label={label} aria-valuetext={text}>
        {known && (
          <>
            <div className="param-fill" style={{ left: `${from * 100}%`, right: `${(1 - to) * 100}%` }} />
            <div className="param-thumb" style={{ left: `${value * 100}%` }} />
          </>
        )}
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

export function Choice({ address, label, options }: { address: string; label: string; options: string[] }) {
  const desk = useDesk();
  const value = useNumber(address);
  const known = useKnown(address);
  const editable = useEditable(address);
  return (
    <label className="choice">
      <span className="param-label">{label}</span>
      <select
        value={known ? value : ""}
        disabled={!editable}
        onChange={(event) => desk.set(address, Number(event.target.value))}
      >
        {!known && <option value="">{UNKNOWN}</option>}
        {options.map((option, i) => (
          <option key={option} value={i}>
            {option}
          </option>
        ))}
      </select>
    </label>
  );
}

export function Confirm({
  title,
  action,
  onConfirm,
  onClose,
  ready = true,
  wide = false,
  children,
}: {
  title: string;
  action: string;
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
              Cancel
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
