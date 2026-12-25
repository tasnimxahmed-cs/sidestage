import { useState } from "react";
import { fileDesk, useFile } from "../lib/files";
import { DeskContext, mixer } from "../lib/store";
import { channels, type Strip } from "../lib/strips";
import { Toggle } from "../ui/controls";
import { Guard } from "../ui/guard";
import { PaSoloBar } from "../ui/pa-solo";
import { UndoButtons } from "../ui/undo";
import { ChannelView } from "./channel";
import { FxView } from "./fx";
import { MixerView, START_PLACE } from "./mixer";
import { RoutingView } from "./routing";

type View = "mixer" | "channel" | "fx" | "routing";
const VIEWS: { id: View; label: string }[] = [
  { id: "mixer", label: "Mixer" },
  { id: "channel", label: "Channel" },
  { id: "fx", label: "FX" },
  { id: "routing", label: "Routing" },
];

/** The normal views, on a file. Nothing here can reach the mixer. */
export function EditView({ onDone, connected, lost }: { onDone(): void; connected: boolean; lost: boolean }) {
  const { info } = useFile();
  const [view, setView] = useState<View>("mixer");
  const [strip, setStrip] = useState<Strip>(channels[0]!);
  const [slot, setSlot] = useState(1);
  const [place, setPlace] = useState(START_PLACE);
  const [problem, setProblem] = useState<string>();
  if (!info) return null;
  const scene = info.kind === "scene";
  const open = (opened: Strip) => {
    setStrip(opened);
    setView("channel");
  };
  const save = async (ask: boolean) => {
    setProblem(undefined);
    try {
      await fileDesk().save(ask);
    } catch (error) {
      setProblem(String(error));
    }
  };
  return (
    <DeskContext value={fileDesk().desk}>
      <div className="app app-editing">
        <header className="topbar">
          <div className="edit-name">
            <strong title={info.name}>{info.name}</strong>
            <span className="quiet">{info.changed ? "Not Saved" : "Saved"}</span>
          </div>
          <UndoButtons />
          {scene && (
            <nav className="segments segments-main" aria-label="Views">
              {VIEWS.map((v) => (
                <button key={v.id} className="segment" aria-current={v.id === view} onClick={() => setView(v.id)}>
                  {v.label}
                </button>
              ))}
            </nav>
          )}
          <div className="topbar-end">
            {scene && (
              <>
                <span className="topbar-label">Mute Groups</span>
                {[1, 2, 3, 4].map((n) => (
                  <Toggle key={n} address={`/config/mute/${n}`} tone="mute" label={`Mute Group ${n}`}>
                    {n}
                  </Toggle>
                ))}
              </>
            )}
            <button className="toggle" disabled={!info.changed} onClick={() => void save(false)}>
              Save
            </button>
            <button className="toggle" onClick={() => void save(true)}>
              Save As
            </button>
            <button className="toggle edit-done" onClick={onDone}>
              Done
            </button>
          </div>
        </header>
        <p className="edit-note">You are editing a file. The mixer does not change.</p>
        {lost && (
          <div className="lost" role="alert">
            <strong>Lost contact with the mixer.</strong> Your file is not affected. Reconnecting…
          </div>
        )}
        {connected && !lost && (
          <DeskContext value={mixer()}>
            <PaSoloBar />
          </DeskContext>
        )}
        {problem && (
          <p className="problem edit-problem" role="alert">
            {problem}
          </p>
        )}
        <main className="view">
          <Guard key={view} what="This View" hint="Your file is still open, and Save still works.">
            {!scene ? (
              <ChannelView strip={channels[0]!} />
            ) : view === "channel" ? (
              <ChannelView
                strip={strip}
                onPick={setStrip}
                onFx={(opened) => {
                  setSlot(opened);
                  setView("fx");
                }}
              />
            ) : view === "fx" ? (
              <FxView slot={slot} onPick={setSlot} />
            ) : view === "routing" ? (
              <RoutingView onOpen={open} />
            ) : (
              <MixerView place={place} onPlace={setPlace} onOpen={open} />
            )}
          </Guard>
        </main>
      </div>
    </DeskContext>
  );
}
