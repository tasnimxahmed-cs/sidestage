import { useCallback, useState, useSyncExternalStore } from "react";
import { mixer, useNumber } from "../lib/store";
import { sceneName } from "../lib/strips";
import { Confirm, useEditable } from "../ui/controls";

const SLOTS = Array.from({ length: 64 }, (_, i) => i + 1);

function useSceneNames(): string[] {
  const store = mixer();
  const subscribe = useCallback(
    (listener: () => void) => {
      const stops = SLOTS.map((slot) => store.subscribe(sceneName(slot), listener));
      return () => stops.forEach((stop) => stop());
    },
    [store],
  );
  // Names cannot contain line breaks, so this joins and splits safely.
  return useSyncExternalStore(subscribe, () =>
    SLOTS.map((slot) => store.get(sceneName(slot)) ?? "").join("\n"),
  ).split("\n");
}

export function ScenesView() {
  const names = useSceneNames();
  const current = useNumber("/-snap/index");
  const editable = useEditable();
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
    <div className="scenes">
      <div className="scene-stage">
        <button className="scene-jump" disabled={!editable || !previous} onClick={() => previous && load(previous)}>
          <span>Previous</span>
          <strong>{previous ? nameOfSlot(previous) : "Start of list"}</strong>
        </button>
        <div className="scene-now">
          <span>Now</span>
          <strong>{nameOfSlot(current) || "No scene loaded"}</strong>
        </div>
        <button className="scene-jump scene-next" disabled={!editable || !next} onClick={() => next && load(next)}>
          <span>Next</span>
          <strong>{next ? nameOfSlot(next) : "End of list"}</strong>
        </button>
      </div>
      <div className="scene-bar">
        <label className="check">
          <input type="checkbox" checked={showEmpty} onChange={(event) => setShowEmpty(event.target.checked)} />
          Show empty slots
        </label>
        <button
          className="button"
          disabled={!editable || !selected}
          onClick={() => selected && setSaving(nameOfSlot(selected))}
        >
          Save mix here
        </button>
        <button
          className="button button-primary"
          disabled={!editable || !selected || !nameOfSlot(selected)}
          onClick={() => selected && load(selected)}
        >
          Load scene
        </button>
      </div>
      <ol className="scene-list">
        {visible.map((slot) => (
          <li key={slot}>
            <button
              className="scene"
              aria-pressed={slot === selected}
              aria-current={slot === current}
              onClick={() => setSelected(slot === selected ? undefined : slot)}
            >
              <span className="scene-slot">{slot}</span>
              <span className="scene-name">{nameOfSlot(slot) || "Empty"}</span>
            </button>
          </li>
        ))}
        {visible.length === 0 && <li className="scene-none">No saved scenes yet. Show empty slots to save one.</li>}
      </ol>
      {selected !== undefined && saving !== undefined && (
        <Confirm
          title={nameOfSlot(selected) ? `Replace “${nameOfSlot(selected)}”?` : `Save to slot ${selected}`}
          action={nameOfSlot(selected) ? "Replace scene" : "Save scene"}
          onConfirm={() => save(selected, saving.trim() || `Scene ${selected}`)}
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
