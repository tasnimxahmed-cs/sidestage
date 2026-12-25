import { useCallback, useRef, useState, useSyncExternalStore } from "react";
import { useFile } from "../lib/files";
import { paSolo, usePaSolo } from "../lib/pa-solo";
import { mixer, useNumber } from "../lib/store";
import { snapshotName } from "../lib/strips";
import { Confirm, useEditable } from "../ui/controls";

const printable = (text: string) => text.replace(/[^\x20-\x7e]/g, "");
/** The longest name the mixer keeps for a snapshot. */
const NAME_LIMIT = 31;
const SLOTS = Array.from({ length: 64 }, (_, i) => i + 1);

function useSnapshotNames(): string[] {
  const store = mixer();
  const subscribe = useCallback(
    (listener: () => void) => {
      const stops = SLOTS.map((slot) => store.subscribe(snapshotName(slot), listener));
      return () => stops.forEach((stop) => stop());
    },
    [store],
  );
  // Names cannot contain line breaks, so this joins and splits safely.
  return useSyncExternalStore(subscribe, () =>
    SLOTS.map((slot) => store.get(snapshotName(slot)) ?? "").join("\n"),
  ).split("\n");
}

/** Changes a snapshot's name where it stands. An empty name is not taken: the slot would look free. */
function Rename({ name, onDone }: { name: string; onDone(name?: string): void }) {
  const [draft, setDraft] = useState(name);
  const cancelled = useRef(false);
  return (
    <input
      className="snapshot-rename"
      autoFocus
      aria-label={`New name for ${name}`}
      value={draft}
      maxLength={NAME_LIMIT}
      onFocus={(event) => event.target.select()}
      onChange={(event) => setDraft(printable(event.target.value))}
      onBlur={() => onDone(cancelled.current ? undefined : draft.trim() || undefined)}
      onKeyDown={(event) => {
        if (event.key !== "Enter" && event.key !== "Escape") return;
        cancelled.current = event.key === "Escape";
        event.currentTarget.blur();
      }}
    />
  );
}

export function SnapshotsView() {
  const names = useSnapshotNames();
  const current = useNumber("/-snap/index");
  const editable = useEditable();
  // Saving now would keep half of the old mix and half of the file.
  const sending = useFile().sending;
  const blocked = usePaSolo().muted.length > 0;
  const [selected, setSelected] = useState<number>();
  const [showEmpty, setShowEmpty] = useState(false);
  const [saving, setSaving] = useState<string>();
  const [renaming, setRenaming] = useState<number>();

  const nameOfSlot = (slot: number) => names[slot - 1] ?? "";
  const used = SLOTS.filter(nameOfSlot);
  const previous = used.findLast((slot) => slot < current);
  const next = used.find((slot) => slot > current);
  const load = (slot: number) => {
    // Otherwise it would unmute strips that the snapshot wants muted.
    paSolo().turnOff();
    mixer().trigger("/-snap/load", slot);
    setSelected(undefined);
  };
  const save = (slot: number, name: string) => {
    mixer().set("/-snap/name", name);
    mixer().trigger("/-snap/save", slot);
  };
  const rename = (slot: number, name?: string) => {
    if (name && name !== nameOfSlot(slot)) mixer().set(snapshotName(slot), name);
    setRenaming(undefined);
  };
  const visible = showEmpty ? SLOTS : used;

  return (
    <div className="snapshots">
      <div className="snapshot-stage">
        <button className="snapshot-jump" disabled={!editable || !previous} onClick={() => previous && load(previous)}>
          <span>Previous</span>
          <strong>{previous ? nameOfSlot(previous) : "Start of List"}</strong>
        </button>
        <div className="snapshot-now">
          <span>Now</span>
          <strong>{nameOfSlot(current) || "No Snapshot Loaded"}</strong>
        </div>
        <button className="snapshot-jump snapshot-next" disabled={!editable || !next} onClick={() => next && load(next)}>
          <span>Next</span>
          <strong>{next ? nameOfSlot(next) : "End of List"}</strong>
        </button>
      </div>
      <div className="snapshot-bar">
        <label className="check">
          <input type="checkbox" checked={showEmpty} onChange={(event) => setShowEmpty(event.target.checked)} />
          Show Empty Slots
        </label>
        <button
          className="button"
          disabled={!editable || !selected || !nameOfSlot(selected)}
          onClick={() => setRenaming(selected)}
        >
          Rename
        </button>
        <button
          className="button"
          disabled={!editable || !selected || sending || blocked}
          onClick={() => selected && setSaving(nameOfSlot(selected))}
        >
          Save Snapshot
        </button>
        <button
          className="button button-primary"
          disabled={!editable || !selected || !nameOfSlot(selected)}
          onClick={() => selected && load(selected)}
        >
          Load Snapshot
        </button>
      </div>
      {blocked && <p className="quiet">To save, turn off Solo in PA first. It has muted strips that would be saved that way.</p>}
      <ol className="snapshot-list">
        {visible.map((slot) => (
          <li key={slot}>
            {slot === renaming && editable ? (
              <div className="snapshot" aria-current={slot === current}>
                <span className="snapshot-slot">{slot}</span>
                <Rename name={nameOfSlot(slot)} onDone={(name) => rename(slot, name)} />
              </div>
            ) : (
              <button
                className="snapshot"
                aria-pressed={slot === selected}
                aria-current={slot === current}
                onClick={() => setSelected(slot === selected ? undefined : slot)}
              >
                <span className="snapshot-slot">{slot}</span>
                <span className="snapshot-name">{nameOfSlot(slot) || "Empty"}</span>
              </button>
            )}
          </li>
        ))}
        {visible.length === 0 && <li className="snapshot-none">No snapshots yet. Turn on Show Empty Slots to save one.</li>}
      </ol>
      {selected !== undefined && saving !== undefined && (
        <Confirm
          title={nameOfSlot(selected) ? `Replace “${nameOfSlot(selected)}”?` : `Save to Slot ${selected}`}
          action={nameOfSlot(selected) ? "Replace Snapshot" : "Save Snapshot"}
          onConfirm={() => save(selected, saving.trim() || `Snapshot ${selected}`)}
          onClose={() => setSaving(undefined)}
        >
          <label className="field">
            Name
            <input
              value={saving}
              maxLength={NAME_LIMIT}
              onChange={(event) => setSaving(printable(event.target.value))}
            />
          </label>
        </Confirm>
      )}
    </div>
  );
}
