/** Numbers for the screen. */

const MINUS = "−";

export function number(value: number | null | undefined, decimals: number): string {
  if (value == null || !Number.isFinite(value)) return "–";
  const text = Math.abs(value).toFixed(decimals);
  return value < 0 && Number(text) !== 0 ? MINUS + text : text;
}

export function signed(value: number | null | undefined, decimals: number): string {
  const text = number(value, decimals);
  return value != null && value > 0 && Number(text) !== 0 ? `+${text}` : text;
}

/** 97.633 is 1:37.633, and 14141 is 3:55:41. */
export function lapTime(seconds: number | null | undefined, decimals = 3): string {
  if (seconds == null || !Number.isFinite(seconds)) return "–";
  const factor = 10 ** decimals;
  const whole = Math.round(Math.abs(seconds) * factor);
  const minutes = Math.floor(whole / factor / 60);
  const rest = ((whole - minutes * 60 * factor) / factor).toFixed(decimals);
  const hours = Math.floor(minutes / 60);
  const before = hours > 0 ? `${hours}:${String(minutes % 60).padStart(2, "0")}` : minutes;
  const text =
    minutes > 0 ? `${before}:${rest.padStart(decimals > 0 ? 3 + decimals : 2, "0")}` : rest;
  return seconds < 0 ? MINUS + text : text;
}

/** A place on a lap: 850 m, 1.25 km. */
export function metres(value: number, step = 1): string {
  if (step >= 100 && value >= 1000) return `${Number((value / 1000).toFixed(2))} km`;
  return `${value.toFixed(step < 1 ? 1 : 0)} m`;
}

export function kilometres(value: number | null): string {
  if (value === null) return "–";
  return `${(value / 1000).toFixed(value < 100_000 ? 1 : 0)} km`;
}

/** How many decimals a scale of this size needs. */
export function decimalsFor(span: number): number {
  if (!(span > 0)) return 0;
  return Math.max(0, Math.min(6, 2 - Math.floor(Math.log10(span))));
}

export function bytes(value: number): string {
  const units = ["B", "kB", "MB", "GB"];
  let size = value;
  let unit = 0;
  while (size >= 1000 && unit < units.length - 1) {
    size /= 1000;
    unit++;
  }
  return `${size.toFixed(unit === 0 || size >= 100 ? 0 : 1)} ${units[unit]}`;
}
