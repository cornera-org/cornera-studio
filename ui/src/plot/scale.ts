/** Round steps for an axis: about `count` of them between two values. */
export function niceStep(span: number, count: number): number {
  if (!(span > 0) || !(count > 0)) return 1;
  const rough = span / count;
  const power = 10 ** Math.floor(Math.log10(rough));
  const part = rough / power;
  const nice = part <= 1 ? 1 : part <= 2 ? 2 : part <= 2.5 ? 2.5 : part <= 5 ? 5 : 10;
  return nice * power;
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
