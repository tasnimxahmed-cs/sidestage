import { useState } from "react";
import { COMP_RATIOS, EQ_TYPES, GATE_MODES, dbToFader, scales } from "../lib/scale";
import { canInsert, insertSlot, slotOfReturn, useEffectIn } from "../lib/effects";
import { listens } from "../lib/routing";
import { useHasSound, useKnown, useNumber } from "../lib/store";
import {
  FX_SEND_TAPS,
  SEND_TAPS,
  buses,
  canSend,
  dcas,
  fxSends,
  groupBits,
  hasGroups,
  headamp,
  lineIn,
  sections,
  sendLevel,
  sendTap,
  sendTargets,
  type Strip,
} from "../lib/strips";
import { Assign } from "../ui/assign";
import { Choice, GroupToggle, Menu, ParamSlider, Reduction, Toggle, useStripColor, useStripName } from "../ui/controls";
import { EqGraph } from "../ui/eq";
import { Identity } from "../ui/identity";
import { InsertCard, MainSettings } from "../ui/effect";
import { InputMenu, SourceSwitch, UsbMenu } from "../ui/source";
import { StripView } from "../ui/strip";

function PickerItem({ strip, active, onPick }: { strip: Strip; active: boolean; onPick(strip: Strip): void }) {
  const name = useStripName(strip);
  const color = useStripColor(strip);
  return (
    <button className="picker-item" aria-current={active} onClick={() => onPick(strip)}>
      <span className={`picker-dot ${color}`} />
      <span className="picker-name">{name}</span>
    </button>
  );
}

const LINE_UNITY = scales.lineGain.toPosition(0);
const USB_UNITY = scales.usbTrim.toPosition(0);

/** What a strip listens to, and how loud that comes in. Only the source in use shows its level. */
function InputCard({ strip }: { strip: Strip }) {
  const at = listens(strip);
  const socket = useNumber(at.input ?? "") + 1;
  // A channel strip file does not say which input it is for, so it holds no gain either.
  const patched = useKnown(at.input ?? at.usbReturn);
  const usb = useNumber(at.usb) === 1;
  const channel = strip.kind === "channel";
  const isMic = channel && socket <= 16;
  const sockets = !patched ? [] : channel ? (socket <= 18 ? [socket] : []) : strip === lineIn ? [17, 18] : [];
  return (
    <section className="card">
      <header>
        <h2>Input</h2>
        <SourceSwitch strip={strip} />
      </header>
      {patched && channel && (
        <div className="choice">
          <span className="param-label">Mic/Line Input</span>
          <InputMenu strip={strip} />
        </div>
      )}
      {patched && (
        <div className="choice">
          <span className="param-label">USB Return</span>
          <UsbMenu strip={strip} />
        </div>
      )}
      {usb ? (
        <ParamSlider address={at.usbTrim} label="USB Trim" scale={scales.usbTrim} neutral={USB_UNITY} buttons />
      ) : (
        sockets.map((n) => (
          <ParamSlider
            key={n}
            address={`${headamp(n)}/gain`}
            label={channel ? "Gain" : n === 17 ? "Trim 17 (Left)" : "Trim 18 (Right)"}
            scale={n <= 16 ? scales.micGain : scales.lineGain}
            neutral={n <= 16 ? undefined : LINE_UNITY}
            buttons
          />
        ))
      )}
      {channel && (
        <>
          <ParamSlider address={`${strip.base}/preamp/hpf`} label="Low Cut Frequency" scale={scales.lowCut} />
          <div className="card-toggles">
            <Toggle address={`${strip.base}/preamp/hpon`}>Low Cut</Toggle>
            <Toggle address={`${strip.base}/preamp/invert`}>Flip Polarity</Toggle>
            {patched && isMic && (
              <Toggle address={`${headamp(socket)}/phantom`} tone="mute" confirm={{ title: "Change 48 V Phantom Power?", note: "Mute the channel first, because it can pop loudly." }}>
                48 V
              </Toggle>
            )}
          </div>
        </>
      )}
    </section>
  );
}

const GATE_MARKS = [0, 10, 20, 40, 60];
const COMP_MARKS = [0, 3, 6, 12, 18, 24];

