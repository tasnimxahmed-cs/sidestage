import { useEffect, useRef, useState } from "react";
import { useFile } from "./lib/files";
import { clearMeters } from "./lib/meter-loop";
import { paSolo } from "./lib/pa-solo";
import { settings } from "./lib/settings";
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
import { GearIcon, SettingsView } from "./views/settings";
import { SnapshotsView } from "./views/snapshots";

const SOLOS = allStrips.map((strip) => strip.solo);

type View = "mixer" | "channel" | "lineup" | "fx" | "routing" | "snapshots" | "file" | "settings";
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

export function App() {
  const status = useStatus();
  const { info: file } = useFile();
  const [view, setView] = useState<View>("mixer");
  /** The settings on the first screen, where there are no tabs. */
  const [settingUp, setSettingUp] = useState(false);
  /** Whether to use the open file or what is on the mixer. */
  const [choosing, setChoosing] = useState(false);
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
  const wasConnected = useRef(false);
  // Only for a connection that someone made. After a dropout it stays connected, and nothing asks mid-song.
  useEffect(() => {
    if (connected && !wasConnected.current) {
      const { openFile, firstTab } = settings().state;
      setView(file && openFile === "file" ? "file" : firstTab);
      setChoosing(file !== undefined && openFile === "ask");
      setSettingUp(false);
    }
    wasConnected.current = connected;
  }, [connected, file]);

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
  if (!connected) {
    return settingUp ? (
      <SettingsView onBack={() => setSettingUp(false)} />
    ) : (
      <ConnectView onEdit={() => setEditing(true)} onSettings={() => setSettingUp(true)} />
    );
  }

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
          <button className="toggle toggle-icon" aria-pressed={view === "settings"} onClick={() => setView("settings")} aria-label="Settings" title="Settings">
            <GearIcon />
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
        <Guard key={view} what={`The ${VIEWS.find((v) => v.id === view)?.label ?? "Settings"} View`} hint="The other tabs still work.">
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
          {view === "settings" && <SettingsView />}
        </Guard>
      </main>
      {choosing && file && (
        <Confirm
          title="Use Your File or the Mixer’s Sound?"
          action="Show My File"
          cancel="Keep the Mixer’s"
          onConfirm={() => setView("file")}
          onClose={() => setChoosing(false)}
        >
          <p>
            <strong>{file.name}</strong> is open{file.changed ? ", with changes that are not saved" : ""}. {name} still has its own sound.
          </p>
          <p className="quiet">Your file opens with a list of what it would change. Nothing is sent until you press Send. If you keep the mixer’s sound, your file stays open in File.</p>
        </Confirm>
      )}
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
