import { version } from "../../package.json";
import type { ReactNode } from "react";
import { VERDICTS, time, verdict } from "../lib/health";
import { SOLO_POINT, useSoloPoint } from "../lib/pa-solo";
import { linear, scales } from "../lib/scale";
import { settings, useSettings, type Settings } from "../lib/settings";
import { mixer, useHealth, useStatus } from "../lib/store";
import { ParamSlider, Toggle, useEditable } from "../ui/controls";
import { RemoteButton } from "../ui/phone-remote";
import { useAttempt } from "../ui/report";
import { StripFiles } from "../ui/strip-files";

const DIM = linear(-40, 0, (db) => `${db.toFixed(0)} dB`);

function Row({ label, note, children }: { label: string; note?: string; children: ReactNode }) {
  return (
    <div className="setting">
      <span className="setting-label">
        {label}
        {note && <span className="card-note">{note}</span>}
      </span>
      <div className="setting-control">{children}</div>
    </div>
  );
}

function Pick<K extends keyof Settings>({ name, label, words }: { name: K; label: string; words: [Settings[K], string][] }) {
  const value = useSettings()[name];
  return (
    <div className="segments" role="group" aria-label={label}>
      {words.map(([option, text]) => (
        <button key={option} className="segment" aria-pressed={value === option} onClick={() => settings().set(name, option)}>
          {text}
        </button>
      ))}
    </div>
  );
}

const TABS: [Settings["firstTab"], string][] = [
  ["mixer", "Mixer"],
  ["channel", "Channel"],
  ["lineup", "Lineup"],
  ["fx", "FX"],
  ["routing", "Routing"],
  ["snapshots", "Snapshots"],
  ["file", "File"],
];

function Connecting() {
  const { firstTab } = useSettings();
  return (
    <section className="card">
      <h2>Connecting</h2>
      <Row label="With a File Open" note="Nothing is ever sent before you have seen what would change.">
        <Pick name="openFile" label="With a File Open" words={[["ask", "Ask"], ["file", "Show My File"], ["mixer", "Keep the Mixer’s"]]} />
      </Row>
      <Row label="Connect to the Last Mixer at Start">
        <Pick name="reconnect" label="Connect to the Last Mixer at Start" words={[["no", "Off"], ["yes", "On"]]} />
      </Row>
      <Row label="First Tab">
        <select value={firstTab} aria-label="First Tab" onChange={(event) => settings().set("firstTab", event.target.value as Settings["firstTab"])}>
          {TABS.map(([id, text]) => (
            <option key={id} value={id}>{text}</option>
          ))}
        </select>
      </Row>
    </section>
  );
}

/** Tells a slow network from a slow app. */
function Connection() {
  const health = useHealth();
  const { info, link, demo } = useStatus();
  const quality = health && link === "online" ? verdict(health) : "poor";
  return (
    <section className="card">
      <header>
        <h2>Connection</h2>
        {health && (
          <strong className="health" data-quality={quality} role="status">
            <span className="status-light" />
            {VERDICTS[quality].title}
          </strong>
        )}
      </header>
      {health ? (
        <>
          <p className="quiet health-text">{VERDICTS[quality].text}</p>
          <dl className="facts">
            <dt>The Mixer Answers In</dt>
            <dd>{time(health.usual)}</dd>
            <dt>Slowest Answer</dt>
            <dd>{time(health.slowest)}</dd>
            <dt>Answers Lost</dt>
            <dd>{health.lost}%</dd>
            <dt>Longest Wait for Levels</dt>
            <dd>{time(health.levelGap)}</dd>
            <dt>Reading the Whole Mixer Took</dt>
            <dd>{time(health.reading)}</dd>
          </dl>
          <p className="card-note">
            Over the last 10 seconds. {demo ? "This is the demo mixer, on this computer." : `${info?.model} at ${info?.ip}, firmware ${info?.firmware}.`}
          </p>
        </>
      ) : (
        <p className="quiet">Measuring…</p>
      )}
    </section>
  );
}

