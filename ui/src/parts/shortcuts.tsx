import { useStudio, useText } from "../state/studio.ts";
import { Dialog } from "./menu.tsx";

export const MAC = typeof navigator !== "undefined" && navigator.userAgent.includes("Mac");

export function openShortcuts() {
  useStudio.setState({ shortcutsOpen: true });
}

export function closeShortcuts() {
  useStudio.setState({ shortcutsOpen: false });
}

export function toggleShortcuts() {
  useStudio.setState(({ shortcutsOpen }) => ({ shortcutsOpen: !shortcutsOpen }));
}

interface ShortcutRow {
  label: string;
  keys: string[];
}

function Section({ title, rows }: { title: string; rows: ShortcutRow[] }) {
  return (
    <div className="shortcuts-section">
      <span className="label">{title}</span>
      {rows.map((row) => (
        <div key={`${row.label}/${row.keys.join("+")}`} className="shortcut-row">
          <span>{row.label}</span>
          <span className="shortcut-keys">
            {row.keys.map((key) => (
              <kbd key={key}>{key}</kbd>
            ))}
          </span>
        </div>
      ))}
    </div>
  );
}

export function ShortcutsLayer() {
  const words = useText();
  const open = useStudio((state) => state.shortcutsOpen);
  if (!open) return null;
  const mod = MAC ? "⌘" : "Ctrl";
  const sc = words.shortcuts;
  return (
    <Dialog title={sc.title} className="dialog wide-dialog" onClose={closeShortcuts}>
      <div className="shortcuts-grid">
        <Section
          title={sc.navigation}
          rows={[
            { label: words.palette.open, keys: [mod, "K"] },
            { label: sc.title, keys: ["?"] },
            { label: sc.goScreen, keys: ["G", "1–6"] },
            { label: sc.switchSheet, keys: ["1–9"] },
            { label: sc.prevNextSheet, keys: ["PgUp", "PgDn"] },
            { label: words.view.sidebar, keys: ["B"] },
          ]}
        />
        <Section
          title={sc.cursorZoom}
          rows={[
            { label: sc.moveCursor, keys: ["←", "→"] },
            { label: sc.moveCursorFast, keys: ["Shift", "←/→"] },
            { label: sc.pinCursor, keys: ["Space"] },
            { label: words.view.datum, keys: ["M"] },
            { label: words.view.zoomDatum, keys: ["↵"] },
            { label: words.view.zoomBack, keys: ["⌫"] },
            { label: `${words.view.play} / ${words.view.speed}`, keys: ["P", "Shift P"] },
            { label: sc.jumpEdges, keys: ["Home", "End"] },
            { label: sc.zoom, keys: ["+", "−"] },
            { label: sc.pan, keys: ["Alt", "←/→"] },
            { label: words.view.fit, keys: ["F", "0"] },
            { label: sc.corners, keys: ["[", "]"] },
            { label: words.view.zoomCorner, keys: ["Z"] },
          ]}
        />
        <Section
          title={sc.analysis}
          rows={[
            { label: sc.prevNextLap, keys: ["↑", "↓"] },
            { label: words.laps.whole, keys: ["W"] },
            { label: words.laps.compareWith, keys: ["R"] },
            { label: `${words.view.distance} / ${words.view.time}`, keys: ["D"] },
            { label: words.view.maximize, keys: ["X"] },
            { label: words.view.extrema, keys: ["V"] },
            { label: words.tile.satellite, keys: ["S"] },
            { label: words.tile.addChannel, keys: ["C"] },
            { label: words.view.edit, keys: ["E"] },
            { label: words.common.undo, keys: [mod, "Z"] },
            { label: words.common.redo, keys: [mod, "Shift", "Z"] },
            { label: words.layout.remove, keys: ["Del"] },
            { label: sc.cancel, keys: ["Esc"] },
          ]}
        />
        <Section
          title={sc.lists}
          rows={[
            { label: sc.focusSearch, keys: ["/"] },
            { label: sc.browseList, keys: ["↑", "↓", "↵"] },
            { label: sc.selectItem, keys: ["Space"] },
            { label: words.common.save, keys: [mod, "S"] },
          ]}
        />
      </div>
      <div className="row end">
        <button type="button" className="button main" onClick={closeShortcuts}>
          {words.common.close}
        </button>
      </div>
    </Dialog>
  );
}
