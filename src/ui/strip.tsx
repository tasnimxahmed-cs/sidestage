import { memo, useState } from "react";
import { canSend, sendLevel, type Strip } from "../lib/strips";
import { Confirm, Fader, LevelReadout, Meter, PanSlider, StepButton, Toggle, useStripColor, useStripName } from "./controls";
import { EqThumbnail } from "./eq";
import { Identity } from "./identity";

export const StripView = memo(function StripView({
  strip,
  send,
  onOpen,
}: {
  strip: Strip;
  /** When set, the fader controls how much of this strip goes to that send. */
  send?: string;
  onOpen?(strip: Strip): void;
}) {
  const name = useStripName(strip);
  const color = useStripColor(strip);
  const sending = send !== undefined && canSend(strip);
  const address = sending ? sendLevel(strip, send) : strip.fader;
  const openable = onOpen && strip.eqBands > 0;
  // DCAs and FX sends have no page of their own to rename them on.
  const [naming, setNaming] = useState(false);

  return (
    <section className={`strip strip-${strip.kind}`} data-sending={sending} aria-label={name}>
      {openable ? (
        <button className={`strip-name ${color}`} onClick={() => onOpen(strip)} title={`Open ${name}`}>
          <span>{name}</span>
        </button>
      ) : strip.eqBands === 0 ? (
        <button className={`strip-name ${color}`} onClick={() => setNaming(true)} title="Name and Color">
          <span>{name}</span>
        </button>
      ) : (
        <div className={`strip-name ${color}`}>
          <span>{name}</span>
        </div>
      )}
      {naming && (
        <Confirm title={strip.fallback} action="Done" onClose={() => setNaming(false)}>
          <Identity strip={strip} />
        </Confirm>
      )}
      {openable && (
        <button className="strip-eq" onClick={() => onOpen(strip)} aria-label={`Open ${name}'s EQ`}>
          <EqThumbnail strip={strip} />
        </button>
      )}
      {strip.pan && <PanSlider address={strip.pan} label={name} />}
      <div className="lane">
        <Fader address={address} label={sending ? `${name} send` : name} />
        <div className="lane-meters">
          {strip.compMeter !== undefined && <Meter packet={6} index={strip.compMeter} reduction />}
          {strip.meters.map((index) => (
            <Meter key={index} packet={1} index={index} />
          ))}
        </div>
      </div>
      <div className="strip-level">
        <StepButton address={address} label={name} direction={-1} />
        <LevelReadout address={address} label={name} />
        <StepButton address={address} label={name} direction={1} />
      </div>
      <div className="strip-buttons">
        <Toggle address={strip.solo} tone="solo" label={`Solo ${name}`}>
          Solo
        </Toggle>
        <Toggle address={strip.on} tone="mute" inverted label={`Mute ${name}`}>
          Mute
        </Toggle>
      </div>
    </section>
  );
});