function Look() {
  return (
    <section className="card">
      <h2>Look</h2>
      <Row label="Theme">
        <Pick name="theme" label="Theme" words={[["dark", "Dark"], ["light", "Light"]]} />
      </Row>
      <Row label="Size of Text and Buttons" note="Larger shows fewer strips at once.">
        <Pick name="size" label="Size of Text and Buttons" words={[["100", "Normal"], ["115", "Large"], ["130", "Larger"]]} />
      </Row>
    </section>
  );
}

function Headphones() {
  const point = useSoloPoint();
  const editable = useEditable(SOLO_POINT[0]);
  return (
    <section className="card">
      <h2>Solo and Headphones</h2>
      <p className="card-note">These are in the mixer, and a scene file can change them.</p>
      <Row label="Headphones Hear Solo">
        <div className="segments" role="group" aria-label="Headphones Hear Solo">
          {["Before the Fader", "After the Fader"].map((text, i) => (
            <button key={text} className="segment" aria-pressed={point === i} disabled={!editable} onClick={() => SOLO_POINT.forEach((address) => mixer().set(address, i))}>
              {text}
            </button>
          ))}
        </div>
      </Row>
      <ParamSlider address="/config/solo/level" label="Solo Level" scale={scales.level} buttons />
      <Row label="Dim" note="Turns the headphones down for a moment.">
        <Toggle address="/config/solo/dim" label="Dim" />
      </Row>
      <ParamSlider address="/config/solo/dimatt" label="Dim By" scale={{ ...DIM, steps: 41 }} />
      <Row label="Mono">
        <Toggle address="/config/solo/mono" label="Mono" />
      </Row>
    </section>
  );
}

function Data() {
  const { problem, attempt } = useAttempt();
  return (
    <section className="card">
      <h2>Your Strips</h2>
      <p className="quiet">People, roles, mics and gains. Export takes them to another computer. A copy is kept for each day that something changes.</p>
      <div className="file-row">
        <StripFiles attempt={attempt} />
        <button className="button" onClick={() => attempt(() => settings().system.showBackups())}>
          Open Backups
        </button>
      </div>
      {problem && <p className="problem" role="alert">{problem}</p>}
    </section>
  );
}

/** Also there without a mixer, but then only what belongs to this computer. */
export function SettingsView({ onBack }: { onBack?(): void }) {
  const connected = useStatus().phase === "connected";
  return (
    <div className="settings">
      {onBack && (
        <header className="settings-head">
          <h1>Settings</h1>
          <button className="button button-primary" onClick={onBack}>Done</button>
        </header>
      )}
      <div className="settings-cards">
        {connected && <Connection />}
        <Connecting />
        <Look />
        {connected && <Headphones />}
        {connected && (
          <section className="card">
            <h2>Phone Remote</h2>
            <Row label="Next and Previous on Your Phone">
              <RemoteButton />
            </Row>
          </section>
        )}
        <Data />
        <p className="settings-version">Sidestage {version}</p>
      </div>
    </div>
  );
}

export function GearIcon() {
  return (
    <svg className="gear" viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="12" cy="12" r="3" />
      <path d="M10.3 5.2L10.6 2.4L13.4 2.4L13.7 5.2L15.6 6.0L17.8 4.2L19.8 6.2L18.0 8.4L18.8 10.3L21.6 10.6L21.6 13.4L18.8 13.7L18.0 15.6L19.8 17.8L17.8 19.8L15.6 18.0L13.7 18.8L13.4 21.6L10.6 21.6L10.3 18.8L8.4 18.0L6.2 19.8L4.2 17.8L6.0 15.6L5.2 13.7L2.4 13.4L2.4 10.6L5.2 10.3L6.0 8.4L4.2 6.2L6.2 4.2L8.4 6.0Z" />
    </svg>
  );
}
