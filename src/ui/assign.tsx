import { useState } from "react";
import { plural } from "../lib/describe";
import { differing, day, gainText, isComplete, personIn, roleIn, rosterDesk, stripIn, useLoads, useRoster, useStripCheck, withPerson } from "../lib/roster";
import { useSending } from "../lib/store";
import { channels, type Strip } from "../lib/strips";
import type { Load, Place, Roster, RosterEdit, SendReport, StripCheck } from "../lib/types";
import { Confirm, useEditable } from "./controls";
import { Identity } from "./identity";
import { Report, Warnings, useAttempt } from "./report";

const NAME_LIMIT = 32;
const NEW = "+";

/** Asks for the name of a new person, role or mic. */
export function NameDialog({ title, action = "Add", start = "", note, onSave, onClose }: {
  title: string;
  action?: string;
  start?: string;
  note?: string;
  onSave(name: string): Promise<boolean>;
  onClose(): void;
}) {
  const [name, setName] = useState(start);
  return (
    <Confirm title={title} action={action} ready={name.trim() !== ""} onConfirm={() => void onSave(name.trim())} onClose={onClose}>
      <label className="field">
        Name
        <input autoFocus value={name} maxLength={NAME_LIMIT} onChange={(event) => setName(event.target.value)} />
      </label>
      {note && <p className="quiet">{note}</p>}
    </Confirm>
  );
}

function Pick({ label, value, options, disabled, onPick }: {
  label: string;
  value: string;
  options: string[];
  disabled?: boolean;
  onPick(value: string): void;
}) {
  return (
    <select aria-label={label} title={label} value={value} disabled={disabled} data-empty={!value} onChange={(event) => onPick(event.target.value)}>
      <option value="">{label}</option>
      {options.map((option) => (
        <option key={option} value={option}>
          {option}
        </option>
      ))}
      <option value={NEW}>New {label}…</option>
    </select>
  );
}

/** Who is on a channel, doing what, into which mic. Choosing sends nothing to the mixer. */
export function PlaceMenus({ channel, roster }: { channel: number; roster: Roster }) {
  const place = roster.lineup[channel - 1]!;
  const [adding, setAdding] = useState<"Person" | "Role" | "Mic">();
  const assign = (next: Partial<Place>) => rosterDesk().assign(channel, { ...place, ...next });
  const pick = (kind: "Person" | "Role" | "Mic", value: string) => {
    if (value === NEW) setAdding(kind);
    else if (kind === "Person") void assign(value ? withPerson(roster, place, value) : { person: "", role: "" });
    else void assign(kind === "Role" ? { role: value } : { mic: value });
  };
  const add = async (name: string) => {
    const edit: RosterEdit =
      adding === "Person" ? { type: "addPerson", name } : adding === "Role" ? { type: "addRole", person: place.person, name } : { type: "addMic", name };
    if (!(await rosterDesk().edit(edit))) return false;
    return assign(adding === "Person" ? { person: name, role: "" } : adding === "Role" ? { role: name } : { mic: name });
  };
  return (
    <>
      <Pick label="Person" value={place.person} options={roster.people.map((p) => p.name)} onPick={(v) => pick("Person", v)} />
      <Pick label="Role" value={place.role} options={personIn(roster, place.person)?.roles.map((r) => r.name) ?? []} disabled={!place.person} onPick={(v) => pick("Role", v)} />
      <Pick label="Mic" value={place.mic} options={roster.mics} onPick={(v) => pick("Mic", v)} />
      {adding && (
        <NameDialog
          title={adding === "Role" ? `New Role for ${place.person}` : `New ${adding}`}
          note={adding === "Role" ? "For example Solo or VP. Use Solo 2 for a second version." : undefined}
          onSave={add}
          onClose={() => setAdding(undefined)}
        />
      )}
    </>
  );
}

