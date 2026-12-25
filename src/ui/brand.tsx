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

/** How far each light is from you: even steps along the floor, so they crowd together in the distance. */
const DISTANCES = [8.2, 6.4, 5, 3.9, 3, 2.3, 1.75, 1.3, 1];
const HORIZON = { x: 40, y: 150 };

/** Running lights along the edge of a dark stage, which is where the app's blue comes from. */
export function RunningLights() {
  return (
    <svg className="running-lights" viewBox="0 0 600 420" preserveAspectRatio="xMaxYMax meet" aria-hidden="true">
      <defs>
        <radialGradient id="light-glow">
          <stop className="light-stop" offset="0" stopOpacity="0.55" />
          <stop className="light-stop" offset="0.35" stopOpacity="0.16" />
          <stop className="light-stop" offset="1" stopOpacity="0" />
        </radialGradient>
      </defs>
      {DISTANCES.map((distance) => {
        const size = 1 / distance;
        const x = HORIZON.x + 520 * size;
        const y = HORIZON.y + 215 * size;
        return (
          <g key={distance} opacity={0.3 + 0.55 * size}>
            {/* The pool of light on the floor, seen at a low angle. */}
            <ellipse cx={x} cy={y + 9 * size} rx={150 * size} ry={34 * size} fill="url(#light-glow)" />
            <circle cx={x} cy={y} r={38 * size} fill="url(#light-glow)" />
            <circle className="light" cx={x} cy={y} r={6.5 * size} />
          </g>
        );
      })}
    </svg>
  );
}
