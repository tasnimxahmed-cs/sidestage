import { useCallback, useEffect, useMemo, useState } from "react";
import { PARTS, GROUPS, describe, grouped, isUrgent, readable, stripOf, warningText, type ChangeGroup, type EffectIn } from "../lib/describe";
import { EFFECTS } from "../lib/effects";
import { usePaSolo } from "../lib/pa-solo";
import { fileDesk, useFile } from "../lib/files";
import { mixer, useStatus, useText } from "../lib/store";
import { channels, nameOf, type Strip } from "../lib/strips";
import type { Change, FileInfo, Part, SendReport, Warning } from "../lib/types";
import { Confirm, useEditable, useStripName } from "../ui/controls";

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Runs something that can fail and keeps what went wrong for the screen. */
function useAttempt() {
  const [problem, setProblem] = useState<string>();
  const attempt = useCallback(async (act: () => Promise<unknown>) => {
    setProblem(undefined);
    try {
      await act();
    } catch (error) {
      setProblem(String(error));
    }
  }, []);
  return { problem, attempt };
}

function ChannelOption({ strip, n }: { strip: Strip; n: number }) {
  const name = useText(nameOf(strip));
  return <option value={n}>{`Ch ${n} ${name}`.trim()}</option>;
}

function ChannelSelect({ label, value, onChange }: { label: string; value: number; onChange(n: number): void }) {
  return (
    <label className="file-channel">
      <span>{label}</span>
      <select value={value} onChange={(event) => onChange(Number(event.target.value))}>
        {channels.map((strip, i) => (
          <ChannelOption key={strip.id} strip={strip} n={i + 1} />
        ))}
      </select>
    </label>
  );
}

function Start({ onEdit }: { onEdit(): void }) {
  const editable = useEditable();
  const soloing = usePaSolo().muted.length > 0;
  const [channel, setChannel] = useState(1);
  const [busy, setBusy] = useState(false);
  const { problem, attempt } = useAttempt();
  const run = (act: () => Promise<unknown>) =>
    attempt(async () => {
      setBusy(true);
      try {
        await act();
      } finally {
        setBusy(false);
      }
    });
  return (
    <div className="file-start">
      <section className="card">
        <h2>Load from a File</h2>
        <p className="quiet">You see what would change first. Nothing reaches the mixer until you send it.</p>
        <div className="file-row">
          <button className="button button-primary" disabled={busy} onClick={() => run(() => fileDesk().open("scene"))}>
            Load Scene
          </button>
          <button className="button button-primary" disabled={busy} onClick={() => run(() => fileDesk().open("preset"))}>
            Load Channel Strip
          </button>
        </div>
      </section>
      <section className="card">
        <h2>Save from the Mixer</h2>
        <button className="button" disabled={busy || !editable || soloing} onClick={() => run(() => fileDesk().saveScene())}>
          Save Scene
        </button>
        {soloing && <p className="quiet">Turn off Solo in PA first. It has muted strips that would be saved that way.</p>}
        <div className="file-row">
          <button
            className="button"
            disabled={busy || !editable}
            onClick={() => run(async () => (await fileDesk().capture(channel), onEdit()))}
          >
            New Channel Strip
          </button>
          <ChannelSelect label="from" value={channel} onChange={setChannel} />
        </div>
        {busy && <p className="quiet">One moment. The mixer may still be being read…</p>}
      </section>
      <p className="quiet">Sending a file takes seconds. To change songs during a show, use snapshots.</p>
      {problem && (
        <p className="problem" role="alert">
          {problem}
        </p>
      )}
    </div>
  );
}

/** The name each strip would get, by its address. */
const newNames = (changes: Change[]) =>
  new Map(
    changes
      .filter((change) => change.address.endsWith("/config/name"))
      .map((change) => [change.address, change.after.replace(/^"|"$/g, "")]),
  );

