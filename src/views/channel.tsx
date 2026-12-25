import { useState } from "react";
import { COLORS } from "../lib/describe";
import { COMP_RATIOS, EQ_TYPES, GATE_MODES, dbToFader, scales } from "../lib/scale";
import { useDesk, useKnown, useNumber, useText } from "../lib/store";
import { canSend, colorOf, detailed, headamp, nameOf, sendLevel, sendTargets, type Strip } from "../lib/strips";
import { Choice, Meter, ParamSlider, Toggle, useEditable, useStripColor, useStripName } from "../ui/controls";
import { EqGraph } from "../ui/eq";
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

/** X AIR Edit stops here too. */
const NAME_LIMIT = 12;

function Identity({ strip }: { strip: Strip }) {
  const desk = useDesk();
  const name = useText(nameOf(strip));
  const color = useNumber(colorOf(strip));
  const colored = useKnown(colorOf(strip));
  const editable = useEditable(nameOf(strip));
  const [draft, setDraft] = useState<string>();
  const shown = draft ?? name;
  const full = draft !== undefined && draft.length >= NAME_LIMIT;
  const save = () => {
    if (draft !== undefined && draft !== name) desk.set(nameOf(strip), draft.trim());
    setDraft(undefined);
  };
  return (
    <div className="identity">
      <input
        className="identity-name"
        aria-label="Name"
        placeholder={strip.fallback}
        maxLength={NAME_LIMIT}
        disabled={!editable}
        aria-describedby={full ? "name-limit" : undefined}
        value={shown}
        onChange={(event) => setDraft(event.target.value.replace(/[^\x20-\x7e]/g, ""))}
        onBlur={save}
        onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
      />
      {full && (
        <span id="name-limit" className="card-note" role="status">
          {draft.length} of {NAME_LIMIT}
        </span>
      )}
      <div className="swatches" role="group" aria-label="Color">
        {COLORS.map((label, i) => (
          <button
            key={label}
            className={`swatch label-${i}`}
            aria-label={label}
            title={label}
            aria-pressed={colored && color % 8 === i}
            disabled={!editable}
            onClick={() => desk.set(colorOf(strip), i)}
          />
        ))}
      </div>
    </div>
  );
}

function InputCard({ strip }: { strip: Strip }) {
  const source = useNumber(`${strip.base}/config/insrc`) + 1;
  const isMic = source <= 16;
  // A preset does not say which input it is for, so it holds no gain either.
  const patched = useKnown(`${strip.base}/config/insrc`);
  return (
    <section className="card">
      <header>
        <h2>Input</h2>
        {patched && <span className="card-note">{isMic ? `Mic ${source}` : source <= 18 ? "Line In" : "No Input"}</span>}
      </header>
      {patched && source <= 18 && (
        <ParamSlider
          address={`${headamp(source)}/gain`}
          label="Gain"
          scale={isMic ? scales.micGain : scales.lineGain}
        />
      )}
      <ParamSlider address={`${strip.base}/preamp/hpf`} label="Low Cut Frequency" scale={scales.lowCut} />
      <div className="card-toggles">
        <Toggle address={`${strip.base}/preamp/hpon`}>Low Cut</Toggle>
        <Toggle address={`${strip.base}/preamp/invert`}>Flip Polarity</Toggle>
        {patched && isMic && (
          <Toggle address={`${headamp(source)}/phantom`} tone="mute" confirm={{ title: "Change 48 V Phantom Power?", note: "Mute the channel first, because it can pop loudly." }}>
            48 V
          </Toggle>
        )}
      </div>
    </section>
  );
}

function GateCard({ strip }: { strip: Strip }) {
  const base = `${strip.base}/gate`;
  return (
    <section className="card">
      <header>
        <h2>Gate</h2>
        <Toggle address={`${base}/on`} label="Gate On" />
        {strip.gateMeter !== undefined && <Meter packet={6} index={strip.gateMeter} reduction />}
      </header>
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
  return (
    <section className="card">
      <header>
        <h2>Compressor</h2>
        <Toggle address={`${base}/on`} label="Compressor On" />
        {strip.compMeter !== undefined && <Meter packet={6} index={strip.compMeter} reduction />}
      </header>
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

function SendRow({ strip, target, send }: { strip: Strip; target: Strip; send: string }) {
  const name = useStripName(target);
  return <ParamSlider address={sendLevel(strip, send)} label={name} scale={scales.level} neutral={dbToFader(0)} />;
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
  onPick,
}: {
  strip: Strip;
  /** Left out for a preset, which has only one channel. */
  onPick?(strip: Strip): void;
}) {
  const hasSends = useKnown(sendLevel(strip, "01"));
  return (
    <div className="channel">
      {onPick && (
        <nav className="picker" aria-label="Channels">
          {detailed.map((s) => (
            <PickerItem key={s.id} strip={s} active={s.id === strip.id} onPick={onPick} />
          ))}
        </nav>
      )}
      <div className="channel-detail" key={strip.id}>
        <Identity strip={strip} />
        <EqCard strip={strip} />
        {strip.kind === "channel" && <InputCard strip={strip} />}
        {strip.kind === "channel" && <GateCard strip={strip} />}
        {strip.compMeter !== undefined && <CompressorCard strip={strip} />}
        {canSend(strip) && (onPick || hasSends) && (
          <section className="card">
            <header>
              <h2>Sends</h2>
            </header>
            {sendTargets.map((t) => (
              <SendRow key={t.send} strip={strip} target={t.strip} send={t.send} />
            ))}
          </section>
        )}
      </div>
      {onPick && <StripView key={`${strip.id} fader`} strip={strip} />}
    </div>
  );
}
