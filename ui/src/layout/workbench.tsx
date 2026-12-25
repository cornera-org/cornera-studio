import { memo, type PointerEvent, useMemo, useRef, useState } from "react";
import { Icon } from "../parts/icons.tsx";
import { lapColour } from "../plot/colours.ts";
import { lapKey } from "../state/laps.ts";
import { useStudio, useText } from "../state/studio.ts";
import { useLaps } from "../tiles/hooks.ts";
import { type KindName, kindOf } from "../tiles/registry.ts";
import { addTile, configureTile, currentSheet, removeTile, setLayout } from "./edit.ts";
import {
  isSplit,
  move,
  type Node,
  resize,
  type Side,
  type Split,
  swap,
  type Tile,
  tiles,
} from "./tree.ts";

/** Tracks whichever tile the pointer is currently over without re-rendering. */
let hoveredTileId: string | null = null;

/** Maximizes the hovered tile (or first traces tile), or restores the full sheet. */
export function toggleMaximizeTile() {
  const state = useStudio.getState();
  if (state.maximized) {
    useStudio.setState({ maximized: null });
    return;
  }
  const all = tiles(currentSheet()?.layout ?? null);
  const target =
    all.find((it) => it.id === hoveredTileId) ?? all.find((it) => it.type === "traces") ?? all[0];
  if (target) useStudio.setState({ maximized: target.id });
}

function Legend() {
  const words = useText();
  const laps = useLaps();
  return laps.map((lap) => (
    <span
      key={lapKey(lap)}
      className="legend"
      style={{ "--colour": `var(--${lapColour(lap.colour)})` } as React.CSSProperties}
    >
      {lap.lap === 0 ? words.common.session : `${words.common.lap} ${lap.lap}`}
    </span>
  ));
}

type Drop = { id: string; where: Side | "middle" } | null;

/** Which tile is under the pointer, and which part of it. */
function dropAt(event: PointerEvent, own: string | null): Drop {
  for (const element of document.elementsFromPoint(event.clientX, event.clientY)) {
    const tile = element.closest<HTMLElement>("[data-tile]");
    if (!tile) continue;
    const id = tile.dataset.tile ?? "";
    if (id === own) return null;
    const box = tile.getBoundingClientRect();
    const [x, y] = [(event.clientX - box.left) / box.width, (event.clientY - box.top) / box.height];
    const edges: [Side, number][] = [
      ["left", x],
      ["right", 1 - x],
      ["top", y],
      ["bottom", 1 - y],
    ];
    const [side, near] = edges.reduce((a, b) => (b[1] < a[1] ? b : a));
    return { id, where: near < 0.3 ? side : "middle" };
  }
  return null;
}

/** Shows where a tile would land, and puts it there. */
export function useTileDrag(source: { id: string } | { kind: KindName }) {
  const [landing, setLanding] = useState<Drop>(null);
  const own = "id" in source ? source.id : null;
  const start = useRef<[number, number] | null>(null);
  const moved = useRef(false);
  const show = (drop: Drop) => {
    setLanding((it) => (it?.id === drop?.id && it?.where === drop?.where ? it : drop));
    showLanding(drop);
  };
  return {
    /** The click that comes after it is none. */
    wasDragged: () => moved.current,
    handlers: {
      onPointerDown(event: PointerEvent) {
        if (event.button !== 0 || (event.target as Element).closest("button.plain")) return;
        start.current = [event.clientX, event.clientY];
        moved.current = false;
        event.currentTarget.setPointerCapture(event.pointerId);
      },
      onPointerMove(event: PointerEvent) {
        const from = start.current;
        if (!from || Math.hypot(event.clientX - from[0], event.clientY - from[1]) < 8) return;
        moved.current = true;
        show(dropAt(event, own));
      },
      onPointerUp() {
        start.current = null;
        const drop = landing;
        show(null);
        const layout = currentSheet()?.layout;
        if (!drop || !layout) return;
        if (own === null) {
          if ("kind" in source) {
            const side = drop.where === "middle" ? "right" : drop.where;
            addTile(source.kind, { id: drop.id, side });
          }
        } else if (drop.where === "middle") setLayout(swap(layout, own, drop.id));
        else setLayout(move(layout, own, drop.id, drop.where));
      },
      onPointerCancel() {
        start.current = null;
        show(null);
      },
    },
  };
}

function showLanding(drop: Drop) {
  const mark = document.querySelector<HTMLElement>(".landing");
  const sheet = mark?.parentElement?.getBoundingClientRect();
  const tile = drop && document.querySelector(`[data-tile="${drop.id}"]`)?.getBoundingClientRect();
  if (!mark || !sheet) return;
  mark.hidden = !tile;
  if (!tile) return;
  const half = { left: 0, top: 0, width: tile.width, height: tile.height };
  if (drop.where === "left" || drop.where === "right") half.width /= 2;
  if (drop.where === "top" || drop.where === "bottom") half.height /= 2;
  if (drop.where === "right") half.left = half.width;
  if (drop.where === "bottom") half.top = half.height;
  Object.assign(mark.style, {
    left: `${tile.left - sheet.left + half.left}px`,
    top: `${tile.top - sheet.top + half.top}px`,
    width: `${half.width}px`,
    height: `${half.height}px`,
  });
}

