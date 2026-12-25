import { useCallback, useState, useSyncExternalStore } from "react";
import { useFile } from "../lib/files";
import { mixer, useNumber } from "../lib/store";
import { snapshotName } from "../lib/strips";
import { Confirm, useEditable } from "../ui/controls";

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

export function SnapshotsView() {
  const names = useSnapshotNames();
  const current = useNumber("/-snap/index");
  const editable = useEditable();
  // Saving now would keep half of the old mix and half of the file.
  const sending = useFile().sending;
  const [selected, setSelected] = useState<number>();
  const [showEmpty, setShowEmpty] = useState(false);
  const [saving, setSaving] = useState<string>();

  const nameOfSlot = (slot: number) => names[slot - 1] ?? "";
  const used = SLOTS.filter(nameOfSlot);
  const previous = used.findLast((slot) => slot < current);
  const next = used.find((slot) => slot > current);
  const load = (slot: number) => {
    mixer().trigger("/-snap/load", slot);
    setSelected(undefined);
  };
  const save = (slot: number, name: string) => {
    mixer().set("/-snap/name", name);
    mixer().trigger("/-snap/save", slot);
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
          disabled={!editable || !selected || sending}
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
      <ol className="snapshot-list">
        {visible.map((slot) => (
          <li key={slot}>
            <button
              className="snapshot"
              aria-pressed={slot === selected}
              aria-current={slot === current}
              onClick={() => setSelected(slot === selected ? undefined : slot)}
            >
              <span className="snapshot-slot">{slot}</span>
              <span className="snapshot-name">{nameOfSlot(slot) || "Empty"}</span>
            </button>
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
              maxLength={31}
              onChange={(event) => setSaving(event.target.value.replace(/[^\x20-\x7e]/g, ""))}
            />
          </label>
        </Confirm>
      )}
    </div>
  );
}
