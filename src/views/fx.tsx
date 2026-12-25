import { useState } from "react";
import {
  SLOTS,
  controlsOf,
  isGraphicEq,
  returnStrip,
  sideName,
  useEffectIn,
  useSlotName,
  useUsers,
  usualUse,
  type Control,
  type Effect,
} from "../lib/effects";
import { hasDelayPanel, hasOctavePanel, hasReverbPanel } from "../lib/effect-pictures";
import { mixer, useDesk, useKnown, useNumber, useText } from "../lib/store";
import { nameOf, type Strip } from "../lib/strips";
import { Meter, useEditable } from "../ui/controls";
import { EffectChooser, GraphicEq, Settings, SidePicker } from "../ui/effect";
import { DelayPanel, OctavePanel, ReverbPanel } from "../ui/effect-panels";
import { StripView } from "../ui/strip";

const useName = (strip: Strip | undefined) => useText(strip ? nameOf(strip) : "") || strip?.fallback;

function useUserNames(slot: number) {
  const users = useUsers(slot);
  const [a, b] = [useName(users.A), useName(users.B)];
  const all = users.A && users.A === users.B ? [a] : [a, b].filter(Boolean);
  return { A: a, B: b, all: all.join(" and ") };
}

function SlotTile({ slot, active, onPick }: { slot: number; active: boolean; onPick(slot: number): void }) {
  const effect = useEffectIn(slot);
  const insert = useNumber(`/fx/${slot}/insert`) === 1;
  const users = useUserNames(slot);
  const name = useSlotName(slot);
  return (
    <button className="fx-tile" aria-current={active} onClick={() => onPick(slot)}>
      <span>FX {slot}</span>
      <strong>{effect?.name ?? "–"}</strong>
      <span>{!effect ? " " : insert ? `Insert: ${users.all || "Nobody"}` : `Send: ${name}`}</span>
    </button>
  );
}

function Usage({ slot, effect }: { slot: number; effect: Effect | undefined }) {
  const desk = useDesk();
  const address = `/fx/${slot}/insert`;
  const insert = useNumber(address) === 1;
  const known = useKnown(address);
  const editable = useEditable(address);
  const users = useUserNames(slot);
  const usual = effect && usualUse(effect);
  return (
    <section className="card fx-usage">
      <div className="fx-mode">
        <div className="segments" role="group" aria-label="How This Effect Is Used">
          {["Send Effect", "Insert"].map((label, value) => (
            <button
              key={label}
              className="segment"
              aria-pressed={known && insert === (value === 1)}
              disabled={!editable}
              onClick={() => desk.set(address, value)}
            >
              {label}
            </button>
          ))}
        </div>
        {known && usual && (usual === "insert") !== insert && (
          <span className="card-note">
            {effect.name} is normally {usual === "insert" ? "an insert" : "a send effect"}.
          </span>
        )}
      </div>
      {insert ? (
        <div className="fx-sides">
          <SidePicker slot={slot} side="A" />
          <SidePicker slot={slot} side="B" />
        </div>
      ) : (
        <p className="card-note">
          Strips reach it with their FX {slot} send. It comes back on its own fader, at the right.
          {users.all && ` ${users.all} would use it as an insert.`}
        </p>
      )}
    </section>
  );
}

/** One card per heading, in the order the effect lists them. */
function Cards({ controls, first }: { controls: Control[]; first: string }) {
  const sections = [...new Set(controls.map((control) => control.section))].sort(
    (a, b) => Number(a !== "") - Number(b !== ""),
  );
  return sections.map((section) => (
    <section key={section} className="card">
      <header>
        <h2>{section || first}</h2>
      </header>
      <Settings controls={controls.filter((control) => control.section === section)} />
    </section>
  ));
}

function EffectSettings({ slot, effect }: { slot: number; effect: Effect }) {
  const insert = useNumber(`/fx/${slot}/insert`) === 1;
  const users = useUserNames(slot);
  const controls = controlsOf(effect, slot);
  const shared = controls.filter((control) => control.side === "Both");
  const title = (side: "A" | "B") => {
    const name = sideName(effect, side);
    const user = insert && effect.code !== "FAC1M" ? users[side] : undefined;
    return user ? `${name}: ${user}` : name;
  };
  if (isGraphicEq(effect)) {
    if (!effect.twice) return <GraphicEq title="Bands" controls={controls} />;
    return (["A", "B"] as const).map((side) => (
      <GraphicEq key={side} title={title(side)} controls={controls.filter((control) => control.side === side)} />
    ));
  }
  if (hasReverbPanel(effect)) return <ReverbPanel controls={controls} />;
  if (hasDelayPanel(effect)) return <DelayPanel controls={controls} slot={slot} />;
  if (hasOctavePanel(effect)) return <OctavePanel controls={controls} title={title} />;
  const sides = (["A", "B"] as const)
    .map((side) => ({ side, own: controls.filter((control) => control.side === side) }))
    .filter(({ own }) => own.length > 0);
  // A side with one card needs no heading of its own above it.
  const simple = sides.every(({ own }) => own.every((control) => !control.section));
  return (
    <>
      {(shared.length > 0 || simple) && (
        <div className="fx-grid">
          <Cards controls={shared} first="Main Settings" />
          {simple && sides.map(({ side, own }) => <Cards key={side} controls={own} first={title(side)} />)}
        </div>
      )}
      {!simple &&
        sides.map(({ side, own }) => (
          <section key={side} aria-label={title(side)}>
            <h2 className="fx-half">{title(side)}</h2>
            <div className="fx-grid">
              <Cards controls={own} first="Main Settings" />
            </div>
          </section>
        ))}
    </>
  );
}

function SlotMeters({ slot }: { slot: number }) {
  // A file has no sound.
  if (useDesk() !== mixer()) return null;
  const first = (slot - 1) * 14;
  return (
    <div className="fx-meters" aria-hidden="true">
      <span>In</span>
      <Meter packet={3} index={first} />
      <Meter packet={3} index={first + 1} />
      <span>Out</span>
      <Meter packet={3} index={first + 12} />
      <Meter packet={3} index={first + 13} />
    </div>
  );
}

export function FxView({ slot, onPick }: { slot: number; onPick(slot: number): void }) {
  const effect = useEffectIn(slot);
  const send = useNumber(`/fx/${slot}/insert`) === 0;
  const editable = useEditable(`/fx/${slot}/type`);
  const [choosing, setChoosing] = useState(false);
  return (
    <div className="fx">
      <nav className="fx-tiles" aria-label="Effect Slots">
        {SLOTS.map((n) => (
          <SlotTile key={n} slot={n} active={n === slot} onPick={onPick} />
        ))}
      </nav>
      <div className="fx-body">
        <div className="fx-detail" key={`${slot} ${effect?.code}`}>
          <header className="fx-head">
            <div>
              <h1>{effect?.name ?? `FX ${slot}`}</h1>
              <p className="quiet">{effect?.about ?? "The mixer has not said yet what is in this slot."}</p>
            </div>
            <SlotMeters slot={slot} />
            <button className="button" disabled={!editable} onClick={() => setChoosing(true)}>
              Change Effect
            </button>
          </header>
          <Usage slot={slot} effect={effect} />
          {effect && <EffectSettings slot={slot} effect={effect} />}
        </div>
        {send && <StripView key={slot} strip={returnStrip(slot)} />}
      </div>
      {choosing && <EffectChooser slot={slot} current={effect} onClose={() => setChoosing(false)} />}
    </div>
  );
}
