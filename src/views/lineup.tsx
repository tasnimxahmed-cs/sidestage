import { useState } from "react";
import { db, plural } from "../lib/describe";
import { day, differing, groupPeople, isComplete, personIn, roleIn, rosterDesk, stripIn, useLoads, useRoster, useStripCheck } from "../lib/roster";
import { useSending, useStatus } from "../lib/store";
import { channels, type Strip } from "../lib/strips";
import type { ChannelCheck, Place, Role, Roster, RosterEntry } from "../lib/types";
import { NameDialog, PlaceMenus, useLoading } from "../ui/assign";
import { Confirm, useEditable, useStripColor, useStripName } from "../ui/controls";
import { Report, useAttempt } from "../ui/report";

/* ---- Channels -------------------------------------------------------------- */

function statusOf(place: Place, roster: Roster, check?: ChannelCheck) {
  if (!place.person) return "";
  if (!isComplete(place)) return place.role ? "Choose a Mic" : "Choose a Role";
  if (!stripIn(roleIn(roster, place), place.mic)) return "No Strip Saved";
  if (!check) return "Comparing…";
  return check.changes.length ? `Differs: ${differing(check)}` : "Matches";
}

function GainNote({ check }: { check?: ChannelCheck }) {
  const gain = check?.gain;
  if (!gain) return <span className="lineup-gain" />;
  const elsewhere = gain.input === check.channel ? "" : ` (In ${gain.input})`;
  return (
    <span className="lineup-gain" title={gain.saved === null ? "No gain is saved for this mic, so loading turns it all the way down." : `Saved ${day(gain.saved)}`}>
      {db(gain.target)}
      {elsewhere}
      {gain.saved === null && <small>Not Saved</small>}
    </span>
  );
}

function LineupRow({ strip, roster, check, disabled, onLoad, onOpen }: {
  strip: Strip;
  roster: Roster;
  check?: ChannelCheck;
  disabled: boolean;
  onLoad(): void;
  onOpen(strip: Strip): void;
}) {
  const channel = channels.indexOf(strip) + 1;
  const place = roster.lineup[channel - 1]!;
  const name = useStripName(strip);
  const color = useStripColor(strip);
  const status = statusOf(place, roster, check);
  return (
    <li className="lineup-row" aria-label={`Channel ${channel}`}>
      <button className="picker-item lineup-name" onClick={() => onOpen(strip)} title={`Open ${name}`}>
        <span className="route-number">{channel}</span>
        <span className={`picker-dot ${color}`} />
        <span className="picker-name">{name}</span>
      </button>
      <PlaceMenus channel={channel} roster={roster} />
      <GainNote check={check} />
      <span className="lineup-status quiet" title={status}>
        {status}
      </span>
      <button className="toggle" disabled={disabled || !check?.changes.length} onClick={onLoad}>
        Load
      </button>
    </li>
  );
}

function Channels({ roster, onOpen }: { roster: Roster; onOpen(strip: Strip): void }) {
  const editable = useEditable();
  const sending = useSending();
  const status = useStatus();
  const loads = useLoads(
    roster.lineup
      .map((place, i) => ({ channel: i + 1, place }))
      .filter(({ place }) => isComplete(place) && stripIn(roleIn(roster, place), place.mic)),
  );
  const { check, problem } = useStripCheck(loads, roster);
  // Many people hear it when a whole group changes, so this always asks.
  const all = useLoading(true);
  const one = useLoading();
  const disabled = !editable || sending || all.busy || one.busy;
  const differ = check?.channels.filter((c) => c.changes.length).length ?? 0;
  const report = all.report ?? one.report;
  return (
    <>
      <ul className="lineup-list">
        {channels.map((strip, i) => (
          <LineupRow
            key={strip.id}
            strip={strip}
            roster={roster}
            check={check?.channels.find((c) => c.channel === i + 1)}
            disabled={disabled}
            onLoad={() => {
              all.clear();
              void one.start(loads.filter((load) => load.channel === i + 1));
            }}
            onOpen={onOpen}
          />
        ))}
      </ul>
      {[problem, all.problem, one.problem].map((text, i) => text && <p key={i} className="problem" role="alert">{text}</p>)}
      <footer className="lineup-foot">
        {report ? <Report report={report} /> : <p className="quiet">Faders, sends, DCAs, inserts and 48 V stay as they are.</p>}
        {sending && (
          <div className="file-progress" role="progressbar" aria-label="Loading" aria-valuenow={Math.round((status.sending ?? 0) * 100)}>
            <div style={{ transform: `scaleX(${status.sending ?? 0})` }} />
          </div>
        )}
        <button
          className="button button-primary"
          disabled={disabled || !differ}
          onClick={() => {
            one.clear();
            void all.start(loads);
          }}
        >
          {differ ? `Load ${plural(differ, "Strip")}` : loads.length && !check ? "Comparing…" : "Nothing to Load"}
        </button>
      </footer>
      {all.dialog}
      {one.dialog}
    </>
  );
}

