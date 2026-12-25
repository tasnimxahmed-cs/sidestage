import { memo, useCallback, useState, useSyncExternalStore } from "react";
import { useDesk } from "../lib/store";
import { canSend, dcas, groupBits, hasGroups, sendLevel, type Strip } from "../lib/strips";
import { Confirm, Fader, LevelReadout, Meter, PanSlider, StepButton, Toggle, useStripColor, useStripName } from "./controls";
import { EqThumbnail } from "./eq";
import { Identity } from "./identity";

const GROUPS = [1, 2, 3, 4];
const muteGroup = (n: number) => `/config/mute/${n}`;

/** The mute group or muted DCA that keeps a strip silent, so that nobody searches for the reason. */
function useSilencedBy(strip: Strip): string {
  const desk = useDesk();
  const subscribe = useCallback(
    (listener: () => void) => {
      if (!hasGroups(strip)) return () => {};
      const addresses = [groupBits(strip, "mute"), groupBits(strip, "dca"), ...GROUPS.map(muteGroup), ...dcas.map((d) => d.on)];
      const stops = addresses.map((address) => desk.subscribe(address, listener));
      return () => stops.forEach((stop) => stop());
    },
    [desk, strip],
  );
  return useSyncExternalStore(subscribe, () => {
    if (!hasGroups(strip)) return "";
    const isIn = (kind: "dca" | "mute", n: number) => (Number(desk.get(groupBits(strip, kind)) ?? 0) & (1 << (n - 1))) !== 0;
    const group = GROUPS.find((n) => desk.get(muteGroup(n)) === 1 && isIn("mute", n));
    if (group) return `Group ${group}`;
    const dca = GROUPS.find((n) => desk.get(dcas[n - 1]!.on) === 0 && isIn("dca", n));
    return dca ? `DCA ${dca}` : "";
  });
}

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
  const silencedBy = useSilencedBy(strip);

  return (
    <section className={`strip strip-${strip.kind}`} data-sending={sending} data-silenced={silencedBy !== ""} aria-label={name}>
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
        <Toggle address={strip.on} tone="mute" inverted label={`Mute ${name}${silencedBy && `, silent because of ${silencedBy}`}`}>
          {silencedBy ? (
            <>
              <span className="group-long">{silencedBy}</span>
              <span className="group-short">{silencedBy.replace(/^(.)\w+ /, "$1")}</span>
            </>
          ) : (
            "Mute"
          )}
        </Toggle>
      </div>
    </section>
  );
});
