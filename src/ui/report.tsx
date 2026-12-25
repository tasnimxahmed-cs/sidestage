import { useCallback, useState } from "react";
import { GROUPS, describe, isUrgent, plural, stripOf, warningText } from "../lib/describe";
import { mixer } from "../lib/store";
import { channels, nameOf } from "../lib/strips";
import type { SendReport, Warning } from "../lib/types";

/** Runs something that can fail and keeps what went wrong for the screen. */
export function useAttempt() {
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

/** What could be loud about sending something. */
export function Warnings({ warnings, names }: {
  warnings: Warning[];
  /** Names that strips would get, by their address. */
  names?: ReadonlyMap<string, string>;
}) {
  const store = mixer();
  const name = (channel: number) => {
    const address = nameOf(channels[channel - 1]!);
    return names?.get(address) ?? String(store.get(address) ?? "");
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

/** How sending ended. */
export function Report({ report }: { report: SendReport }) {
  const { end, confirmed, total, failed } = report;
  const text = {
    finished: failed.length
      ? `Sent ${confirmed} of ${total}. The mixer did not accept the rest.`
      : `Sent. The mixer confirmed all ${total}.`,
    notSafe: "Stopped to be safe. Something had to be muted or turned down first, and the mixer did not confirm it. Nothing was turned up.",
    stopped: `Stopped after ${confirmed} of ${total}. The rest was not sent.`,
    lost: `The connection dropped after ${confirmed} of ${total}. The rest will not be sent later. Look again once the mixer is back.`,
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
