/** Round steps for an axis: about `count` of them between two values. */
export function niceStep(span: number, count: number): number {
  if (!(span > 0) || !(count > 0)) return 1;
  const rough = span / count;
  const power = 10 ** Math.floor(Math.log10(rough));
  const part = rough / power;
  const nice = part <= 1 ? 1 : part <= 2 ? 2 : part <= 5 ? 5 : 10;
  return nice * power;
}

/** Round steps in seconds, where 60 is rounder than 100. */
export function niceTimeStep(span: number, count: number): number {
  const rough = span / count;
  if (rough <= 5) return niceStep(span, count);
  const steps = [10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];
  return steps.find((it) => it >= rough) ?? 3600 * niceStep(span / 3600, count);
}

/** How many decimals it takes to write a round value. */
export function placesOf(value: number): number {
  // Tiny ones would be written as 1e-7.
  return (String(Number(value.toFixed(6))).split(".")[1] ?? "").length;
}

export function ticks(from: number, to: number, step: number): number[] {
  const found: number[] = [];
  for (let index = Math.ceil(from / step - 1e-9); index * step <= to + step * 1e-9; index++) {
    found.push(index * step);
  }
  return found;
}

/** A range with round ends around some values. */
export function niceRange(min: number, max: number): [number, number] {
  if (!(min <= max)) return [0, 1];
  if (min === max) return [min - 1, max + 1];
  const step = niceStep(max - min, 4) / 2;
  return [Math.floor(min / step + 1e-6) * step, Math.ceil(max / step - 1e-6) * step];
}