/* ---- People and gains -------------------------------------------------------- */

/** A gain to read or to type. An empty box forgets it. */
function GainBox({ role, place }: { role: Role; place: Place }) {
  const gain = role.gains.find((g) => g.mic === place.mic);
  const text = gain ? String(Number(gain.db.toFixed(1))) : "";
  const [draft, setDraft] = useState<string>();
  const save = () => {
    const typed = draft?.trim().replace(",", ".").replace(/\s*db$/i, "");
    setDraft(undefined);
    if (typed === undefined || typed === text) return;
    const value = Number(typed);
    if (Number.isNaN(value)) return;
    // The mixer's own steps.
    void rosterDesk().edit({ type: "setGain", place, db: typed === "" ? null : Math.round(value * 2) / 2 });
  };
  return (
    <label className="gain-field">
      <span title={place.mic}>{place.mic}</span>
      <input
        className="gain-box"
        aria-label={`Gain of ${place.person}, ${place.role} on ${place.mic}, in dB`}
        title={gain ? `Saved ${day(gain.saved)}` : "No gain saved"}
        inputMode="decimal"
        placeholder="–"
        value={draft ?? text}
        onFocus={(event) => event.target.select()}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={save}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.currentTarget.blur();
          if (event.key === "Escape") setDraft(undefined);
        }}
      />
    </label>
  );
}

/** Earlier versions of a role's strips, newest first. */
function Versions({ place, role }: { place: Place; role: Role }) {
  const strips = [...(role.strip ? [{ mic: "", title: "Every Mic", strip: role.strip }] : []), ...role.own.map(([mic, strip]) => ({ mic, title: `Only for ${mic}`, strip }))];
  if (!strips.length) return <p className="quiet">No strip is saved yet. Set up a channel, then press Save to This Strip there.</p>;
  return (
    <ul className="versions">
      {strips.map(({ mic, title, strip }) => (
        <li key={title}>
          <span>
            {title}, saved {day(strip.saved)}
          </span>
          {strip.earlier.map((saved, version) => (
            <span key={`${saved} ${version}`} className="version">
              <span className="quiet">Earlier: {day(saved)}</span>
              <button type="button" className="toggle" onClick={() => void rosterDesk().edit({ type: "restore", place: { ...place, mic }, version })}>
                Use This One
              </button>
            </span>
          )).reverse()}
        </li>
      ))}
    </ul>
  );
}

const nameOfEntry = (entry: RosterEntry) => (entry.kind === "mic" ? entry.mic : entry.kind === "person" ? entry.person : entry.role);