function GateCard({ strip }: { strip: Strip }) {
  const base = `${strip.base}/gate`;
  const heard = useHasSound();
  return (
    <section className="card">
      <header>
        <h2>Gate</h2>
        <Toggle address={`${base}/on`} label="Gate On" />
      </header>
      {heard && strip.gateMeter !== undefined && <Reduction index={strip.gateMeter} marks={GATE_MARKS} />}
      <ParamSlider address={`${base}/thr`} label="Threshold" scale={scales.gateThreshold} />
      <ParamSlider address={`${base}/range`} label="Range" scale={scales.gateRange} />
      <ParamSlider address={`${base}/attack`} label="Attack" scale={scales.attack} />
      <ParamSlider address={`${base}/hold`} label="Hold" scale={scales.hold} />
      <ParamSlider address={`${base}/release`} label="Release" scale={scales.release} />
      <Choice address={`${base}/mode`} label="Type" options={GATE_MODES} />
    </section>
  );
}

function CompressorCard({ strip }: { strip: Strip }) {
  const base = `${strip.base}/dyn`;
  const heard = useHasSound();
  return (
    <section className="card">
      <header>
        <h2>Compressor</h2>
        <Toggle address={`${base}/on`} label="Compressor On" />
      </header>
      {heard && strip.compMeter !== undefined && <Reduction index={strip.compMeter} marks={COMP_MARKS} />}
      <ParamSlider address={`${base}/thr`} label="Threshold" scale={scales.compThreshold} />
      <ParamSlider address={`${base}/mgain`} label="Makeup Gain" scale={scales.compMakeup} neutral={0} />
      <ParamSlider address={`${base}/attack`} label="Attack" scale={scales.attack} />
      <ParamSlider address={`${base}/release`} label="Release" scale={scales.release} />
      <ParamSlider address={`${base}/knee`} label="Knee" scale={scales.compKnee} />
      <ParamSlider address={`${base}/mix`} label="Mix" scale={scales.percent} />
      <Choice address={`${base}/ratio`} label="Ratio" options={COMP_RATIOS.map((r) => `${r}:1`)} />
    </section>
  );
}

/** Whether a send follows the fader, the EQ, or neither. */
function TapChoice({ address, label, options }: { address: string; label: string; options: string[] }) {
  if (!useKnown(address)) return null;
  return (
    <Menu
      className="tap"
      address={address}
      label={`${label} takes its sound from`}
      title="Where this send takes its sound from"
      options={options}
    />
  );
}

function SendRow({ strip, target, send }: { strip: Strip; target: Strip; send: string }) {
  const name = useStripName(target);
  return (
    <ParamSlider address={sendLevel(strip, send)} label={name} scale={scales.level} neutral={dbToFader(0)}>
      <TapChoice address={sendTap(strip, send)} label={name} options={SEND_TAPS} />
    </ParamSlider>
  );
}

/** An FX send, unless that effect is an insert and hears nothing from it. */
function FxSendRow({ strip, slot, send }: { strip: Strip; slot: number; send: string }) {
  const name = useStripName(fxSends[slot - 1]!);
  const effect = useEffectIn(slot);
  const insert = useNumber(`/fx/${slot}/insert`) === 1;
  if (insert) return <p className="card-note">FX {slot} ({effect?.name}) is an insert.</p>;
  return (
    <ParamSlider address={sendLevel(strip, send)} label={name} scale={scales.level} neutral={dbToFader(0)}>
      <TapChoice address={sendTap(strip, send)} label={name} options={FX_SEND_TAPS} />
    </ParamSlider>
  );
}

function SendCards({ strip }: { strip: Strip }) {
  return (
    <>
      <section className="card">
        <header>
          <h2>FX Sends</h2>
        </header>
        {sendTargets.slice(buses.length).map(({ send }, i) => (
          <FxSendRow key={send} strip={strip} slot={i + 1} send={send} />
        ))}
      </section>
      <section className="card">
        <header>
          <h2>Bus Sends</h2>
        </header>
        {sendTargets.slice(0, buses.length).map((t) => (
          <SendRow key={t.send} strip={strip} target={t.strip} send={t.send} />
        ))}
      </section>
    </>
  );
}

function DcaToggle({ strip, dca, group }: { strip: Strip; dca: Strip; group: number }) {
  const name = useStripName(dca);
  return (
    <GroupToggle address={groupBits(strip, "dca")} group={group}>
      {name}
    </GroupToggle>
  );
}

