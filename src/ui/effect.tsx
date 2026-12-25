import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  EFFECTS,
  GROUPS,
  SLOTS,
  assignInsert,
  canInsert,
  consequences,
  controlsOf,
  insertOn,
  insertSlot,
  insertable,
  isGraphicEq,
  isSwitch,
  placeLabel,
  placeOf,
  positionOf,
  scaleOf,
  useEffectIn,
  useUsers,
  valueOf,
  type Control,
  type Effect,
  type Place,
} from "../lib/effects";
import { clamp } from "../lib/scale";
import { useDesk, useKnown, useNumber, useText } from "../lib/store";
import { main, nameOf, type Strip } from "../lib/strips";
import { Choice, Confirm, ParamSlider, Toggle, useEditable } from "./controls";
import { useSlide } from "./drag";

/* ---- Settings --------------------------------------------------------------- */

export function SettingControl({ control }: { control: Control }) {
  const { address, label, number, choice } = control;
  if (number) {
    return (
      <ParamSlider
        address={address}
        label={label}
        scale={scaleOf(number)}
        centered={!number.log && number.min === -number.max}
        neutral={positionOf(number, control.start)}
      />
    );
  }
  if (isSwitch(control)) {
    // The insert has an On of its own, so this one says whose it is.
    const whole = label === "On" && !control.section;
    return <Toggle address={address}>{whole ? `${control.side === "Both" ? "Effect" : `Side ${control.side}`} On` : label}</Toggle>;
  }
  return <Choice address={address} label={label} options={choice?.names ?? []} />;
}

/** Sliders first, then lists, then buttons side by side. */
export function Settings({ controls }: { controls: Control[] }) {
  const slot = Number(controls[0]?.address.split("/")[2]);
  const switches = controls.filter(isSwitch);
  return (
    <>
      {controls
        .filter((control) => !isSwitch(control))
        .sort((a, b) => Number(!!a.choice) - Number(!!b.choice))
        .map((control) => (
          <SettingControl key={control.address} control={control} />
        ))}
      {(switches.length > 0 || controls.some(isTime)) && (
        <div className="card-toggles">
          {switches.map((control) => (
            <SettingControl key={control.address} control={control} />
          ))}
          {controls.filter(isTime).map((control) => (
            <Tap key={control.address} control={control} slot={slot} />
          ))}
        </div>
      )}
    </>
  );
}

const isTime = ({ label, number }: Control) => label === "Time" && number?.max === 3000;
/** A longer pause starts a new tempo. */
const TAP_PAUSE_MS = 3000;

/** Sets a delay's time from the beat it is tapped in. */
export function Tap({ control, slot }: { control: Control; slot: number }) {
  const desk = useDesk();
  const editable = useEditable(control.address);
  const taps = useRef<number[]>([]);
  const tap = (now: number) => {
    const last = taps.current.at(-1);
    if (last === undefined || now - last > TAP_PAUSE_MS) taps.current = [];
    taps.current = [...taps.current, now].slice(-5);
    const [first] = taps.current;
    const beats = taps.current.length - 1;
    if (beats && control.number) desk.set(control.address, positionOf(control.number, (now - first!) / beats));
  };
  return (
    <button
      className="toggle"
      disabled={!editable}
      title="Press this on the beat"
      aria-label={`Tap the tempo of FX ${slot}`}
      // When it is pressed, not when it is let go: that is where the beat is.
      onPointerDown={(event) => event.button === 0 && tap(event.timeStamp)}
      onKeyDown={(event) => (event.key === " " || event.key === "Enter") && !event.repeat && tap(event.timeStamp)}
    >
      Tap Tempo
    </button>
  );
}

const BAND_TICKS = [15, 10, 5, 0, -5, -10, -15];

function Band({ control, onTouch }: { control: Control; onTouch(control: Control): void }) {
  const desk = useDesk();
  const value = useNumber(control.address);
  const known = useKnown(control.address);
  const editable = useEditable(control.address);
  const scale = scaleOf(control.number!);
  const slide = useSlide({
    axis: "y",
    value,
    scale,
    neutral: 0.5,
    disabled: !editable,
    onChange: (next) => {
      desk.set(control.address, positionOf(control.number!, scale.toUnit(next)));
      onTouch(control);
    },
  });
  const text = known ? scale.format(scale.toUnit(value)) : "Not known yet";
  const name = bandName(control.label);
  return (
    <div className="band" data-level={control.label === "Level"} onPointerEnter={() => onTouch(control)}>
      <div {...slide} className="band-track" aria-label={name} aria-valuetext={text} onFocus={() => onTouch(control)}>
        {known && (
          <>
            <div
              className="band-fill"
              style={{ bottom: `${Math.min(0.5, value) * 100}%`, top: `${(1 - Math.max(0.5, value)) * 100}%` }}
            />
            <div className="band-thumb" style={{ bottom: `${clamp(value, 0, 1) * 100}%` }} />
          </>
        )}
      </div>
      <span className="band-label">{control.label}</span>
    </div>
  );
}

