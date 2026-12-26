/** The app's icon, drawn from the same shapes as `src-tauri/icons`. */
export function Logo() {
  return (
    <svg className="logo" viewBox="32 32 448 448" aria-hidden="true">
      <rect className="logo-case" x="32" y="32" width="448" height="448" rx="105" />
      {[107, 218.5, 330].map((x) => (
        <rect key={x} className="logo-groove" x={x} y="107" width="75" height="298" rx="37.5" />
      ))}
      <rect className="logo-handle" x="114.5" y="260" width="60" height="75" rx="23" />
      <rect className="logo-handle logo-handle-lit" x="226" y="150" width="60" height="75" rx="23" />
      <rect className="logo-handle" x="337.5" y="215" width="60" height="75" rx="23" />
    </svg>
  );
}

/** How far away each piece of tape begins: even steps along the floor, so they crowd together in the distance. */
const DISTANCES = [8.2, 6.4, 5, 3.9, 3, 2.3, 1.75, 1.3, 1];
const HORIZON = { x: 40, y: 150 };
/** Each piece ends this much further away, and is this wide on the floor. */
const LENGTH = 1.13;
const WIDTH = 15;

/** Where a spot on the floor appears, `across` to the side of the line of tape. */
function seen(distance: number, across: number) {
  return `${HORIZON.x + (520 + across) / distance},${HORIZON.y + 215 / distance}`;
}

/** Glow tape along the edge of a dark stage, which is where the app's green comes from. */
export function GlowTape() {
  return (
    <svg className="glow-tape" viewBox="0 0 600 420" preserveAspectRatio="xMaxYMax meet" aria-hidden="true">
      <defs>
        <radialGradient id="tape-glow">
          <stop className="tape-glow" offset="0" stopOpacity="0.3" />
          <stop className="tape-glow" offset="0.4" stopOpacity="0.08" />
          <stop className="tape-glow" offset="1" stopOpacity="0" />
        </radialGradient>
      </defs>
      {DISTANCES.map((distance) => {
        const size = 1 / distance;
        const middle = 1 / (distance * ((1 + LENGTH) / 2));
        const far = distance * LENGTH;
        return (
          <g key={distance} opacity={0.3 + 0.6 * size}>
            {/* The little light it throws on the floor, seen at a low angle. */}
            <ellipse cx={HORIZON.x + 520 * middle} cy={HORIZON.y + 215 * middle} rx={120 * size} ry={34 * size} fill="url(#tape-glow)" />
            <polygon className="tape" points={[seen(distance, -WIDTH), seen(distance, WIDTH), seen(far, WIDTH), seen(far, -WIDTH)].join(" ")} />
          </g>
        );
      })}
    </svg>
  );
}
