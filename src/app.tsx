import { useEffect, useState } from "react";
import { clearMeters } from "./lib/meter-loop";
import { paSolo } from "./lib/pa-solo";
import { recall, remember } from "./lib/prefs";
import { mixer, useAnyOn, useStatus } from "./lib/store";
import { allStrips, channels, type Strip } from "./lib/strips";
import { Confirm, Toggle, useEditable } from "./ui/controls";
import { Guard } from "./ui/guard";
import { UndoButtons } from "./ui/undo";
import { PaSoloBar, PaSoloButton } from "./ui/pa-solo";
import { ChannelView } from "./views/channel";
import { ConnectView } from "./views/connect";
import { EditView } from "./views/edit";
import { FileView } from "./views/file";
import { FxView } from "./views/fx";
import { LineupView } from "./views/lineup";
import { MixerView, START_PLACE, type MixerPlace } from "./views/mixer";
import { RoutingView } from "./views/routing";
import { SnapshotsView } from "./views/snapshots";

const SOLOS = allStrips.map((strip) => strip.solo);

type View = "mixer" | "channel" | "lineup" | "fx" | "routing" | "snapshots" | "file";
const VIEWS: { id: View; label: string }[] = [
  { id: "mixer", label: "Mixer" },
  { id: "channel", label: "Channel" },
  { id: "lineup", label: "Lineup" },
  { id: "fx", label: "FX" },
  { id: "routing", label: "Routing" },
  { id: "snapshots", label: "Snapshots" },
  { id: "file", label: "File" },
];

/** Nobody stays muted just because this app has left. */
async function leave() {
  if (paSolo().state.muted.length) {
    paSolo().turnOff();
    await mixer().settled();
    await new Promise((resolve) => setTimeout(resolve, UNMUTE_MS));
  }
  await mixer().disconnect();
}
/** Long enough for the unmutes to be sent and, if one is lost, sent again. */
const UNMUTE_MS = 600;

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
  const [slot, setSlot] = useState(1);
  const [place, setPlace] = useState<MixerPlace>(START_PLACE);
  const [editing, setEditing] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const editable = useEditable();
  const soloed = useAnyOn(SOLOS);
  const lost = status.link === "lost";

  useEffect(() => {
    if (lost || status.phase !== "connected") clearMeters();
  }, [lost, status.phase]);
  // The next mixer must not start with its faders on a send.
  useEffect(() => {
    if (status.phase === "disconnected") setPlace(START_PLACE);
  }, [status.phase]);

  const open = (opened: Strip) => {
    setStrip(opened);
    setView("channel");
  };

  const connected = status.phase === "connected";
  if (editing) {
    return (
      <EditView
        connected={connected}
        lost={connected && lost}
        onDone={() => {
          setEditing(false);
          setView("file");
        }}
      />
    );
  }
  if (!connected) return <ConnectView onEdit={() => setEditing(true)} />;

  const name = status.info?.name || status.info?.model || "the mixer";
  return (
    <div className="app">
      <header className="topbar">
        <div className="topbar-start">
          <button className="mixer-status" data-lost={lost} onClick={() => setLeaving(true)} title="Disconnect">
            <span className="status-light" />
            <span className="mixer-status-name">{name}</span>
          </button>
          <UndoButtons />
        </div>
        <nav className="segments segments-main" aria-label="Views">
          {VIEWS.map((v) => (
            <button key={v.id} className="segment" aria-current={v.id === view} onClick={() => setView(v.id)}>
              {v.label}
            </button>
          ))}
        </nav>
        <div className="topbar-end">
          <span className="topbar-label">Mute Groups</span>
          {[1, 2, 3, 4].map((n) => (
            <Toggle key={n} address={`/config/mute/${n}`} tone="mute" label={`Mute Group ${n}`}>
              {n}
            </Toggle>
          ))}
          <button
            className="toggle toggle-solo"
            data-active={soloed}
            disabled={!editable || !soloed}
            onClick={() => mixer().trigger("/-action/clearsolo", 1)}
          >
            Clear Solo
          </button>
          <PaSoloButton />
          <button className="toggle" onClick={flip} aria-label={theme === "dark" ? "Light Theme" : "Dark Theme"} title={theme === "dark" ? "Light Theme" : "Dark Theme"}>
            <span className="theme-word">
              {theme === "dark" ? "Light" : "Dark"}
              <span className="toggle-extra"> Theme</span>
            </span>
            <svg className="theme-icon" viewBox="0 0 16 16" aria-hidden="true">
              <circle cx="8" cy="8" r="6" />
              <path d="M8 2a6 6 0 0 1 0 12Z" />
            </svg>
          </button>
        </div>
        {!lost && status.sync < 1 && (
          <div className="sync" role="progressbar" aria-label="Reading the Mixer" aria-valuenow={Math.round(status.sync * 100)}>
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
      {!lost && <PaSoloBar />}
      <main className="view" data-lost={lost}>
        <Guard key={view} what={`The ${VIEWS.find((v) => v.id === view)!.label} View`} hint="The other tabs still work.">
          {view === "mixer" && (
            <MixerView
              place={place}
              onPlace={setPlace}
              onOpen={open}
            />
          )}
          {view === "channel" && (
            <ChannelView
              strip={strip}
              assign
              onPick={setStrip}
              onFx={(opened) => {
                setSlot(opened);
                setView("fx");
              }}
            />
          )}
          {view === "lineup" && <LineupView onOpen={open} />}
          {view === "fx" && <FxView slot={slot} onPick={setSlot} />}
          {view === "routing" && <RoutingView onOpen={open} />}
          {view === "snapshots" && <SnapshotsView />}
          {view === "file" && <FileView onEdit={() => setEditing(true)} />}
        </Guard>
      </main>
      {leaving && (
        <Confirm
          title={`Disconnect from ${name}?`}
          action="Disconnect"
          onConfirm={() => void leave()}
          onClose={() => setLeaving(false)}
        >
          <p className="quiet">The mixer carries on as it is. You cannot control it from here until you connect again.</p>
        </Confirm>
      )}
    </div>
  );
}