/** Renames or removes a person, role or mic. A role shows its versions too. */
function EntryDialog({ entry, roster, onRenamed, onClose }: { entry: RosterEntry; roster: Roster; onRenamed(name: string): void; onClose(): void }) {
  const old = nameOfEntry(entry);
  const [name, setName] = useState(old);
  const [removing, setRemoving] = useState(false);
  const role = entry.kind === "role" ? roleIn(roster, { person: entry.person, role: entry.role, mic: "" }) : undefined;
  const rename = async () => {
    const next = name.trim();
    if (next !== old && (await rosterDesk().edit({ type: "rename", entry, name: next }))) onRenamed(next);
  };
  if (removing) {
    const what =
      entry.kind === "mic" ? "Its gains go with it, for everyone." : entry.kind === "person" ? "All their strips and gains go with them." : "Its strip and gains go with it.";
    return (
      <Confirm key="remove" title={`Remove ${old}?`} action="Remove" onConfirm={() => void rosterDesk().edit({ type: "remove", entry })} onClose={onClose}>
        <p className="quiet">{what} The mixer does not change. A copy of all strips is kept in the Strip Backups folder.</p>
      </Confirm>
    );
  }
  return (
    <Confirm
      key="edit"
      title={entry.kind === "role" ? `${entry.person}, ${old}` : old}
      action="Save"
      ready={name.trim() !== ""}
      onConfirm={() => void rename()}
      onClose={() => !removing && onClose()}
    >
      <label className="field">
        Name
        <input value={name} maxLength={32} onChange={(event) => setName(event.target.value)} />
      </label>
      {role && entry.kind === "role" && <Versions place={{ person: entry.person, role: entry.role, mic: "" }} role={role} />}
      <button type="button" className="toggle versions-remove" onClick={() => setRemoving(true)}>
        Remove {old}…
      </button>
    </Confirm>
  );
}

function RoleRow({ person, role, mics, onEdit }: { person: string; role: Role; mics: string[]; onEdit(): void }) {
  const own = role.own.map(([mic]) => mic).join(", ");
  return (
    <li className="gain-role">
      <span className="gain-role-name">
        <strong title={role.name}>{role.name}</strong>
        <small className="quiet">{role.strip ? day(role.strip.saved) : own ? "" : "No Strip"}</small>
        {own && <small className="quiet">Own Strip: {own}</small>}
      </span>
      <span className="gain-fields">
        {mics.map((mic) => (
          <GainBox key={mic} role={role} place={{ person, role: role.name, mic }} />
        ))}
      </span>
      <button className="toggle" aria-label={`Edit ${role.name}`} title="Rename, Remove or Earlier Versions" onClick={onEdit}>
        Edit
      </button>
    </li>
  );
}

/** One person at a time, so the page stays as short as that person's roles however many people there are. */
function People({ roster }: { roster: Roster }) {
  const [picked, setPicked] = useState("");
  const [find, setFind] = useState("");
  const [listing, setListing] = useState(false);
  const [editing, setEditing] = useState<RosterEntry>();
  const [adding, setAdding] = useState<{ title: string; save(name: string): Promise<boolean> }>();
  const { mics, people } = roster;
  const { here, others } = groupPeople(roster, find);
  const person = personIn(roster, picked) ?? groupPeople(roster).here[0]?.person ?? people[0];
  const addPerson = async (name: string) => {
    const added = await rosterDesk().edit({ type: "addPerson", name });
    if (added) {
      setFind("");
      setPicked(name);
    }
    return added;
  };
  const places = person
    ? roster.lineup.flatMap((place, i) => (place.person === person.name ? [`Channel ${i + 1}${place.role && `: ${place.role}`}`] : []))
    : [];
  return (
    <>
      <div className="people">
        <nav className="people-list" aria-label="People">
          <input type="search" className="people-find" aria-label="Find Person or Role" placeholder="Find Person or Role" value={find} onChange={(event) => setFind(event.target.value)} />
          <div className="people-names">
            {[
              { label: "In the Lineup", group: here },
              { label: here.length ? "Others" : "Everyone", group: others },
            ].map(
              ({ label, group }) =>
                group.length > 0 && (
                  <section key={label} className="picker-section" aria-label={label}>
                    <h2>{label}</h2>
                    {group.map(({ person: { name }, channels: on }) => (
                      <button key={name} className="picker-item" title={name} aria-current={name === person?.name} onClick={() => setPicked(name)}>
                        {on.length > 0 && <span className="route-number">{on.join(", ")}</span>}
                        <span className="picker-name">{name}</span>
                      </button>
                    ))}
                  </section>
                ),
            )}
            {find && !here.length && !others.length && <p className="quiet">Nobody found.</p>}
          </div>
        </nav>
        {person ? (
          <section className="people-one" key={person.name} aria-label={person.name}>
            <header>
              <h2 title={person.name}>{person.name}</h2>
              <p className="quiet">{places.length ? places.join(", ") : "Not in the Lineup"}</p>
              <button className="toggle" title="Rename or Remove" aria-label={`Edit ${person.name}`} onClick={() => setEditing({ kind: "person", person: person.name })}>
                Edit
              </button>
              <button
                className="toggle"
                onClick={() => setAdding({ title: `New Role for ${person.name}`, save: (name) => rosterDesk().edit({ type: "addRole", person: person.name, name }) })}
              >
                New Role
              </button>
            </header>
            {person.roles.length === 0 && <p className="quiet">No roles yet. Add one, for example Solo or VP.</p>}
            <ul>
              {person.roles.map((role) => (
                <RoleRow key={role.name} person={person.name} role={role} mics={mics} onEdit={() => setEditing({ kind: "role", person: person.name, role: role.name })} />
              ))}
            </ul>
          </section>
        ) : (
          <p className="quiet">Nobody yet. Add a person here or on a channel, or import a file of strips.</p>
        )}
      </div>
      <footer className="lineup-foot">
        <p className="quiet">Gains in dB for each mic. Changing one here does not change the mixer.</p>
        <button className="button" onClick={() => setListing(true)}>
          Mics
        </button>
        <button className="button" onClick={() => setAdding({ title: "New Person", save: addPerson })}>
          New Person
        </button>
      </footer>
      {listing && (
        <Confirm title="Mics" action="Done" onClose={() => setListing(false)}>
          <p className="quiet">{mics.length ? "Choose one to rename or remove it." : "No mics yet."}</p>
          <div className="mic-list">
            {mics.map((mic) => (
              <button
                key={mic}
                type="button"
                className="toggle"
                onClick={() => {
                  setListing(false);
                  setEditing({ kind: "mic", mic });
                }}
              >
                {mic}
              </button>
            ))}
          </div>
          <button
            type="button"
            className="button versions-remove"
            onClick={() => {
              setListing(false);
              setAdding({ title: "New Mic", save: (name) => rosterDesk().edit({ type: "addMic", name }) });
            }}
          >
            New Mic
          </button>
        </Confirm>
      )}
      {adding && <NameDialog title={adding.title} onSave={adding.save} onClose={() => setAdding(undefined)} />}
      {editing && (
        <EntryDialog entry={editing} roster={roster} onRenamed={(name) => editing.kind === "person" && setPicked(name)} onClose={() => setEditing(undefined)} />
      )}
    </>
  );
}