/** Redrawn only when this tile itself is another one. */
const TileFrame = memo(function TileFrame({
  tile,
  editing,
  maximized = false,
}: {
  tile: Tile;
  editing: boolean;
  maximized?: boolean;
}) {
  const words = useText();
  const selected = useStudio((state) => state.editing && state.selected === tile.id);
  const drag = useTileDrag({ id: tile.id });
  const kind = kindOf(tile.type);
  // The same function for as long as the tile exists, for what depends on it.
  const configure = useMemo(
    () => (change: Record<string, unknown>) => configureTile(tile.id, change),
    [tile.id],
  );
  if (!kind) return <div className="tile" data-tile={tile.id} />;
  const { View, Subtitle, legend } = kind;
  const props = { settings: tile.settings, configure };
  return (
    <section
      className={selected ? "tile selected" : "tile"}
      data-tile={tile.id}
      onPointerEnter={() => {
        hoveredTileId = tile.id;
      }}
      onPointerLeave={() => {
        if (hoveredTileId === tile.id) hoveredTileId = null;
      }}
      onPointerDownCapture={() => editing && useStudio.setState({ selected: tile.id })}
    >
      <header
        {...(editing ? drag.handlers : {})}
        onDoubleClick={() =>
          !editing && useStudio.setState({ maximized: maximized ? null : tile.id })
        }
      >
        <h3>{words.tiles[tile.type as KindName]}</h3>
        {Subtitle && <Subtitle {...props} />}
        {legend && <Legend />}
        <span className="grow" />
        {editing ? (
          <button
            type="button"
            className="button plain"
            aria-label={words.layout.remove}
            onClick={() => removeTile(tile.id)}
          >
            <Icon name="close" size={14} />
          </button>
        ) : (
          <button
            type="button"
            className={maximized ? "button plain tile-max active" : "button plain tile-max"}
            aria-label={maximized ? words.view.restore : words.view.maximize}
            title={`${maximized ? words.view.restore : words.view.maximize} (X)`}
            onClick={() => useStudio.setState({ maximized: maximized ? null : tile.id })}
          >
            <Icon name={maximized ? "minimize" : "maximize"} size={13} />
          </button>
        )}
      </header>
      <div className="body">
        <View {...props} />
      </div>
    </section>
  );
});

function Divider({ node, index, editing }: { node: Split; index: number; editing: boolean }) {
  const element = useRef<HTMLDivElement>(null);
  const sizes = useRef<number[] | null>(null);
  const drag = (event: PointerEvent) => {
    const bar = element.current;
    const [before, after] = [bar?.previousElementSibling, bar?.nextElementSibling];
    if (!sizes.current || !(before instanceof HTMLElement) || !(after instanceof HTMLElement))
      return;
    const row = node.direction === "row";
    const [a, b] = [before.getBoundingClientRect(), after.getBoundingClientRect()];
    const [from, to] = row ? [a.left, b.right] : [a.top, b.bottom];
    const part = ((row ? event.clientX : event.clientY) - from) / (to - from);
    const total = (node.sizes[index] ?? 1) + (node.sizes[index + 1] ?? 1);
    const size = Math.max(0.12, Math.min(0.88, part)) * total;
    const next = [...node.sizes];
    next[index] = size;
    next[index + 1] = total - size;
    sizes.current = next;
    // Without React until the hand lets go.
    before.style.flexGrow = String(size);
    after.style.flexGrow = String(total - size);
  };
  return (
    <div
      ref={element}
      className="divider"
      onPointerDown={(event) => {
        if (!editing && event.pointerType === "touch") return;
        sizes.current = node.sizes;
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={drag}
      onPointerUp={() => {
        const layout = currentSheet()?.layout;
        if (sizes.current && sizes.current !== node.sizes && layout) {
          setLayout(resize(layout, node.id, sizes.current));
        }
        sizes.current = null;
      }}
    />
  );
}

function Branch({ node, editing }: { node: Node; editing: boolean }) {
  if (!isSplit(node)) return <TileFrame tile={node} editing={editing} />;
  return (
    <div className={node.direction === "row" ? "split" : "split stacked"}>
      {node.parts.flatMap((part, index) => [
        ...(index === 0
          ? []
          : [
              <Divider
                key={`${part.id}/divider`}
                node={node}
                index={index - 1}
                editing={editing}
              />,
            ]),
        <div key={part.id} className="part" style={{ flexGrow: node.sizes[index] }}>
          <Branch node={part} editing={editing} />
        </div>,
      ])}
    </div>
  );
}

export function Workbench({ layout }: { layout: Node | null }) {
  const words = useText();
  const editing = useStudio((state) => state.editing);
  const maximized = useStudio((state) => state.maximized);
  const solo = !editing && maximized ? tiles(layout).find((it) => it.id === maximized) : undefined;
  return (
    <div className="sheet">
      {solo ? (
        <TileFrame tile={solo} editing={false} maximized />
      ) : layout ? (
        <Branch node={layout} editing={editing} />
      ) : (
        <div className="empty">
          <h2>{words.layout.emptySheet}</h2>
        </div>
      )}
      <div className="landing" hidden />
    </div>
  );
}
