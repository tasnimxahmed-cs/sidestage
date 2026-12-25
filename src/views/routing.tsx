import { useMemo, useState } from "react";
import { slotOfReturn, useEffectIn } from "../lib/effects";
import {
  LISTENERS,
  MAIN_OUT,
  MAIN_SOURCES,
  PHONES,
  POINTS,
  SOURCES,
  SOURCE_NAMES,
  USB_SOURCES,
  listens,
  outputs,
  setups,
  sourceLabel,
  type Setup,
} from "../lib/routing";
import { useDesk, useHasSound, useNumber, useTexts } from "../lib/store";
import { lineIn, type Strip } from "../lib/strips";
import { Confirm, Menu, useEditable, useStripColor, useStripName } from "../ui/controls";
import { InputMenu, SourceSwitch, UsbMenu } from "../ui/source";

type Page = keyof typeof setups;
const PAGES: { id: Page; label: string }[] = [
  { id: "inputs", label: "Inputs" },
  { id: "outputs", label: "Outputs" },
  { id: "usb", label: "USB Sends" },
  { id: "p16", label: "Ultranet" },
];

function InputRow({ strip, onOpen }: { strip: Strip; onOpen(strip: Strip): void }) {
  const name = useStripName(strip);
  const color = useStripColor(strip);
  const slot = slotOfReturn(strip);
  const effect = useEffectIn(slot ?? 1);
  const usb = useNumber(listens(strip).usb) === 1;
  return (
    <div className="route route-input" data-usb={usb}>
      <button className="picker-item" title={`Open ${name}`} onClick={() => onOpen(strip)}>
        <span className="route-number">{slot ? `FX ${slot}` : strip === lineIn ? "17/18" : strip.fallback}</span>
        <span className={`picker-dot ${color}`} />
        <span className="picker-name">{name}</span>
      </button>
      <SourceSwitch strip={strip} />
      <div className="route-own">
        {strip.kind === "channel" ? <InputMenu strip={strip} /> : <span>{slot ? effect?.name : "Line 17/18"}</span>}
      </div>
      <div className="route-usb">
        <UsbMenu strip={strip} />
      </div>
    </div>
  );
}

const GROUPS = SOURCES.map((source) => source.group);

/** Speakers and in-ears hang on these, so a change is never one slip away. */
function useCarefully(output: string) {
  const heard = useHasSound();
  const [question, setQuestion] = useState<{ to: string; apply(): void }>();
  const change = (to: string, apply: () => void) => (heard ? setQuestion({ to, apply }) : apply());
  const dialog = question && (
    <Confirm title={`Change ${output}?`} action="Change" onConfirm={question.apply} onClose={() => setQuestion(undefined)}>
      <p>{question.to}</p>
      <p className="quiet">It changes at once. Turn down the speakers or in-ears on it first.</p>
    </Confirm>
  );
  return { change, dialog };
}

function OutputRow({ base, label, sources, careful = false }: {
  base: string;
  label: string;
  sources: typeof SOURCES;
  careful?: boolean;
}) {
  const desk = useDesk();
  const names = useTexts(SOURCE_NAMES);
  const options = sources.map((source, i) => sourceLabel(source, names[i]));
  const { change, dialog } = useCarefully(label);
  const pick = (address: string, words: string) => (value: number) => {
    const apply = () => desk.set(address, value);
    if (careful) change(words.replace("*", (address.endsWith("/src") ? options : POINTS)[value]!), apply);
    else apply();
  };
  return (
    <div className="route">
      <span className="route-name">{label}</span>
      <Menu
        address={`${base}/src`}
        label={`${label} Source`}
        options={options}
        groups={GROUPS}
        onPick={pick(`${base}/src`, "It will play *.")}
      />
      <Menu
        address={`${base}/pos`}
        label={`${label} Taken From`}
        options={POINTS}
        onPick={pick(`${base}/pos`, "Its sound will be taken from: *.")}
      />
      {dialog}
    </div>
  );
}

function MainRow({ address, label, careful = false }: { address: string; label: string; careful?: boolean }) {
  const desk = useDesk();
  const { change, dialog } = useCarefully(label);
  return (
    <div className="route">
      <span className="route-name">{label}</span>
      <Menu
        address={address}
        label={`${label} Source`}
        options={MAIN_SOURCES}
        onPick={(value) => {
          const apply = () => desk.set(address, value);
          if (careful) change(`It will play ${MAIN_SOURCES[value]}.`, apply);
          else apply();
        }}
      />
      {dialog}
    </div>
  );
}

function SetupButton({ setup, speakers }: { setup: Setup; speakers: boolean }) {
  const desk = useDesk();
  const heard = useHasSound();
  const addresses = useMemo(() => setup.values.map(([address]) => address), [setup]);
  const now = useTexts(addresses);
  const editable = useEditable() && now.every((value) => value !== "");
  const [asking, setAsking] = useState(false);
  const different = setup.values.filter(([, value], i) => now[i] !== String(value));
  const active = editable && !different.length;
  return (
    <>
      <button className="toggle" aria-pressed={active} disabled={!editable} onClick={() => !active && setAsking(true)}>
        {setup.label}
      </button>
      {asking && (
        <Confirm
          title={`Set Up “${setup.label}”?`}
          action="Change"
          onConfirm={() => different.forEach(([address, value]) => desk.set(address, value))}
          onClose={() => setAsking(false)}
        >
          <p>{setup.note}</p>
          {heard && speakers && <p className="quiet">It changes at once. Turn down the speakers and in-ears first.</p>}
        </Confirm>
      )}
    </>
  );
}

/** What is connected to what: the pages of X AIR Edit's In/Out window. */
export function RoutingView({ onOpen }: { onOpen(strip: Strip): void }) {
  const [page, setPage] = useState<Page>("inputs");
  return (
    <div className="routing">
      <div className="routing-bar">
        <div className="segments" role="group" aria-label="What to Connect">
          {PAGES.map(({ id, label }) => (
            <button key={id} className="segment" aria-pressed={id === page} onClick={() => setPage(id)}>
              {label}
            </button>
          ))}
        </div>
        <div className="routing-setups" role="group" aria-label="Set the Whole Page">
          {setups[page].map((setup) => (
            <SetupButton key={`${page} ${setup.label}`} setup={setup} speakers={page === "inputs" || page === "outputs"} />
          ))}
        </div>
      </div>
      <div className="routing-body" key={page}>
        <div className={page === "inputs" ? "routes routes-inputs" : "routes"}>
          {page === "inputs" && LISTENERS.map((strip) => <InputRow key={strip.id} strip={strip} onOpen={onOpen} />)}
          {page === "outputs" && (
            <>
              <MainRow address={MAIN_OUT} label="Main Out" careful />
              <MainRow address={PHONES} label="Phones" />
              {outputs.aux.map((base, i) => (
                <OutputRow key={base} base={base} label={`Aux ${i + 1}`} sources={SOURCES} careful />
              ))}
            </>
          )}
          {page === "usb" &&
            outputs.usb.map((base, i) => <OutputRow key={base} base={base} label={`USB ${i + 1}`} sources={USB_SOURCES} />)}
          {page === "p16" &&
            outputs.p16.map((base, i) => <OutputRow key={base} base={base} label={`Ultranet ${i + 1}`} sources={SOURCES} />)}
        </div>
      </div>
    </div>
  );
}
