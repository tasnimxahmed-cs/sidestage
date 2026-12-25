import { useState } from "react";
import { COLORS } from "../lib/describe";
import { useDesk, useKnown, useNumber, useText } from "../lib/store";
import { colorOf, nameOf, type Strip } from "../lib/strips";
import { useEditable } from "./controls";

/** X AIR Edit stops here too. */
const NAME_LIMIT = 12;

/** A strip's name and label color. */
export function Identity({ strip }: { strip: Strip }) {
  const desk = useDesk();
  const name = useText(nameOf(strip));
  const color = useNumber(colorOf(strip));
  const colored = useKnown(colorOf(strip));
  const editable = useEditable(nameOf(strip));
  const [draft, setDraft] = useState<string>();
  const shown = draft ?? name;
  const full = draft !== undefined && draft.length >= NAME_LIMIT;
  const save = () => {
    if (draft !== undefined && draft !== name) desk.set(nameOf(strip), draft.trim());
    setDraft(undefined);
  };
  return (
    <div className="identity">
      <input
        className="identity-name"
        aria-label="Name"
        placeholder={strip.fallback}
        maxLength={NAME_LIMIT}
        disabled={!editable}
        aria-describedby={full ? "name-limit" : undefined}
        value={shown}
        onChange={(event) => setDraft(event.target.value.replace(/[^\x20-\x7e]/g, ""))}
        onBlur={save}
        onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
      />
      {full && (
        <span id="name-limit" className="card-note" role="status">
          {draft.length} of {NAME_LIMIT}
        </span>
      )}
      <div className="swatches" role="group" aria-label="Color">
        {COLORS.map((label, i) => (
          <button
            key={label}
            className={`swatch label-${i}`}
            aria-label={label}
            title={label}
            aria-pressed={colored && color % 8 === i}
            disabled={!editable}
            onClick={() => desk.set(colorOf(strip), i)}
          />
        ))}
      </div>
    </div>
  );
}
