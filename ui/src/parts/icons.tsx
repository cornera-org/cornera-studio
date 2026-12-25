/** Line icons on a grid of 20. */
const PATHS = {
  library: "M3 5h14M3 10h14M3 15h14",
  laps: "M5 18V3h9l-2 3.5 2 3.5H5",
  channels: "M2 10c1.5-6 3-6 4.5 0s3 6 4.5 0 3-6 4.5 0 1.5 3 2.5 1",
  maths: "M12 4c-3-1-4 1-4.5 4L6 16M5 9h6M12 11l5 6M17 11l-5 6",
  tracks: "M6 17h7a3 3 0 0 0 0-6H8a4 4 0 0 1 0-8h6",
  settings: "M3 6h8M15 6h2M3 14h2M9 14h8M13 4v4M7 12v4",
  traces: "M2 13l4-6 4 5 3-8 5 7",
  map: "M5 16c-4-3-2-9 2-9 3 0 3 3 5 3s2-6 5-4 1 9-3 10z",
  sectors: "M3 4h14v12H3zM3 8h14M8 8v8",
  corners: "M4 17V9a5 5 0 0 1 5-5h8M13 1l4 3-4 3",
  summary: "M10 5v5l3 2M10 2a8 8 0 1 0 0 16 8 8 0 0 0 0-16",
  report: "M3 4h14M3 8h14M3 12h14M3 16h14M9 4v12",
  histogram: "M3 17v-5h3v5M8 17V5h3v12M13 17V9h3v8",
  scatter: "M4 13h.01M7 9h.01M9 13h.01M11 7h.01M13 10h.01M16 5h.01M15 13h.01",
  values: "M3 14a7 7 0 1 1 14 0M10 13l3-5",
  notes: "M4 5h12M4 10h12M4 15h7",
  plus: "M10 4v12M4 10h12",
  close: "M5 5l10 10M15 5L5 15",
  more: "M10 5h.01M10 10h.01M10 15h.01",
  down: "M5 8l5 5 5-5",
  up: "M5 12l5-5 5 5",
  sidebar: "M3 4h14v12H3zM8 4v12",
  search: "M9 4a5 5 0 1 0 0 10 5 5 0 0 0 0-10M13 13l4 4",
  keyboard: "M2.5 5.5h15v9h-15zM6 8.5h.01M9 8.5h.01M12 8.5h.01M15 8.5h.01M6.5 11.5h7",
  fit: "M4 8V4h4M16 8V4h-4M4 12v4h4M16 12v4h-4",
  play: "M6 4.5l10 5.5-10 5.5z",
  pause: "M6 4.5h3v11H6zM11 4.5h3v11h-3z",
  maximize: "M4 9V4h5M16 9V4h-5M16 11v5h-5M4 11v5h5",
  minimize: "M9 4v5H4M11 4v5h5M11 16v-5h5M9 16v-5H4",
  back: "M12 5l-5 5 5 5M7 10h9",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 20 20"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}

/** Cornera's mark. */
export function Mark() {
  return (
    <svg viewBox="16 14 88 92" aria-hidden="true">
      <g transform="translate(60 60) skewX(-7) translate(-58 -60)">
        <path fill="currentColor" d="M95 18H46L19 45v15.1l19-6.6v-.63L53.87 37H95Z" />
        <path fill="var(--accent)" d="M19 66.5V75l27 27h50V83H53.87L38 67.13V59.9Z" />
      </g>
    </svg>
  );
}
