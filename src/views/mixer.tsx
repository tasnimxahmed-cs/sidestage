import { useEffect, useRef, useState } from "react";
import { layers, main, sendTargets, type LayerId, type Strip } from "../lib/strips";
import { paginate } from "../lib/pages";
import { useStripName } from "../ui/controls";
import { StripView } from "../ui/strip";

const NARROWEST_STRIP = 58;
const GAP = 6;

/** Works out how many strips fit, so none is ever cut off or shrunk too far. */
function usePageSize() {
  const ref = useRef<HTMLDivElement>(null);
  const [fits, setFits] = useState(16);
  useEffect(() => {
    if (!ref.current) return;
    const observer = new ResizeObserver(([entry]) => {
      const width = entry?.contentRect.width ?? 0;
      setFits(Math.max(1, Math.floor((width + GAP) / (NARROWEST_STRIP + GAP))));
    });
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, []);
  return { ref, fits };
}

function SendButton({ strip, active, onClick }: { strip: Strip; active: boolean; onClick(): void }) {
  const name = useStripName(strip);
  return (
    <button className="segment" aria-pressed={active} onClick={onClick}>
      {name}
    </button>
  );
}

/** What the Mixer shows. Its owner keeps it, so looking at another tab forgets nothing. */
export interface MixerPlace {
  layer: LayerId;
  /** The send the faders set. Left out for the main mix. */
  send?: string;
  page: number;
}

export const START_PLACE: MixerPlace = { layer: "inputs", page: 0 };

export function MixerView({
  place,
  onPlace,
  onOpen,
}: {
  place: MixerPlace;
  onPlace(place: MixerPlace): void;
  onOpen(strip: Strip): void;
}) {
  const { layer: layerId, send, page } = place;
  const { ref, fits } = usePageSize();

  const layer = layers.find((l) => l.id === layerId) ?? layers[0];
  const pages = paginate<Strip>(layer.strips, fits);
  const shownPage = Math.min(page, pages.length - 1);
  const canShowSends = layerId === "inputs" || layerId === "returns";
  const activeSend = canShowSends ? send : undefined;
  const target = sendTargets.find((t) => t.send === activeSend)?.strip;
  let first = 1;

  return (
    <div className="mixer" data-sends={activeSend !== undefined}>
      <div className="mixer-bar">
        <div className="segments" role="group" aria-label="Strips to Show">
          {layers.map((l) => (
            <button
              key={l.id}
              className="segment"
              aria-pressed={l.id === layerId}
              onClick={() => onPlace({ ...place, layer: l.id, page: 0 })}
            >
              {l.label}
            </button>
          ))}
        </div>
        {pages.length > 1 && (
          <div className="segments" role="group" aria-label="Page">
            {pages.map((strips, i) => {
              const label = `${first} to ${first + strips.length - 1}`;
              first += strips.length;
              return (
                <button key={i} className="segment" aria-pressed={i === shownPage} onClick={() => onPlace({ ...place, page: i })}>
                  {label}
                </button>
              );
            })}
          </div>
        )}
        {canShowSends && (
          <div className="segments segments-sends" role="group" aria-label="What the Faders Control">
            <span className="segments-label">Faders Set</span>
            <button className="segment" aria-pressed={!activeSend} onClick={() => onPlace({ ...place, send: undefined })}>
              Main Mix
            </button>
            {sendTargets.map((t) => (
              <SendButton
                key={t.send}
                strip={t.strip}
                active={t.send === activeSend}
                onClick={() => onPlace({ ...place, send: t.send })}
              />
            ))}
          </div>
        )}
      </div>
      <div className="strips">
        <div className="strips-page" ref={ref}>
          {pages[shownPage]?.map((strip) => (
            <StripView key={strip.id} strip={strip} send={activeSend} onOpen={onOpen} />
          ))}
        </div>
        <StripView key={(target ?? main).id} strip={target ?? main} onOpen={onOpen} />
      </div>
    </div>
  );
}
