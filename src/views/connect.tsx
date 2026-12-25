import { version } from "../../package.json";
import { useCallback, useEffect, useState, type FormEvent } from "react";
import { fileDesk, useFile } from "../lib/files";
import { recall, remember } from "../lib/prefs";
import { settings } from "../lib/settings";
import { mixer, useStatus } from "../lib/store";
import type { FileInfo, MixerInfo } from "../lib/types";
import { Logo, RunningLights } from "../ui/brand";
import { GearIcon } from "./settings";

/** Once each time the app starts. Someone who disconnects wants to stay disconnected. */
let mayReconnect = true;

export function ConnectView({ onEdit, onSettings }: { onEdit(): void; onSettings(): void }) {
  const file = useFile();
  const status = useStatus();
  const [found, setFound] = useState<MixerInfo[]>();
  const [ip, setIp] = useState(() => recall("ip") ?? "");
  const [problem, setProblem] = useState<string>();
  const busy = status.phase === "connecting";

  const search = useCallback(async () => {
    setFound(undefined);
    try {
      setFound(await mixer().transport.discover());
    } catch (error) {
      setFound([]);
      setProblem(String(error));
    }
  }, []);
  useEffect(() => void search(), [search]);

  const connect = async (target: { ip: string } | "demo") => {
    setProblem(undefined);
    try {
      await mixer().connect(target);
      if (target !== "demo") remember("ip", target.ip);
    } catch (error) {
      setProblem(String(error));
    }
  };
  useEffect(() => {
    if (!mayReconnect) return;
    mayReconnect = false;
    const last = recall("ip");
    if (last && settings().state.reconnect === "yes") void connect({ ip: last });
  }, []);
  const openFile = async (kind: FileInfo["kind"]) => {
    setProblem(undefined);
    try {
      if (await fileDesk().open(kind)) onEdit();
    } catch (error) {
      setProblem(String(error));
    }
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    void connect({ ip: ip.trim() });
  };

  return (
    <main className="connect">
      <header className="brand">
        <RunningLights />
        <Logo />
        <div className="brand-words">
          <p className="brand-name">Sidestage</p>
          <p className="brand-line">Mix your XR18 from the side of the stage.</p>
        </div>
        <p className="brand-version">Version {version}</p>
      </header>
      <div className="connect-side">
        <div className="connect-panel">
          <div className="connect-title">
            <h1>Connect to Your Mixer</h1>
            <button className="toggle toggle-icon" onClick={onSettings} aria-label="Settings" title="Settings">
              <GearIcon />
            </button>
          </div>
          <div className="connect-found" aria-live="polite">
            {found === undefined && <p className="quiet">Looking on this network…</p>}
            {found?.map((info) => (
              <button key={info.ip} className="connect-mixer" disabled={busy} onClick={() => connect({ ip: info.ip })}>
                <strong>{info.name || info.model}</strong>
                <span>
                  {info.model} at {info.ip}
                </span>
              </button>
            ))}
            {found?.length === 0 && (
              <p className="quiet">
                No mixer found. Check that this computer is on the mixer's network, or enter its address.
              </p>
            )}
          </div>
          <button className="button" onClick={search} disabled={found === undefined || busy}>
            Search Again
          </button>
          <form className="connect-manual" onSubmit={submit}>
            <label className="field">
              Mixer Address
              <input
                value={ip}
                inputMode="decimal"
                placeholder="192.168.1.50"
                onChange={(event) => setIp(event.target.value)}
              />
            </label>
            <button className="button button-primary" disabled={busy || !ip.trim()}>
              {busy ? "Connecting…" : "Connect"}
            </button>
          </form>
          {problem && (
            <p className="problem" role="alert">
              {problem}
            </p>
          )}
          <button className="button button-quiet" onClick={() => connect("demo")} disabled={busy}>
            Try It with a Demo Mixer
          </button>
          <div className="connect-file">
            <h2>Work Without a Mixer</h2>
            {file.info ? (
              <button className="button" onClick={onEdit} disabled={busy}>
                Continue with {file.info.name}
              </button>
            ) : (
              <div className="file-row">
                <button className="button" onClick={() => openFile("scene")} disabled={busy}>
                  Load Scene
                </button>
                <button className="button" onClick={() => openFile("preset")} disabled={busy}>
                  Load Channel Strip
                </button>
              </div>
            )}
          </div>
        </div>
      </div>
    </main>
  );
}