/** `3k15` becomes `3.15 kHz`. */
const bandName = (label: string) =>
  label === "Level"
    ? label
    : label.includes("k") ? `${label.replace(/k$/, "").replace("k", ".")} kHz` : `${label} Hz`;

/** 31 bands and a level, as sliders side by side. */
export function GraphicEq({ title, controls }: { title: string; controls: Control[] }) {
  const [touched, setTouched] = useState(controls[0]!);
  const value = useNumber(touched.address);
  const known = useKnown(touched.address);
  const desk = useDesk();
  const editable = useEditable(touched.address);
  const scale = scaleOf(touched.number!);
  const flat = () => controls.forEach((control) => desk.set(control.address, 0.5));
  return (
    <section className="card">
      <header>
        <h2>{title}</h2>
        <span className="card-note">
          {bandName(touched.label)}{" "}
          <strong className="param-value">{known ? scale.format(scale.toUnit(value)) : "–"}</strong>
        </span>
        <button className="toggle" disabled={!editable} onClick={flat}>
          Set Flat
        </button>
      </header>
      <div className="bands">
        <div className="bands-scale" aria-hidden="true">
          {BAND_TICKS.map((db) => (
            <span key={db} style={{ bottom: `${((db + 15) / 30) * 100}%` }}>
              {db > 0 ? `+${db}` : db}
            </span>
          ))}
        </div>
        {controls.map((control) => (
          <Band key={control.address} control={control} onTouch={setTouched} />
        ))}
      </div>
    </section>
  );
}

/* ---- Inserts ------------------------------------------------------------------- */

/** Asks before anyone loses an effect. Without consequences it just happens. */
export function useAssign() {
  const desk = useDesk();
  const [question, setQuestion] = useState<{ strip: Strip; place: Place; list: string[] }>();
  const assign = (strip: Strip, place: Place | undefined) => {
    const list = place ? consequences(desk, strip, place) : [];
    if (place && list.length) setQuestion({ strip, place, list });
    else assignInsert(desk, strip, place);
  };
  const dialog: ReactNode = question && (
    <Confirm
      title={`Insert ${placeLabel(question.place)} on ${desk.get(nameOf(question.strip)) || question.strip.fallback}?`}
      action="Insert"
      onConfirm={() => assignInsert(desk, question.strip, question.place)}
      onClose={() => setQuestion(undefined)}
    >
      {question.list.map((sentence) => (
        <p key={sentence}>{sentence}</p>
      ))}
    </Confirm>
  );
  return { assign, dialog };
}

function PlaceOption({ strip, place }: { strip: Strip; place: Place }) {
  const effect = useEffectIn(place.slot);
  const users = useUsers(place.slot);
  const user = users[place.side === "B" ? "B" : "A"];
  const name = useText(nameOf(user ?? strip)) || user?.fallback;
  return (
    <option value={valueOf(strip, place)}>
      {placeLabel(place)}
      {effect && `: ${effect.name}`}
      {user && user !== strip && ` (${name})`}
    </option>
  );
}

const PLACES: Place[] = SLOTS.flatMap((slot): Place[] => [{ slot, side: "A" }, { slot, side: "B" }]);
const MAIN_PLACES: Place[] = SLOTS.map((slot) => ({ slot, side: "Both" }));

/** Which effect a strip has inserted, and that effect's most important settings. */
export function InsertCard({ strip, onFx }: { strip: Strip; onFx?(slot: number): void }) {
  const address = insertSlot(strip);
  const value = useNumber(address);
  const known = useKnown(address);
  const editable = useEditable(address);
  const { assign, dialog } = useAssign();
  if (!canInsert(strip)) return null;
  const place = placeOf(strip, value);
  return (
    <section className="card">
      <header>
        <h2>Insert Effect</h2>
        {place && <Toggle address={insertOn(strip)} label="Insert On" />}
      </header>
      <label className="choice choice-wide">
        <span className="param-label">Effect</span>
        <select
          value={known ? value : ""}
          disabled={!editable}
          onChange={(event) => assign(strip, placeOf(strip, Number(event.target.value)))}
        >
          {!known && <option value="">–</option>}
          <option value={0}>None</option>
          {(strip === main ? MAIN_PLACES : PLACES).map((option) => (
            <PlaceOption key={placeLabel(option)} strip={strip} place={option} />
          ))}
        </select>
      </label>
      {place && <MainSettings place={place} onFx={onFx} />}
      {dialog}
    </section>
  );
}

