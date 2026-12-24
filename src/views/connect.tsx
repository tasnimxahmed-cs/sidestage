import { useCallback, useEffect, useState, type FormEvent } from "react";
import { fileDesk, useFile } from "../lib/files";
import { recall, remember } from "../lib/prefs";
import { mixer, useStatus } from "../lib/store";
import type { MixerInfo } from "../lib/types";

export function ConnectView({ onEdit }: { onEdit(): void }) {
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
  const openFile = async () => {
    setProblem(undefined);
    try {
      if (file.info || (await fileDesk().open())) onEdit();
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
      <div className="connect-panel">
        <h1>Connect to your mixer</h1>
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
          Search again
        </button>
        <form className="connect-manual" onSubmit={submit}>
          <label className="field">
            Mixer address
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
          Try it with a demo mixer
        </button>
        <div className="connect-file">
          <h2>Work without a mixer</h2>
          <button className="button" onClick={openFile} disabled={busy}>
            {file.info ? `Continue with ${file.info.name}` : "Open a scene or preset"}
          </button>
        </div>
      </div>
    </main>
  );
}