/** Loads strips. Asks first if that could be loud, or if something on a channel would be lost. */
export function useLoading(always = false) {
  const [asking, setAsking] = useState<{ loads: Load[]; check: StripCheck }>();
  const [report, setReport] = useState<SendReport>();
  const [busy, setBusy] = useState(false);
  const { problem, attempt } = useAttempt();
  const send = (loads: Load[], seen: string) =>
    attempt(async () => {
      setBusy(true);
      try {
        setReport(await rosterDesk().load(loads, seen));
      } finally {
        setBusy(false);
      }
    });
  const start = (loads: Load[]) =>
    attempt(async () => {
      setReport(undefined);
      setBusy(true);
      let check: StripCheck;
      try {
        // Afresh, because the mixer can have changed since the last look.
        check = await rosterDesk().check(loads);
      } finally {
        setBusy(false);
      }
      if (always || check.warnings.length || check.channels.some((c) => !c.kept)) setAsking({ loads, check });
      else await send(loads, check.seen);
    });
  const lost = asking?.check.channels.filter((c) => !c.kept).map((c) => c.channel) ?? [];
  const count = asking?.check.channels.filter((c) => c.changes.length).length ?? 0;
  const dialog = asking && (
    <Confirm
      title={asking.loads.length === 1 ? `Load ${asking.loads[0]!.place.person}, ${asking.loads[0]!.place.role} to Channel ${asking.loads[0]!.channel}?` : `Load ${plural(count, "Strip")}?`}
      action={asking.check.warnings.length ? "Load Anyway" : "Load"}
      onConfirm={() => void send(asking.loads, asking.check.seen)}
      onClose={() => setAsking(undefined)}
    >
      {asking.check.warnings.length > 0 && <Warnings warnings={asking.check.warnings} />}
      {asking.loads.length > 1 && <p className="quiet">You will hear this at once.</p>}
      {lost.length > 0 && (
        <p className="quiet">
          What is on {lost.length === 1 ? "channel" : "channels"} {lost.join(", ")} now is not saved in any strip. Loading replaces it, and Undo cannot bring it back.
        </p>
      )}
    </Confirm>
  );
  return { start, busy, report, problem, dialog, clear: () => setReport(undefined) };
}

/** Keeps the channel as it is now, for this person, role and mic. */
function SaveDialog({ strip, load, roster, onClose }: { strip: Strip; load: Load; roster: Roster; onClose(): void }) {
  const { place } = load;
  const used = stripIn(roleIn(roster, place), place.mic);
  const [only, setOnly] = useState(used?.own ?? false);
  const replaced = only === (used?.own ?? false) ? used?.strip : only ? undefined : roleIn(roster, place)?.strip;
  return (
    <Confirm title={`Save Channel ${load.channel} as ${place.person}, ${place.role}?`} action="Save" onConfirm={() => void rosterDesk().save(load, only)} onClose={onClose}>
      <Identity strip={strip} />
      <div className="segments" role="group" aria-label="Which mics use this strip">
        <button type="button" className="segment" aria-pressed={!only} onClick={() => setOnly(false)}>
          For Every Mic
        </button>
        <button type="button" className="segment" aria-pressed={only} onClick={() => setOnly(true)}>
          Only for {place.mic}
        </button>
      </div>
      <p className="quiet">
        Saves the name, color, low cut, gate, EQ and compressor. The gain is saved for {place.mic} only.
        {replaced ? ` This replaces the strip from ${day(replaced.saved)}, which is kept as an earlier version.` : ""}
      </p>
    </Confirm>
  );
}

/** At the top of a channel: who is on it, with their strip to load or to save. */
export function Assign({ strip }: { strip: Strip }) {
  const channel = channels.indexOf(strip) + 1;
  const { roster, problem } = useRoster();
  const editable = useEditable();
  const sending = useSending();
  const [saving, setSaving] = useState(false);
  const place = roster?.lineup[channel - 1];
  const loads = useLoads(place && isComplete(place) ? [{ channel, place }] : []);
  const { check, problem: unread } = useStripCheck(loads, roster);
  const loading = useLoading();
  if (!roster || !place) return problem ? <p className="problem assign-problem" role="alert">{problem}</p> : null;

  const role = roleIn(roster, place);
  const strips = stripIn(role, place.mic);
  const seen = check?.channels[0];
  const status = !isComplete(place)
    ? place.person && !place.role
      ? "Choose a role, to load a strip or to save this one."
      : "Choose who this is, to load their strip or save one."
    : !strips
      ? "No strip saved yet. Set the channel by hand, then press Save to This Strip."
      : !seen
        ? "Comparing…"
        : `${seen.changes.length ? `Differs in ${differing(seen)}.` : "Matches this strip."} ${gainText(seen, place)}`;
  return (
    <section className="assign" aria-label="Channel Strip">
      <div className="assign-row">
        <PlaceMenus channel={channel} roster={roster} />
        <button className="button button-primary" disabled={!editable || sending || loading.busy || !strips || !seen?.changes.length} onClick={() => void loading.start(loads)}>
          Load Strip
        </button>
        <button className="button" disabled={!editable || sending || !isComplete(place)} onClick={() => setSaving(true)}>
          Save to This Strip
        </button>
      </div>
      <p className="quiet assign-note" role="status">
        {sending || loading.busy ? "Loading…" : status}
        {strips?.own && ` Only for ${place.mic}.`}
      </p>
      {[problem, unread, loading.problem].map((text, i) => text && <p key={i} className="problem" role="alert">{text}</p>)}
      {loading.report && (loading.report.end !== "finished" || loading.report.failed.length > 0) && <Report report={loading.report} />}
      {loading.dialog}
      {saving && <SaveDialog strip={strip} load={{ channel, place }} roster={roster} onClose={() => setSaving(false)} />}
    </section>
  );
}