/** What is most worth reaching for. The rest is in the FX view. */
export function MainSettings({ place, onFx }: { place: Place; onFx?(slot: number): void }) {
  const effect = useEffectIn(place.slot);
  if (!effect) return null;
  const mine = controlsOf(effect, place.slot).filter(
    (control) => place.side === "Both" || control.side === "Both" || control.side === place.side,
  );
  const shown = isGraphicEq(effect) || (place.side === "Both" && effect.twice) ? [] : mine.filter((c) => !c.section);
  const shared = shown.some((control) => control.side === "Both") && place.side !== "Both";
  return (
    <>
      <Settings controls={shown} />
      {shared && <SharedNote place={place} />}
      {onFx && (
        <button className="button button-quiet button-inline" onClick={() => onFx(place.slot)}>
          {shown.length === mine.length ? `Open FX ${place.slot}` : `All Settings of FX ${place.slot}`}
        </button>
      )}
    </>
  );
}

/** Both sides of a stereo effect have the same settings, so a change is heard on both. */
function SharedNote({ place }: { place: Place }) {
  const other = useUsers(place.slot)[place.side === "A" ? "B" : "A"];
  const name = useText(other ? nameOf(other) : "") || other?.fallback;
  if (!other) return null;
  return <p className="card-note">These settings also change {name}, on the other side of this effect.</p>;
}

/** Picks who uses one side of an effect. */
export function SidePicker({ slot, side }: { slot: number; side: "A" | "B" }) {
  const user = useUsers(slot)[side];
  const editable = useEditable(`/fx/${slot}/type`);
  const desk = useDesk();
  const { assign, dialog } = useAssign();
  const pick = (id: string) => {
    const strip = insertable.find((s) => s.id === id);
    if (strip) assign(strip, { slot, side: strip === main ? "Both" : side });
    else if (user) assignInsert(desk, user, undefined);
  };
  return (
    <div className="fx-side">
      <label className="choice">
        <span className="param-label">Side {side}</span>
        <select value={user?.id ?? ""} disabled={!editable} onChange={(event) => pick(event.target.value)}>
          <option value="">Nobody</option>
          {insertable.map((strip) => (
            <StripOption key={strip.id} strip={strip} />
          ))}
        </select>
      </label>
      {user && <Toggle address={insertOn(user)} label={`Insert on side ${side}`} />}
      {dialog}
    </div>
  );
}

function StripOption({ strip }: { strip: Strip }) {
  const name = useText(nameOf(strip));
  return (
    <option value={strip.id}>
      {strip.fallback}
      {name && name !== strip.fallback && `: ${name}`}
    </option>
  );
}

/* ---- Choosing the type --------------------------------------------------------------- */

export function EffectChooser({ slot, current, onClose }: { slot: number; current: Effect | undefined; onClose(): void }) {
  const desk = useDesk();
  const [chosen, setChosen] = useState(current);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector("[aria-pressed=true]")?.scrollIntoView({ block: "center" });
  }, []);
  const isNew = chosen !== undefined && chosen !== current;
  return (
    <Confirm
      wide
      title={`Choose the Effect in FX ${slot}`}
      action={isNew ? `Load ${chosen.name}` : "Load Effect"}
      ready={isNew}
      onConfirm={() => chosen && desk.set(`/fx/${slot}/type`, EFFECTS.indexOf(chosen))}
      onClose={onClose}
    >
      <div className="fx-types" ref={list}>
        {GROUPS.map((group) => (
          <section key={group.id} aria-label={group.label}>
            <h3>{group.label}</h3>
            <div className="fx-type-list">
              {EFFECTS.filter((effect) => effect.group === group.id).map((effect) => (
                <button
                  key={effect.code}
                  type="button"
                  className="fx-type"
                  aria-pressed={effect === chosen}
                  onClick={() => setChosen(effect)}
                >
                  <strong>{effect.name}</strong>
                  <span>{effect.about}</span>
                </button>
              ))}
            </div>
          </section>
        ))}
      </div>
      <p className="quiet">
        {current
          ? `This replaces ${current.name}. The change is heard at once. Undo brings it back with its settings.`
          : "The change is heard at once."}
      </p>
    </Confirm>
  );
}
