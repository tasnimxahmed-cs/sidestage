import { useEffect, useState } from "react";
import { clearMeters } from "./lib/meter-loop";
import { recall, remember } from "./lib/prefs";
import { mixer, useAnyOn, useStatus } from "./lib/store";
import { allStrips, channels, type Strip } from "./lib/strips";
import { Toggle, useEditable } from "./ui/controls";
import { ChannelView } from "./views/channel";
import { ConnectView } from "./views/connect";
import { EditView } from "./views/edit";
import { FileView } from "./views/file";
import { MixerView } from "./views/mixer";
import { SnapshotsView } from "./views/snapshots";

const SOLOS = allStrips.map((strip) => strip.solo);

type View = "mixer" | "channel" | "snapshots" | "file";
const VIEWS: { id: View; label: string }[] = [
  { id: "mixer", label: "Mixer" },
  { id: "channel", label: "Channel" },
  { id: "snapshots", label: "Snapshots" },
  { id: "file", label: "File" },
];

function useTheme() {
  const [theme, setTheme] = useState(() => (recall("theme") === "light" ? "light" : "dark"));
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    remember("theme", theme);
  }, [theme]);
  return { theme, flip: () => setTheme(theme === "dark" ? "light" : "dark") };
}

export function App() {
  const status = useStatus();
  const { theme, flip } = useTheme();
  const [view, setView] = useState<View>("mixer");
  const [strip, setStrip] = useState<Strip>(channels[0]!);
  const [editing, setEditing] = useState(false);
  const editable = useEditable();
  const soloed = useAnyOn(SOLOS);
  const lost = status.link === "lost";

  useEffect(() => {
    if (lost || status.phase !== "connected") clearMeters();
  }, [lost, status.phase]);

  const connected = status.phase === "connected";
  if (editing) {
    return (
      <EditView
        lost={connected && lost}
        onDone={() => {
          setEditing(false);
          setView("file");
        }}
      />
    );
  }
  if (!connected) return <ConnectView onEdit={() => setEditing(true)} />;

  return (
    <div className="app">
      <header className="topbar">
        <button
          className="mixer-status"
          data-lost={lost}
          onClick={() => void mixer().disconnect()}
          title="Switch mixer"
        >
          <span className="status-light" />
          <span className="mixer-status-name">{status.info?.name || status.info?.model}</span>
        </button>
        <nav className="segments segments-main" aria-label="Views">
          {VIEWS.map((v) => (
            <button key={v.id} className="segment" aria-current={v.id === view} onClick={() => setView(v.id)}>
              {v.label}
            </button>
          ))}
        </nav>
        <div className="topbar-end">
          <span className="topbar-label">Mute groups</span>
          {[1, 2, 3, 4].map((n) => (
            <Toggle key={n} address={`/config/mute/${n}`} tone="mute" label={`Mute group ${n}`}>
              {n}
            </Toggle>
          ))}
          <button
            className="toggle toggle-solo"
            data-active={soloed}
            disabled={!editable || !soloed}
            onClick={() => mixer().trigger("/-action/clearsolo", 1)}
          >
            Clear solo
          </button>
          <button className="toggle" onClick={flip}>
            {theme === "dark" ? "Light theme" : "Dark theme"}
          </button>
        </div>
        {!lost && status.sync < 1 && (
          <div className="sync" role="progressbar" aria-label="Reading the mixer" aria-valuenow={Math.round(status.sync * 100)}>
            <div style={{ transform: `scaleX(${status.sync})` }} />
          </div>
        )}
      </header>
      {lost && (
        <div className="lost" role="alert">
          <strong>Lost contact with the mixer.</strong> If it still has power, the sound carries on as it was.
          Reconnecting…
        </div>
      )}
      <main className="view" data-lost={lost}>
        {view === "mixer" && (
          <MixerView
            onOpen={(opened) => {
              setStrip(opened);
              setView("channel");
            }}
          />
        )}
        {view === "channel" && <ChannelView strip={strip} onPick={setStrip} />}
        {view === "snapshots" && <SnapshotsView />}
        {view === "file" && <FileView onEdit={() => setEditing(true)} />}
      </main>
    </div>
  );
}
