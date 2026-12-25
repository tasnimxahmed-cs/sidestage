import { useState } from "react";
import { useFile } from "../lib/files";
import { paSolo, usePaSolo, useSoloedInputs } from "../lib/pa-solo";
import { mixer, useStatus } from "../lib/store";
import { nameOf, type Strip } from "../lib/strips";
import { Confirm, useEditable } from "./controls";

const label = (strip: Strip) => String(mixer().get(nameOf(strip)) || strip.fallback);

const POINTS = ["Before the Fader", "After the Fader"];
/** Channels and buses have a setting each. Here they go together. */
const SOLO_POINT = ["/config/solo/chmode", "/config/solo/busmode"];

/** Turning it on asks first. Turning it off never does. */
export function PaSoloButton() {
  const { on } = usePaSolo();
  // The inputs have all been read by then.
  const { sync } = useStatus();
  const editable = useEditable();
  const soloed = useSoloedInputs();
  const { sending } = useFile();
  const [asking, setAsking] = useState(false);
  // After the fader, so that the headphones match what the room hears.
  const [point, setPoint] = useState(1);
  const turnOn = () => {
    for (const address of SOLO_POINT) mixer().setQuietly(address, point);
    paSolo().turnOn();
  };
  return (
    <>
      <button
        className="toggle toggle-solo"
        aria-pressed={on}
        disabled={!editable || (!on && (sync < 1 || sending))}
        onClick={() => (on ? paSolo().turnOff() : setAsking(true))}
        aria-label="Solo in PA"
        title="Solo in PA"
      >
        <span className="toggle-extra">Solo in </span>PA
      </button>
      {asking && (
        <Confirm
          title="Let Solo Silence the PA?"
          action="Turn On"
          onConfirm={turnOn}
          onClose={() => setAsking(false)}
        >
          <p>
            Until you turn it off, soloing an input mutes every other input, in the speakers and in the monitors. FX
            returns stay on.
          </p>
          {soloed.length > 0 && (
            <p>
              <strong>{soloed.map(label).join(", ")}</strong> {soloed.length > 1 ? "are" : "is"} soloed now, so the rest
              goes silent at once.
            </p>
          )}
          <div className="field">
            Headphones Hear Solo
            <div className="segments" role="group" aria-label="Headphones Hear Solo">
              {POINTS.map((text, i) => (
                <button key={text} type="button" className="segment" aria-pressed={point === i} onClick={() => setPoint(i)}>
                  {text}
                </button>
              ))}
            </div>
          </div>
        </Confirm>
      )}
    </>
  );
}

/** Always in sight while strips are muted because of Solo. */
export function PaSoloBar() {
  const { on, muted } = usePaSolo();
  const soloed = useSoloedInputs();
  const editable = useEditable();
  if (!on && !muted.length) return null;
  const strips = muted.length === 1 ? "1 input is" : `${muted.length} inputs are`;
  return (
    <div className="solo-bar" role="status">
      <span>
        <strong>{on ? "Solo in PA is on. " : `${strips} still muted from Solo in PA. `}</strong>
        {on && (soloed.length ? `Soloed: ${soloed.map(label).join(", ")}. All other inputs are muted.` : "Solo an input to mute all others.")}
      </span>
      {!on && (
        <button className="toggle" onClick={() => paSolo().leaveMuted()}>
          Leave Muted
        </button>
      )}
      <button className="toggle" disabled={!editable} onClick={() => paSolo().turnOff()}>
        {on ? "Turn Off" : "Unmute"}
      </button>
    </div>
  );
}
