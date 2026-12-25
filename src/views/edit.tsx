import { useState } from "react";
import { fileDesk, useFile } from "../lib/files";
import { DeskContext } from "../lib/store";
import { channels, type Strip } from "../lib/strips";
import { Toggle } from "../ui/controls";
import { ChannelView } from "./channel";
import { MixerView, START_PLACE } from "./mixer";

/** The normal views, on a file. Nothing here can reach the mixer. */
export function EditView({ onDone, lost }: { onDone(): void; lost: boolean }) {
  const { info } = useFile();
  const [strip, setStrip] = useState<Strip>();
  const [place, setPlace] = useState(START_PLACE);
  const [problem, setProblem] = useState<string>();
  if (!info) return null;
  const scene = info.kind === "scene";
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
          {scene && (
            <nav className="segments segments-main" aria-label="Views">
              <button className="segment" aria-current={!strip} onClick={() => setStrip(undefined)}>
                Mixer
              </button>
              <button className="segment" aria-current={!!strip} onClick={() => setStrip(strip ?? channels[0])}>
                Channel
              </button>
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
        {problem && (
          <p className="problem edit-problem" role="alert">
            {problem}
          </p>
        )}
        <main className="view">
          {!scene ? (
            <ChannelView strip={channels[0]!} />
          ) : strip ? (
            <ChannelView strip={strip} onPick={setStrip} />
          ) : (
            <MixerView place={place} onPlace={setPlace} onOpen={setStrip} />
          )}
        </main>
      </div>
    </DeskContext>
  );
}
