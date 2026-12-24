/**
 * How the tiles of a worksheet share its area: rows and columns inside of each
 * other. Every change makes a new tree, which makes undo a list of trees.
 */

export interface Tile {
  id: string;
  type: string;
  settings: Record<string, unknown>;
}

export interface Split {
  id: string;
  direction: "row" | "column";
  parts: Node[];
  /** Shares of the length, one for each part. */
  sizes: number[];
}

export type Node = Tile | Split;
export type Side = "left" | "right" | "top" | "bottom";

export function newId(): string {
  return Math.random().toString(36).slice(2, 10);
}

export function tile(type: string, settings: Tile["settings"] = {}): Tile {
  return { id: newId(), type, settings };
}

export function split(
  direction: Split["direction"],
  ...parts: [node: Node, size: number][]
): Split {
  return {
    id: newId(),
    direction,
    parts: parts.map(([node]) => node),
    sizes: parts.map(([, size]) => size),
  };
}

export function isSplit(node: Node): node is Split {
  return "parts" in node;
}

export function tiles(node: Node | null): Tile[] {
  if (!node) return [];
  return isSplit(node) ? node.parts.flatMap(tiles) : [node];
}

/** Changes one node. Nothing in its place takes it out. */
function change(node: Node, id: string, how: (node: Node) => Node | null): Node | null {
  if (node.id === id) return how(node);
  if (!isSplit(node)) return node;
  const kept = node.parts
    .map((part, index) => ({ part: change(part, id, how), size: node.sizes[index] ?? 1 }))
    .filter((it): it is { part: Node; size: number } => it.part !== null);
  if (kept.length === 0) return null;
  // One alone needs no split around it.
  const only = kept[0];
  if (kept.length === 1 && only) return only.part;
  // A row in a row is the same row.
  const parts: Node[] = [];
  const sizes: number[] = [];
  for (const { part, size } of kept) {
    if (isSplit(part) && part.direction === node.direction) {
      const total = part.sizes.reduce((sum, it) => sum + it, 0);
      parts.push(...part.parts);
      sizes.push(...part.sizes.map((it) => (it / total) * size));
    } else {
      parts.push(part);
      sizes.push(size);
    }
  }
  return { ...node, parts, sizes };
}

export function remove(root: Node, id: string): Node | null {
  return change(root, id, () => null);
}

export function configure(root: Node, id: string, settings: Tile["settings"]): Node {
  const merge = (node: Node) =>
    isSplit(node) ? node : { ...node, settings: { ...node.settings, ...settings } };
  return change(root, id, merge) ?? root;
}

export function resize(root: Node, id: string, sizes: number[]): Node {
  return change(root, id, (node) => (isSplit(node) ? { ...node, sizes } : node)) ?? root;
}

/** Puts a tile at a side of another one, which gives it half of its area. */
export function insert(root: Node | null, target: string, side: Side, added: Tile): Node {
  if (!root) return added;
  const direction = side === "left" || side === "right" ? "row" : "column";
  const first = side === "left" || side === "top";
  const put = (node: Node) =>
    first ? split(direction, [added, 1], [node, 1]) : split(direction, [node, 1], [added, 1]);
  if (root.id === target) return put(root);
  return change(root, target, put) ?? root;
}

export function move(root: Node, id: string, target: string, side: Side): Node {
  const moved = tiles(root).find((it) => it.id === id);
  if (!moved || id === target) return root;
  return insert(remove(root, id), target, side, moved);
}

export function swap(root: Node, one: string, other: string): Node {
  const all = tiles(root);
  const [a, b] = [one, other].map((id) => all.find((it) => it.id === id));
  if (!a || !b) return root;
  const exchange = (node: Node): Node => {
    if (isSplit(node)) return { ...node, parts: node.parts.map(exchange) };
    return node.id === a.id ? b : node.id === b.id ? a : node;
  };
  return exchange(root);
}
