import { useEffect, useState } from "react";
import { phoneRemote, useRemote } from "../lib/remote";
import type { Invitation } from "../lib/types";
import { Confirm } from "./controls";

/** Empty squares around the picture, without which a camera does not find it. */
const MARGIN = 3;
const LOOK_MS = 1000;

const phonesText = (phones: number) => (phones === 0 ? "No phone connected yet" : phones === 1 ? "1 phone connected" : `${phones} phones connected`);

function Invite({ address, code, picture, phones }: Invitation) {
  if (!address) return <p className="problem">This computer is not on a network, so a phone cannot reach it.</p>;
  const side = (picture?.size ?? 0) + 2 * MARGIN;
  return (
    <div className="remote-invite">
      {picture && (
        <svg className="remote-picture" viewBox={`${-MARGIN} ${-MARGIN} ${side} ${side}`} role="img" aria-label="QR Code for the Phone">
          <path d={picture.path} shapeRendering="crispEdges" />
        </svg>
      )}
      <div className="remote-steps">
        <p>Scan this with the phone’s camera. The phone must be on the same network as this computer.</p>
        <dl>
          <dt>Or Open</dt>
          <dd>{address}</dd>
          <dt>Code</dt>
          <dd className="remote-code">{`${code.slice(0, 4)} ${code.slice(4)}`}</dd>
        </dl>
        <p className="remote-phones" data-any={phones > 0} role="status">
          <span className="status-light" />
          {phonesText(phones)}
        </p>
      </div>
      <ul className="quiet">
        <li>The page does not open? Allow Sidestage in this computer’s firewall.</li>
        <li>iPhone: set Display &amp; Brightness › Auto-Lock to Never for the show.</li>
        <li>Keep this computer awake, with its lid open.</li>
      </ul>
    </div>
  );
}

function RemoteDialog({ onClose }: { onClose(): void }) {
  const { invitation, problem } = useRemote();
  const [turning, setTurning] = useState(false);
  const on = invitation !== undefined;
  useEffect(() => {
    if (!on) return;
    const timer = setInterval(() => void phoneRemote().look(), LOOK_MS);
    return () => clearInterval(timer);
  }, [on]);
  const turn = async () => {
    setTurning(true);
    await phoneRemote().turn(!on);
    setTurning(false);
  };
  return (
    <Confirm title="Phone Remote" action="Done" onClose={onClose}>
      {invitation ? (
        <Invite {...invitation} />
      ) : (
        <p>Shows the song on your phone, with Next and Previous. It can change nothing else. It stays on until you turn it off or close Sidestage.</p>
      )}
      {problem && <p className="problem" role="alert">{problem}</p>}
      <button type="button" className="button remote-switch" disabled={turning} onClick={() => void turn()}>
        {on ? "Turn Off" : "Turn On"}
      </button>
    </Confirm>
  );
}

export function RemoteButton() {
  const on = useRemote().invitation !== undefined;
  const [open, setOpen] = useState(false);
  return (
    <>
      <button className="button remote-button" data-active={on} onClick={() => setOpen(true)} aria-label={on ? "Phone Remote, On" : "Phone Remote"}>
        Phone<span className="remote-button-extra"> Remote</span>
      </button>
      {open && <RemoteDialog onClose={() => setOpen(false)} />}
    </>
  );
}
