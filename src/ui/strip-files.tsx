import { useState } from "react";
import { plural } from "../lib/describe";
import { rosterDesk, useRoster } from "../lib/roster";
import { Confirm } from "./controls";

/** Takes all strips to another computer, or replaces them with a file. */
export function StripFiles({ attempt }: { attempt(act: () => Promise<unknown>): Promise<void> }) {
  const { roster } = useRoster();
  const [incoming, setIncoming] = useState<{ name: string; people: number; strips: number }>();
  const had = roster?.people.length ?? 0;
  return (
    <>
      <button className="button" onClick={() => attempt(async () => setIncoming(await rosterDesk().import()))}>
        Import
      </button>
      <button className="button" disabled={!had} onClick={() => attempt(() => rosterDesk().export())}>
        Export
      </button>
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
    </>
  );
}