/* ---- The page ------------------------------------------------------------------ */

const PAGES = ["Channels", "People and Gains"] as const;

export function LineupView({ onOpen }: { onOpen(strip: Strip): void }) {
  const { roster, problem } = useRoster();
  const [page, setPage] = useState<(typeof PAGES)[number]>("Channels");
  const [incoming, setIncoming] = useState<{ name: string; people: number; strips: number }>();
  const { problem: failed, attempt } = useAttempt();
  const had = roster?.people.length ?? 0;
  return (
    <div className="lineup">
      <header className="lineup-head">
        <div className="segments" role="group" aria-label="Page">
          {PAGES.map((label) => (
            <button key={label} className="segment" aria-pressed={page === label} onClick={() => setPage(label)}>
              {label}
            </button>
          ))}
        </div>
        <div className="file-actions">
          <button className="button" onClick={() => attempt(async () => setIncoming(await rosterDesk().import()))}>
            Import
          </button>
          <button className="button" disabled={!had} onClick={() => attempt(() => rosterDesk().export())}>
            Export
          </button>
        </div>
      </header>
      {[problem, failed].map((text, i) => text && <p key={i} className="problem" role="alert">{text}</p>)}
      {roster && (page === "Channels" ? <Channels roster={roster} onOpen={onOpen} /> : <People roster={roster} />)}
      {incoming && (
        <Confirm title={had ? "Replace All Your Strips?" : `Import ${incoming.name}?`} action={had ? "Replace" : "Import"} onConfirm={() => void rosterDesk().takeImport()} onClose={() => setIncoming(undefined)}>
          <p>
            {incoming.name} has {plural(incoming.people, "person", "people")} and {plural(incoming.strips, "strip")}.
          </p>
          <p className="quiet">
            {had ? `They replace the ${plural(had, "person", "people")} you have now, with their strips, gains and lineup. A copy is kept in the Strip Backups folder. ` : ""}
            The mixer does not change.
          </p>
        </Confirm>
      )}
    </div>
  );
}
