const BLOCK = 64;

/** A channel over a lap, on an even grid that begins at 0. */
export class Line {
  readonly min: number;
  readonly max: number;
  /** The lowest and the highest value of each block, for lines that are far
   * longer than a screen is wide. */
  private blocks: Float32Array | null = null;

  constructor(
    readonly step: number,
    readonly values: Float32Array,
  ) {
    let min = Number.POSITIVE_INFINITY;
    let max = Number.NEGATIVE_INFINITY;
    for (let index = 0; index < values.length; index++) {
      const value = values[index] as number;
      if (value < min) min = value;
      if (value > max) max = value;
    }
    this.min = min;
    this.max = max;
  }

  /** Where it ends, in metres or seconds. */
  get length() {
    return (this.values.length - 1) * this.step;
  }

  /** Nothing outside and in holes. */
  at(place: number): number | null {
    const position = place / this.step;
    const index = Math.floor(position);
    const from = this.values[index];
    if (from === undefined || Number.isNaN(from)) return null;
    const to = this.values[index + 1];
    if (to === undefined || Number.isNaN(to)) return from;
    return from + (to - from) * (position - index);
  }

  /** The value of the nearest point, for channels that jump. */
  near(place: number): number | null {
    const value = this.values[Math.round(place / this.step)];
    return value === undefined || Number.isNaN(value) ? null : value;
  }

  /** Puts the lowest and highest value between two points into `out`. */
  extent(from: number, to: number, out: [number, number]) {
    const { values } = this;
    let min = Number.POSITIVE_INFINITY;
    let max = Number.NEGATIVE_INFINITY;
    let index = Math.max(0, from);
    const end = Math.min(values.length, to);
    while (index < end) {
      if (index % BLOCK === 0 && index + BLOCK <= end) {
        this.blocks ??= this.summarize();
        const block = (index / BLOCK) * 2;
        const low = this.blocks[block] as number;
        const high = this.blocks[block + 1] as number;
        if (low < min) min = low;
        if (high > max) max = high;
        index += BLOCK;
      } else {
        const value = values[index] as number;
        if (value < min) min = value;
        if (value > max) max = value;
        index++;
      }
    }
    out[0] = min;
    out[1] = max;
  }

  private summarize(): Float32Array {
    const { values } = this;
    const blocks = new Float32Array(Math.floor(values.length / BLOCK) * 2);
    for (let block = 0; block * 2 < blocks.length; block++) {
      let min = Number.POSITIVE_INFINITY;
      let max = Number.NEGATIVE_INFINITY;
      for (let index = block * BLOCK; index < (block + 1) * BLOCK; index++) {
        const value = values[index] as number;
        if (value < min) min = value;
        if (value > max) max = value;
      }
      blocks[block * 2] = min;
      blocks[block * 2 + 1] = max;
    }
    return blocks;
  }
}

/** Reads the answer to a request for series: see `Opened::series` in Rust. */
export function parseLines(bytes: ArrayBuffer): (Line | null)[] {
  const head = new DataView(bytes);
  const step = head.getFloat64(0, true);
  const points = head.getUint32(8, true);
  const count = head.getUint32(12, true);
  let start = 16 + 4 * count;
  return Array.from({ length: count }, (_, index) => {
    if (head.getUint32(16 + 4 * index, true) === 0) return null;
    const line = new Line(step, new Float32Array(bytes, start, points));
    start += 4 * points;
    return line;
  });
}
