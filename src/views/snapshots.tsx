import { useCallback, useRef, useState, useSyncExternalStore } from "react";
import { paSolo, usePaSolo } from "../lib/pa-solo";
import { SLOTS, inOrder, isSlotOrder, setlist, useSetlist } from "../lib/setlist";
import { mixer, useNumber, useSending } from "../lib/store";
import { snapshotName } from "../lib/strips";
import { Confirm, useEditable } from "../ui/controls";
import { RemoteButton } from "../ui/phone-remote";
import { useReorder } from "../ui/reorder";

const printable = (text: string) => text.replace(/[^\x20-\x7e]/g, "");
/** The longest name the mixer keeps for a snapshot. */
const NAME_LIMIT = 31;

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

interface PickProps {
  slot: number;
  /** Where it comes in the show. Empty slots have no place. */
  place?: number;
  name: string;
  current: boolean;
  selected: boolean;
  onPick(): void;
}

function Pick({ slot, place, name, current, selected, onPick }: PickProps) {
  return (
    <button className="snapshot-pick" aria-pressed={selected} aria-current={current} onClick={onPick}>
      <span className="snapshot-place">{place}</span>
      <span className="snapshot-name">{name}</span>
      <span className="snapshot-slot">Slot {slot}</span>
    </button>
  );
}

export function SnapshotsView() {
  const names = useSnapshotNames();
  const current = useNumber("/-snap/index");
  const editable = useEditable();
  // Saving now would keep half of the old mix and half of the file.
  const sending = useSending();
  const blocked = usePaSolo().muted.length > 0;
  const [selected, setSelected] = useState<number>();
  const [showEmpty, setShowEmpty] = useState(false);
  const [saving, setSaving] = useState<string>();
  const [renaming, setRenaming] = useState<number>();
  const [resetting, setResetting] = useState(false);
  const { songs, ready, problem } = useSetlist();

  const nameOfSlot = (slot: number) => names[slot - 1] ?? "";
  const order = inOrder(names, songs, current);
  const place = order.indexOf(current);
  const previous = place > 0 ? order[place - 1] : undefined;
  const next = order[place + 1];
  const list = useReorder(order, (moved) => setlist().arrange(moved));
  const load = (slot: number) => {
    // Otherwise it would unmute strips that the snapshot wants muted.
    paSolo().turnOff();
    mixer().trigger("/-snap/load", slot);
    setSelected(undefined);
  };
  const save = (slot: number, name: string) => {
    setlist().renamed(slot, name);
    mixer().set("/-snap/name", name);
    mixer().trigger("/-snap/save", slot);
  };
  const rename = (slot: number, name?: string) => {
    if (name && name !== nameOfSlot(slot)) {
      setlist().renamed(slot, name);
      mixer().set(snapshotName(slot), name);
    }
    setRenaming(undefined);
  };
  const pick = (slot: number) => ({
    slot,
    current: slot === current,
    selected: slot === selected,
    onPick: () => setSelected(slot === selected ? undefined : slot),
  });
  const empty = showEmpty ? SLOTS.filter((slot) => !order.includes(slot)) : [];

  return (
    <div className="snapshots">
      <div className="snapshot-stage">
        <button className="snapshot-jump" disabled={!editable || !ready || !previous} onClick={() => previous && load(previous)}>
          <span>Previous</span>
          <strong>{!ready ? "–" : previous ? nameOfSlot(previous) : "Start of List"}</strong>
        </button>
        <div className="snapshot-now">
          <span>Now</span>
          <strong>{nameOfSlot(current) || (ready ? "No Snapshot Loaded" : "–")}</strong>
        </div>
        <button className="snapshot-jump snapshot-next" disabled={!editable || !ready || !next} onClick={() => next && load(next)}>
          <span>Next</span>
          <strong>{!ready ? "–" : next ? nameOfSlot(next) : "End of List"}</strong>
        </button>
      </div>
      <div className="snapshot-bar">
        <label className="check">
          <input type="checkbox" checked={showEmpty} onChange={(event) => setShowEmpty(event.target.checked)} />
          Show Empty Slots
        </label>
        <RemoteButton />
        <button className="button" disabled={!ready || isSlotOrder(order)} onClick={() => setResetting(true)}>
          Slot Order
        </button>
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
      {problem && <p className="problem" role="alert">{problem}</p>}
      <div className="snapshot-scroll" ref={list.scroller} data-dragging={list.dragged !== undefined}>
        <ol className="snapshot-list">
          {list.order.map((slot, i) => (
            <li key={slot} data-id={slot}>
              <div className="snapshot" data-current={slot === current} data-selected={slot === selected || slot === list.dragged}>
                <button
                  className="snapshot-grip"
                  disabled={!ready}
                  aria-label={`Move ${nameOfSlot(slot)}, ${i + 1} of ${order.length}`}
                  title="Drag to Move"
                  {...list.handle(slot)}
                >
                  <svg viewBox="0 0 10 16" aria-hidden="true">
                    <path d="M2 3h0M8 3h0M2 8h0M8 8h0M2 13h0M8 13h0" />
                  </svg>
                </button>
                {slot === renaming && editable ? (
                  <Rename name={nameOfSlot(slot)} onDone={(name) => rename(slot, name)} />
                ) : (
                  <Pick {...pick(slot)} place={i + 1} name={nameOfSlot(slot)} />
                )}
              </div>
            </li>
          ))}
          {empty.map((slot) => (
            <li key={slot}>
              <div className="snapshot" data-selected={slot === selected}>
                <Pick {...pick(slot)} name="Empty" />
              </div>
            </li>
          ))}
        </ol>
        {order.length + empty.length === 0 && <p className="quiet">No snapshots yet. Turn on Show Empty Slots to save one.</p>}
      </div>
      {resetting && (
        <Confirm title="Go Back to Slot Order?" action="Use Slot Order" onConfirm={() => setlist().arrange(SLOTS)} onClose={() => setResetting(false)}>
          <p className="quiet">Your own order is lost. The snapshots stay as they are.</p>
        </Confirm>
      )}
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
