import { useState } from "react";
import { INPUTS, USB_PAIRS, USB_RETURNS, listens, ownSource, sourceWarning } from "../lib/routing";
import { useDesk, useHasSound, useKnown, useNumber } from "../lib/store";
import type { Strip } from "../lib/strips";
import { Confirm, Menu, useEditable, useStripName } from "./controls";

/** Changes what a strip listens to. Asks first if that could suddenly be loud. */
function useSource(strip: Strip) {
  const desk = useDesk();
  const heard = useHasSound();
  const name = useStripName(strip);
  const [question, setQuestion] = useState<{ warning: string; apply(): void }>();
  const at = listens(strip);
  const change = (to: { usb?: number; input?: number }) => {
    const apply = () => {
      if (to.usb !== undefined) desk.set(at.usb, to.usb);
      if (to.input !== undefined && at.input) desk.set(at.input, to.input);
    };
    const warning = heard ? sourceWarning((address) => desk.get(address), strip, to) : undefined;
    if (warning) setQuestion({ warning, apply });
    else apply();
  };
  const dialog = question && (
    <Confirm title={`Change What ${name} Listens To?`} action="Change" onConfirm={question.apply} onClose={() => setQuestion(undefined)}>
      <p className="quiet">{question.warning}</p>
    </Confirm>
  );
  return { at, change, dialog };
}

/** The mixer's own sockets, or USB. */
export function SourceSwitch({ strip }: { strip: Strip }) {
  const { at, change, dialog } = useSource(strip);
  const usb = useNumber(at.usb);
  const known = useKnown(at.usb);
  const editable = useEditable(at.usb);
  return (
    <>
      <div className="segments source-switch" role="group" aria-label={`${strip.fallback} listens to`}>
        {[ownSource(strip), "USB"].map((label, value) => (
          <button
            key={label}
            className="segment"
            aria-pressed={known && usb === value}
            disabled={!editable}
            onClick={() => usb !== value && change({ usb: value })}
          >
            {label}
          </button>
        ))}
      </div>
      {dialog}
    </>
  );
}

/** Which socket on the mixer a channel gets. */
export function InputMenu({ strip }: { strip: Strip }) {
  const { at, change, dialog } = useSource(strip);
  if (!at.input) return null;
  return (
    <>
      <Menu address={at.input} label={`${strip.fallback} Input`} options={INPUTS} onPick={(input) => change({ input })} />
      {dialog}
    </>
  );
}

/** Which of the computer's channels a strip gets. All but the channels are stereo. */
export const UsbMenu = ({ strip }: { strip: Strip }) => (
  <Menu
    address={listens(strip).usbReturn}
    label={`${strip.fallback} USB Return`}
    options={strip.kind === "channel" ? USB_RETURNS : USB_PAIRS}
  />
);