/** The effects as they would be: the file's where it changes them, the mixer's otherwise. */
const effectsAfter = (changes: Change[]): EffectIn => {
  const store = mixer();
  return (slot) => {
    const address = `/fx/${slot}/type`;
    const next = changes.find((change) => change.address === address)?.after;
    return next ? EFFECTS.find((effect) => effect.code === next) : EFFECTS[Number(store.get(address))];
  };
};

function StripTitle({ strip, incoming }: { strip: Strip; incoming?: string }) {
  const present = useText(nameOf(strip));
  const name = incoming ?? present;
  const number = strip.kind === "main" ? "" : strip.fallback;
  return (
    <>
      {[number, name].filter(Boolean).join("  ") || strip.fallback}
      {incoming !== undefined && present && <span className="file-was">was {present}</span>}
    </>
  );
}

function Group({ group, left, onTick, off, incoming }: {
  group: ChangeGroup;
  incoming?: string;
  /** Parts that are left out. */
  left: ReadonlySet<Part>;
  off: boolean;
  onTick(): void;
}) {
  const [open, setOpen] = useState(false);
  const strip = stripOf(group.id);
  const effectIn = useMemo(() => effectsAfter(group.changes), [group]);
  const sent = off ? 0 : group.changes.filter((change) => !left.has(change.part)).length;
  return (
    <li className="file-group" data-off={sent === 0}>
      <div className="file-group-head">
        <input
          type="checkbox"
          checked={!off}
          onChange={onTick}
          aria-label={`Include ${strip ? strip.fallback : GROUPS[group.id]}`}
        />
        <button className="file-group-open" aria-expanded={open} onClick={() => setOpen(!open)}>
          <span className="file-group-name">{strip ? <StripTitle strip={strip} incoming={incoming} /> : GROUPS[group.id]}</span>
          <span className="quiet">{sent === group.changes.length ? sent : `${sent} of ${group.changes.length}`}</span>
          <span className="file-arrow" aria-hidden="true" />
        </button>
      </div>
      {open && (
        <ul>
          {group.changes.map((change) => (
            <li key={change.address} className="file-change" data-off={off || left.has(change.part)}>
              <span>{describe(change.address, effectIn).label}</span>
              <span className="quiet">
                {change.before === null ? "Not known" : readable(change.address, change.before, effectIn)}
              </span>
              <strong>{readable(change.address, change.after, effectIn)}</strong>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

function Warnings({ warnings, names }: { warnings: Warning[]; names: ReadonlyMap<string, string> }) {
  const store = mixer();
  const name = (channel: number) => {
    const address = nameOf(channels[channel - 1]!);
    return names.get(address) ?? String(store.get(address) ?? "");
  };
  const sorted = [...warnings].sort((a, b) => Number(isUrgent(b)) - Number(isUrgent(a)));
  return (
    <div className="file-warnings" role="alert">
      <strong>{plural(warnings.length, "warning")}. This could be loud.</strong>
      <ul>
        {sorted.map((warning, i) => (
          <li key={i}>{warningText(warning, name)}</li>
        ))}
      </ul>
    </div>
  );
}

function Report({ report }: { report: SendReport }) {
  const { end, confirmed, total, failed } = report;
  const text = {
    finished: failed.length
      ? `Sent ${confirmed} of ${total}. The mixer did not accept the rest.`
      : `Sent. The mixer confirmed all ${total}.`,
    notSafe: "Stopped to be safe. Something had to be muted or turned down first, and the mixer did not confirm it. Nothing was turned up.",
    stopped: `Stopped after ${confirmed} of ${total}. The rest was not sent.`,
    lost: `The connection dropped after ${confirmed} of ${total}. The rest will not be sent later. Compare again once the mixer is back.`,
  }[end];
  const names = failed.slice(0, 6).map((address) => {
    const { group, label } = describe(address);
    return `${stripOf(group)?.fallback ?? GROUPS[group]}: ${label}`;
  });
  return (
    <p className={end === "finished" && !failed.length ? "file-report" : "file-report problem"} role="status">
      {text}
      {names.length > 0 && ` Not confirmed: ${names.join(", ")}${failed.length > 6 ? ` and ${failed.length - 6} more` : ""}.`}
    </p>
  );
}

function notesFor(info: FileInfo) {
  const notes = info.unreadEffects.map(
    ([slot, name]) => `FX ${slot} (${name}) has a setting that could not be read. It is kept in the file but not sent.`,
  );
  if (info.missingLines) {
    notes.push(
      `${plural(info.missingLines, "line is", "lines are")} missing from this file. The mixer keeps its own values there, and X AIR Edit may refuse the file.`,
    );
  }
  return notes;
}

const flipped = <T,>(set: ReadonlySet<T>, item: T): ReadonlySet<T> => {
  const next = new Set(set);
  if (!next.delete(item)) next.add(item);
  return next;
};

function Open({ info, onEdit }: { info: FileInfo; onEdit(): void }) {
  const { sending, report, choice } = useFile();
  const { channel, leftParts: left, leftGroups } = choice;
  const status = useStatus();
  const editable = useEditable();
  const { on, muted } = usePaSolo();
  const soloing = on || muted.length > 0;
  const [changes, setChanges] = useState<Change[]>();
  const [round, setRound] = useState(0);
  const [checked, setChecked] = useState<{ chosen: string[]; warnings: Warning[] }>();
  const [asking, setAsking] = useState<"send" | "close">();
  const { problem, attempt } = useAttempt();
  // Apart from the rest, so comparing after a failed send does not hide why it failed.
  const { problem: unread, attempt: read } = useAttempt();
  const again = () => setRound((n) => n + 1);

  useEffect(() => {
    if (!editable) return;
    let current = true;
    setChanges(undefined);
    void read(async () => {
      const result = await fileDesk().compare(channel);
      if (current) setChanges(result);
    });
    return () => void (current = false);
  }, [channel, round, editable, read, soloing]);

  const groups = useMemo(() => grouped(changes ?? []), [changes]);
  const names = useMemo(() => newNames(changes ?? []), [changes]);
  const chosen = useMemo(
    () =>
      groups
        .filter((group) => !leftGroups.has(group.id))
        .flatMap((group) => group.changes.filter((change) => !left.has(change.part)))
        .map((change) => change.address),
    [groups, left, leftGroups],
  );
  // The warnings depend on what is chosen, so each choice is checked afresh.
  useEffect(() => {
    if (!changes || !editable) return;
    let current = true;
    void read(async () => {
      const warnings = await fileDesk().check(channel, chosen);
      if (current) setChecked({ chosen, warnings });
    });
    return () => void (current = false);
  }, [changes, chosen, channel, editable, read]);
  const warnings = checked?.chosen === chosen ? checked.warnings : undefined;

  const send = () =>
    attempt(async () => {
      try {
        await fileDesk().send(channel, chosen);
      } finally {
        again();
      }
    });
  const close = () => attempt(() => fileDesk().close());
  const target = status.info?.name || status.info?.model || "the mixer";
  const channelName = useStripName(channels[channel - 1]!);
  const goal = info.kind === "scene" ? target : `Ch ${channel} (${channelName})`;

  return (
    <div className="file">
      <header className="file-head">
        <h2 title={info.name}>{info.name}</h2>
        <span className="quiet">{info.changed ? "Not Saved" : info.kind === "scene" ? "Scene" : "Channel Strip"}</span>
        <div className="file-actions">
          <button className="button" onClick={onEdit}>
            Edit
          </button>
          <button className="button" disabled={!info.changed} onClick={() => attempt(() => fileDesk().save())}>
            Save
          </button>
          <button className="button" onClick={() => attempt(() => fileDesk().save(true))}>
            Save As
          </button>
          <button
            className="button"
            disabled={sending}
            onClick={() => (info.changed ? setAsking("close") : void close())}
          >
            Close
          </button>
        </div>
      </header>
      {notesFor(info).map((note) => (
        <p key={note} className="quiet">
          {note}
        </p>
      ))}
      {[problem, unread].map(
        (text, i) =>
          text && (
            <p key={i} className="problem" role="alert">
              {text}
            </p>
          ),
      )}
      {report && <Report report={report} />}
      <div className="file-body">
        <fieldset className="file-parts" disabled={sending}>
          <legend>Send These Parts</legend>
          {PARTS.map(({ id, label }) => {
            const count = changes?.filter((change) => change.part === id).length ?? 0;
            return (
              <label key={id} className="file-part" data-empty={count === 0}>
                <input type="checkbox" checked={!left.has(id)} onChange={() => fileDesk().choose({ leftParts: flipped(left, id) })} />
                <span>{label}</span>
                <span className="quiet">{changes ? count : ""}</span>
              </label>
            );
          })}
        </fieldset>
        <div className="file-changes">
          {!changes && !unread && <p className="quiet">Comparing with {goal}…</p>}
          {changes && !groups.length && <p className="quiet">Nothing differs. {goal} already matches this file.</p>}
          <ul>
            {groups.map((group) => (
              <Group
                key={group.id}
                group={group}
                incoming={names.get(`${group.id}/config/name`)}
                left={left}
                off={leftGroups.has(group.id)}
                onTick={() => fileDesk().choose({ leftGroups: flipped(leftGroups, group.id) })}
              />
            ))}
          </ul>
        </div>
      </div>
      {/* Below the lists, so that ticking a part does not move the next one. */}
      {warnings && warnings.length > 0 && <Warnings warnings={warnings} names={names} />}
      {soloing && <p className="quiet">To send this, turn off Solo in PA first. It mutes strips on its own, which would mix with what the file sends.</p>}
      <footer className="file-foot">
        {info.kind === "preset" && <ChannelSelect label="Send To" value={channel} onChange={(n) => fileDesk().choose({ channel: n })} />}
        <button className="button button-quiet" disabled={sending || !editable} onClick={again}>
          Compare Again
        </button>
        {sending ? (
          <>
            <div
              className="file-progress"
              role="progressbar"
              aria-label="Sending"
              aria-valuenow={Math.round((status.sending ?? 0) * 100)}
            >
              <div style={{ transform: `scaleX(${status.sending ?? 0})` }} />
            </div>
            <button className="button" onClick={() => attempt(() => fileDesk().stop())}>
              Stop
            </button>
          </>
        ) : (
          <button
            className="button button-primary"
            disabled={!editable || !chosen.length || !warnings || soloing}
            onClick={() => setAsking("send")}
          >
            {chosen.length ? `Send ${plural(chosen.length, "Change")}` : "Nothing to Send"}
          </button>
        )}
      </footer>
      {asking === "send" && warnings && chosen.length > 0 && (
        <Confirm
          title={`Send ${plural(chosen.length, "Change")} to ${goal}?`}
          action={warnings.length ? "Send Anyway" : "Send"}
          onConfirm={() => void send()}
          onClose={() => setAsking(undefined)}
        >
          {warnings.length > 0 ? (
            <Warnings warnings={warnings} names={names} />
          ) : (
            <p className="quiet">You will hear this at once. It cannot be undone, except by loading a snapshot.</p>
          )}
        </Confirm>
      )}
      {asking === "close" && (
        <Confirm
          title={`Close ${info.name} Without Saving?`}
          action="Close Without Saving"
          onConfirm={() => void close()}
          onClose={() => setAsking(undefined)}
        >
          <p className="quiet">Your changes will be lost.</p>
        </Confirm>
      )}
    </div>
  );
}

export function FileView({ onEdit }: { onEdit(): void }) {
  const { id, info } = useFile();
  return info ? <Open key={id} info={info} onEdit={onEdit} /> : <Start onEdit={onEdit} />;
}
