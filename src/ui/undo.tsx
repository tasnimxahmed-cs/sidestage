import { useEffect, useEffectEvent, useState } from "react";
import { describe, stripOf } from "../lib/describe";
import { EFFECTS } from "../lib/effects";
import { isRisky, watchGestures, type HistoryState, type Step } from "../lib/history";
import { useDesk, useHasSound, useHistory, type MixerStore } from "../lib/store";
import { nameOf } from "../lib/strips";
import { Confirm, useEditable } from "./controls";

type Way = "undo" | "redo";
const WORDS = { undo: "Undo", redo: "Redo" };
const NOTE_MS = 4_000;

const isMac = /Mac/.test(navigator.userAgent);
const KEYS = isMac ? { undo: "⌘Z", redo: "⇧⌘Z" } : { undo: "Ctrl+Z", redo: "Ctrl+Shift+Z" };

/** `Bass: Fader`, or `Bass: EQ Band 2 Frequency and 1 more`. */
function nameStep(desk: MixerStore, { changes }: Step) {
  const [first = ""] = changes.keys();
  const { group, label } = describe(first, (slot) => EFFECTS[Number(desk.get(`/fx/${slot}/type`))]);
  const strip = stripOf(group);
  const where = strip && `${desk.get(nameOf(strip)) || strip.fallback}: `;
  return `${where ?? ""}${label}${changes.size > 1 ? ` and ${changes.size - 1} more` : ""}`;
}

function report(desk: MixerStore, { way, step, kept }: NonNullable<HistoryState["last"]>) {
  const name = nameStep(desk, step);
  const done = way === "undo" ? "Undone" : "Redone";
  if (kept === step.changes.size) return `Not ${done.toLowerCase()}. Something else has changed it since. ${name}`;
  return kept ? `${done}, except ${kept} that something else has changed since. ${name}` : `${done}. ${name}`;
}

const Arrow = ({ way }: { way: Way }) => (
  <svg viewBox="0 0 20 20" aria-hidden="true" style={way === "redo" ? { transform: "scaleX(-1)" } : undefined}>
    <path d="M7.5 4 3.5 8l4 4M4 8h7.5a4.2 4.2 0 0 1 0 8.4H8" />
  </svg>
);

/** Undo and redo for the desk they are drawn for: the mixer, or the file being edited. */
export function UndoButtons() {
  const desk = useDesk();
  const heard = useHasSound();
  const editable = useEditable();
  const state = useHistory();
  const [asking, setAsking] = useState<{ way: Way; step: Step }>();
  const [hidden, setHidden] = useState(state.last?.id);
  const { last } = state;

  const go = (way: Way) => {
    const step = state[way];
    if (!step || !editable) return;
    if (heard && isRisky(step)) setAsking({ way, step });
    else desk.history[way]();
  };
  const onKey = useEffectEvent((event: KeyboardEvent) => {
    const key = event.key.toLowerCase();
    if (event.altKey || !(isMac ? event.metaKey : event.ctrlKey)) return;
    const way = key === "z" ? (event.shiftKey ? "redo" : "undo") : key === "y" && !isMac ? "redo" : undefined;
    // A box for text has its own undo, and a question has to be answered first.
    const { target } = event;
    if (!way || (target instanceof HTMLElement && target.closest("input:not([type=checkbox]), textarea, dialog"))) return;
    event.preventDefault();
    // Holding the keys down must not run through the whole list.
    if (!event.repeat && !document.querySelector("dialog[open]")) go(way);
  });

  useEffect(() => watchGestures(window), []);
  useEffect(() => {
    const listener = (event: KeyboardEvent) => onKey(event);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);
  useEffect(() => {
    const timer = setTimeout(() => setHidden(last?.id), NOTE_MS);
    return () => clearTimeout(timer);
  }, [last]);

  return (
    <div className="undo">
      {(["undo", "redo"] as const).map((way) => {
        const step = state[way];
        return (
          <button
            key={way}
            className="toggle"
            disabled={!editable || !step}
            aria-label={WORDS[way]}
            title={`${WORDS[way]} (${KEYS[way]})${step ? `\n${nameStep(desk, step)}` : ""}`}
            onClick={() => go(way)}
          >
            <Arrow way={way} />
          </button>
        );
      })}
      <div className="undo-note" role="status" data-shown={last !== undefined && last.id !== hidden}>
        {last && last.id !== hidden && report(desk, last)}
      </div>
      {asking && (
        <Confirm
          title={`${WORDS[asking.way]} This Change?`}
          action={WORDS[asking.way]}
          // Only if it is still the same one: the list can have been cleared meanwhile.
          onConfirm={() => desk.history.state[asking.way] === asking.step && desk.history[asking.way]()}
          onClose={() => setAsking(undefined)}
        >
          <p>{nameStep(desk, asking.step)}</p>
          <p className="quiet">You will hear this at once, and it could be loud or pop. Turn down the speakers first.</p>
        </Confirm>
      )}
    </div>
  );
}