function GroupsCard({ strip }: { strip: Strip }) {
  return (
    <section className="card">
      <header>
        <h2>Groups</h2>
      </header>
      <span className="param-label">DCAs</span>
      <div className="group-toggles">
        {dcas.map((dca, i) => (
          <DcaToggle key={dca.id} strip={strip} dca={dca} group={i + 1} />
        ))}
      </div>
      <span className="param-label">Mute Groups</span>
      <div className="group-toggles group-toggles-numbers">
        {[1, 2, 3, 4].map((group) => (
          <GroupToggle key={group} address={groupBits(strip, "mute")} group={group} tone="mute" label={`Mute Group ${group}`}>
            {group}
          </GroupToggle>
        ))}
      </div>
    </section>
  );
}

/** On an FX return: the effect that is heard there. */
function ReturnCard({ slot, onFx }: { slot: number; onFx?(slot: number): void }) {
  const effect = useEffectIn(slot);
  return (
    <section className="card">
      <header>
        <h2>{effect?.name ?? "Effect"}</h2>
      </header>
      <MainSettings place={{ slot, side: "Both" }} onFx={onFx} />
    </section>
  );
}

function EqCard({ strip }: { strip: Strip }) {
  const [chosen, setChosen] = useState(0);
  const band = Math.min(chosen, strip.eqBands - 1);
  const base = `${strip.base}/eq/${band + 1}`;
  const graphic = useNumber(`${strip.base}/eq/mode`) !== 0;
  return (
    <section className="card card-eq">
      <header>
        <h2>EQ</h2>
        <Toggle address={`${strip.base}/eq/on`} label="EQ On" />
        {graphic && (
          <span className="card-note">Set to graphic EQ on the mixer, so these bands are not in use.</span>
        )}
      </header>
      <EqGraph strip={strip} selected={band} onSelect={setChosen} />
      <div className="eq-band">
        <Choice address={`${base}/type`} label={`Band ${band + 1}`} options={EQ_TYPES} />
        <ParamSlider address={`${base}/f`} label="Frequency" scale={scales.eqFrequency} />
        <ParamSlider address={`${base}/g`} label="Gain" scale={scales.eqGain} centered />
        <ParamSlider address={`${base}/q`} label="Width (Q)" scale={scales.eqQ} />
      </div>
    </section>
  );
}

export function ChannelView({
  strip,
  assign = false,
  onPick,
  onFx,
}: {
  strip: Strip;
  /** Offers the library of strips. Not for a file: loading goes to the mixer. */
  assign?: boolean;
  /** Left out for a preset, which has only one channel. */
  onPick?(strip: Strip): void;
  /** Opens a slot in the FX view. */
  onFx?(slot: number): void;
}) {
  const hasInsert = useKnown(insertSlot(strip));
  const grouped = useKnown(groupBits(strip, "dca"));
  const returned = slotOfReturn(strip);
  const hasSends = useKnown(sendLevel(strip, "01"));
  return (
    <div className="channel">
      {onPick && (
        <nav className="picker" aria-label="Channels">
          {sections.map(({ label, strips }) => (
            <section key={label} className="picker-section" aria-label={label}>
              <h2>{label}</h2>
              {strips.map((s) => (
                <PickerItem key={s.id} strip={s} active={s.id === strip.id} onPick={onPick} />
              ))}
            </section>
          ))}
        </nav>
      )}
      <div className="channel-detail" key={strip.id}>
        {assign && strip.kind === "channel" && <Assign strip={strip} />}
        <Identity strip={strip} />
        <EqCard strip={strip} />
        {(strip.kind === "channel" || strip.kind === "return") && <InputCard strip={strip} />}
        {strip.kind === "channel" && <GateCard strip={strip} />}
        {strip.compMeter !== undefined && <CompressorCard strip={strip} />}
        {hasGroups(strip) && (onPick || grouped) && <GroupsCard strip={strip} />}
        {canInsert(strip) && (onPick || hasInsert) && <InsertCard strip={strip} onFx={onFx} />}
        {returned && <ReturnCard slot={returned} onFx={onFx} />}
        {canSend(strip) && (onPick || hasSends) && (
          <SendCards strip={strip} />
        )}
      </div>
      {onPick && <StripView key={`${strip.id} fader`} strip={strip} />}
    </div>
  );
}
