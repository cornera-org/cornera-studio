import { type ComponentType, useEffect, useRef } from "react";
import { go, onKey, openPalette, openSheet, SCREEN_ORDER, toggleSidebar } from "./commands.ts";
import { lapTime, metres, signed } from "./i18n/format.ts";
import {
  addSheet,
  currentSheet,
  deleteSheet,
  historyState,
  moveSheet,
  redo,
  renameSheet,
  restoreDefault,
  undo,
} from "./layout/edit.ts";
import { newId } from "./layout/tree.ts";
import { askSure, askText, QuestionLayer } from "./parts/ask.tsx";
import { ChooserLayer } from "./parts/chooser.tsx";
import { Switch } from "./parts/fields.tsx";
import { Icon, type IconName, Mark } from "./parts/icons.tsx";
import { type MenuItem, MenuLayer, openMenu } from "./parts/menu.tsx";
import { MAC, ShortcutsLayer, toggleShortcuts } from "./parts/shortcuts.tsx";
import { refreshColours } from "./plot/colours.ts";
import { forget, nextFrame } from "./plot/frame.ts";
import { useSignal } from "./plot/signal.ts";
import { ChannelsScreen } from "./screens/channels.tsx";
import { LapsScreen } from "./screens/laps.tsx";
import { LibraryScreen } from "./screens/library.tsx";
import { MathsScreen } from "./screens/maths.tsx";
import { sessionTitle } from "./screens/names.ts";
import { SettingsScreen } from "./screens/settings.tsx";
import { TracksScreen } from "./screens/tracks.tsx";
import { browse } from "./service/client.ts";
import {
  canZoomBack,
  datum,
  fit,
  pin,
  pinned,
  setDatum,
  zoomBack,
  zoomDatum,
} from "./state/moves.ts";
import { cyclePlaybackRate, playbackRate, playing, togglePlayback } from "./state/playback.ts";
import {
  attempt,
  currentWorkbook,
  cursor,
  deleteWorkbook,
  dismissNotice,
  fitText,
  range,
  type Screen,
  saveSettings,
  saveWorkbook,
  setAxis,
  shownAxis,
  text,
  useStudio,
  useText,
} from "./state/studio.ts";
import { defaultWorkbook, type Sheet } from "./state/workbook.ts";
import { useAxis } from "./tiles/hooks.ts";

const SCREENS: Record<Screen, { icon: IconName; View: ComponentType }> = {
  library: { icon: "library", View: LibraryScreen },
  laps: { icon: "laps", View: LapsScreen },
  channels: { icon: "channels", View: ChannelsScreen },
  maths: { icon: "maths", View: MathsScreen },
  tracks: { icon: "tracks", View: TracksScreen },
  settings: { icon: "settings", View: SettingsScreen },
};

function sheetMenu(sheet: Sheet): MenuItem[] {
  const words = text().workbook;
  const rename = async () => {
    const name = await askText(words.rename, sheet.name, text().common.save);
    if (name) renameSheet(sheet.id, name);
  };
  return [
    { text: words.rename, do: () => void rename() },
    { text: words.duplicateSheet, do: () => addSheet(sheet) },
    { text: words.left, do: () => moveSheet(sheet.id, -1) },
    { text: words.right, do: () => moveSheet(sheet.id, 1) },
    "line",
    { text: words.deleteSheet, do: () => deleteSheet(sheet.id) },
  ];
}

function workbookMenu(): MenuItem[] {
  const state = useStudio.getState();
  const book = currentWorkbook(state);
  const words = text().workbook;
  const { common } = text();
  const use = (id: string) => {
    saveSettings({ workbook: id });
    useStudio.setState({ sheet: currentWorkbook(useStudio.getState()).sheets[0]?.id ?? "" });
  };
  const add = async () => {
    const name = await askText(words.new, "", common.add);
    if (!name) return;
    const id = newId();
    saveWorkbook({ ...defaultWorkbook(text()), id, name });
    use(id);
  };
  const rename = async () => {
    const name = await askText(words.rename, book.name, common.save);
    if (name) saveWorkbook({ ...book, name });
  };
  const remove = async () => {
    if (await askSure(words.delete, book.name, common.delete)) deleteWorkbook(book.id);
  };
  return [
    { title: words.title },
    ...state.workbooks.map((it) => ({
      text: it.name,
      colour: it === book ? "var(--accent)" : undefined,
      do: () => use(it.id),
    })),
    "line",
    { text: `${words.new}…`, do: () => void add() },
    { text: `${words.rename}…`, do: () => void rename() },
    { text: words.reset, do: restoreDefault },
    { text: `${words.delete}…`, off: state.workbooks.length < 2, do: () => void remove() },
  ];
}

function SheetTabs() {
  const words = useText();
  const sheets = useStudio((state) => currentWorkbook(state).sheets);
  const sheet = useStudio((state) => state.sheet);
  const open = sheets.find((it) => it.id === sheet) ?? sheets[0];
  return (
    <>
      <div className="tabs" role="tablist">
        {sheets.map((it) => (
          <button
            key={it.id}
            type="button"
            role="tab"
            aria-selected={it === open}
            onClick={() => openSheet(it.id)}
            onContextMenu={(event) => {
              event.preventDefault();
              openMenu(event, sheetMenu(it));
            }}
          >
            {it.name}
          </button>
        ))}
      </div>
      <button
        type="button"
        className="button plain"
        aria-label={words.workbook.title}
        onClick={(event) => {
          const current = currentSheet();
          openMenu(event.currentTarget, [
            { text: words.sheets.new, do: () => addSheet() },
            ...(current ? [{ title: current.name }, ...sheetMenu(current), "line" as const] : []),
            ...workbookMenu(),
          ]);
        }}
      >
        <Icon name="plus" size={16} />
      </button>
    </>
  );
}

function PlaybackControls() {
  const words = useText();
  const isPlaying = useSignal(playing);
  const rate = useSignal(playbackRate);
  return (
    <span className="play-group wide-only">
      <button
        type="button"
        className="button plain toggle"
        aria-pressed={isPlaying}
        aria-label={isPlaying ? words.view.pause : words.view.play}
        title={`${isPlaying ? words.view.pause : words.view.play} (P)`}
        onClick={togglePlayback}
      >
        <Icon name={isPlaying ? "pause" : "play"} size={14} />
      </button>
      {isPlaying && (
        <button
          type="button"
          className="button plain figure"
          title={`${words.view.speed} (Shift P)`}
          onClick={cyclePlaybackRate}
        >
          {rate}×
        </button>
      )}
    </span>
  );
}

function ZoomReset() {
  const words = useText();
  const zoomed = useSignal(range) !== null;
  const hasBack = useSignal(canZoomBack);
  const label = useStudio(fitText);
  if (!zoomed && !hasBack) return null;
  return (
    <>
      {hasBack && (
        <button
          type="button"
          className="button plain wide-only"
          title={`${words.view.zoomBack} (⌫)`}
          aria-label={words.view.zoomBack}
          onClick={() => zoomBack()}
        >
          <Icon name="back" size={14} />
        </button>
      )}
      {zoomed && (
        <button
          type="button"
          className="button wide-only"
          title={`${label} (F)`}
          aria-label={words.view.fit}
          onClick={fit}
        >
          <Icon name="fit" size={14} />
          {label}
        </button>
      )}
    </>
  );
}

function ViewControls() {
  const words = useText();
  const editing = useStudio((state) => state.editing);
  const wanted = useStudio((state) => state.axis);
  const axis = useAxis();
  const history = useSignal(historyState);
  if (editing) {
    return (
      <>
        <span className="quiet">{words.view.editing}</span>
        <button
          type="button"
          className="button"
          disabled={!history.canUndo}
          title={`${words.common.undo} (${MAC ? "⌘ Z" : "Ctrl Z"})`}
          onClick={undo}
        >
          {words.common.undo}
        </button>
        <button
          type="button"
          className="button"
          disabled={!history.canRedo}
          title={`${words.common.redo} (${MAC ? "⌘ ⇧ Z" : "Ctrl ⇧ Z"})`}
          onClick={redo}
        >
          {words.common.redo}
        </button>
        <button
          type="button"
          className="button main"
          title={`${words.common.done} (E)`}
          onClick={() => useStudio.setState({ editing: false, selected: null })}
        >
          {words.common.done}
        </button>
      </>
    );
  }
  return (
    <>
      <PlaybackControls />
      <ZoomReset />
      <div title={`${words.view.distance} / ${words.view.time} (D)`}>
        <Switch
          label={words.view.view}
          value={axis}
          options={[
            ["distance", words.view.distance],
            ["time", words.view.time],
          ]}
          off={axis !== wanted}
          onChange={setAxis}
        />
      </div>
      <button
        type="button"
        className="button wide-only"
        title={`${words.view.edit} (E)`}
        onClick={() => useStudio.setState({ editing: true })}
      >
        {words.view.edit}
      </button>
    </>
  );
}

/** What the cursor and the view are, without React for each move. */
function Status() {
  const words = useText();
  const session = useStudio((state) => (state.session ? state.sessions[state.session] : undefined));
  const chord = useStudio((state) => state.chord);
  const place = useRef<HTMLElement>(null);
  const part = useRef<HTMLElement>(null);
  const pinBadge = useRef<HTMLButtonElement>(null);
  const datumBadge = useRef<HTMLButtonElement>(null);
  const datumZoom = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const write = () => {
      const state = useStudio.getState();
      const distance = shownAxis(state) === "distance";
      const say = (it: number) => (distance ? metres(it) : lapTime(it, 2));
      const [at, seen, ref] = [cursor.get(), range.get(), datum.get()];
      if (place.current) place.current.textContent = at === null ? "–" : say(at);
      if (part.current) {
        const whole = fitText(state);
        part.current.textContent = seen ? `${say(seen[0])} – ${say(seen[1])}` : whole;
      }
      if (pinBadge.current) pinBadge.current.hidden = !pinned.get();
      if (datumBadge.current) {
        datumBadge.current.hidden = ref === null;
        if (ref !== null) {
          if (at !== null && Math.abs(at - ref) > 1e-3) {
            const delta = at - ref;
            const span = distance ? `${signed(delta, 0)} m` : `${signed(delta, 2)} s`;
            datumBadge.current.textContent = `Δ ${span}`;
          } else {
            datumBadge.current.textContent = `${words.view.datum} ${say(ref)}`;
          }
        }
      }
      if (datumZoom.current) {
        datumZoom.current.hidden = ref === null || at === null || Math.abs(at - ref) <= 1e-3;
      }
    };
    write();
    const soon = () => nextFrame(write);
    const stops = [
      cursor.subscribe(soon),
      datum.subscribe(soon),
      range.subscribe(soon),
      pinned.subscribe(soon),
      useStudio.subscribe(soon),
    ];
    return () => {
      for (const stop of stops) stop();
      forget(write);
    };
  }, [words.view.datum]);
  return (
    <footer className="status">
      {session && (
        <>
          <span>
            {words.view.cursor} <b ref={place} />
            <button
              ref={pinBadge}
              type="button"
              className="pin-pill"
              title={words.shortcuts.pinCursor}
              onClick={() => pin(false)}
              hidden
            >
              {words.view.pinned}
            </button>
          </span>
          <button
            ref={datumBadge}
            type="button"
            className="datum-pill"
            title={`${words.view.clearDatum} (M)`}
            onClick={() => setDatum(null)}
            hidden
          />
          <button
            ref={datumZoom}
            type="button"
            className="pin-pill"
            title={`${words.view.zoomDatum} (↵)`}
            onClick={() => zoomDatum()}
            hidden
          >
            {words.view.zoomDatum}
          </button>
          <span>
            {words.view.view} <b ref={part} />
          </span>
        </>
      )}
      <span className="grow" />
      {chord === "g" && <span className="pin-pill">G · {words.shortcuts.chord}</span>}
      {session && <span>{sessionTitle(session)}</span>}
    </footer>
  );
}

function NewVersion() {
  const words = useText();
  const newer = useStudio((state) => state.newer);
  if (!newer) return null;
  return (
    <button type="button" className="button" onClick={() => void attempt(browse(newer.page))}>
      <b className="figure">{newer.version}</b> {words.settings.isOut}
    </button>
  );
}

function useAppearance() {
  const { theme, touch } = useStudio((state) => state.settings);
  useEffect(() => {
    const system = window.matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      const light = theme === "light" || (theme === "system" && system.matches);
      document.documentElement.dataset.theme = light ? "light" : "dark";
      document.documentElement.dataset.touch = String(touch);
      refreshColours();
    };
    apply();
    system.addEventListener("change", apply);
    return () => system.removeEventListener("change", apply);
  }, [theme, touch]);
}

export function App() {
  const words = useText();
  const ready = useStudio((state) => state.ready);
  const screen = useStudio((state) => state.screen);
  const session = useStudio((state) => state.session);
  const editing = useStudio((state) => state.editing);
  const sidebarOpen = useStudio((state) => state.sidebarOpen);
  const notice = useStudio((state) => state.notice);
  useAppearance();
  useEffect(() => {
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  if (!ready) return null;
  const { View } = SCREENS[screen];
  return (
    <div className="app">
      <header>
        <span className="brand">
          <Mark />
          <span>
            CORNERA <b>STUDIO</b>
          </span>
        </span>
        {screen === "laps" && session && !editing && (
          <button
            type="button"
            className="button plain toggle"
            aria-pressed={sidebarOpen}
            aria-label={words.view.sidebar}
            title={`${words.view.sidebar} (B)`}
            onClick={toggleSidebar}
          >
            <Icon name="sidebar" size={16} />
          </button>
        )}
        {screen === "laps" && session && <SheetTabs />}
        <span className="grow" />
        {screen === "laps" && session && <ViewControls />}
        <NewVersion />
        <button
          type="button"
          className="button plain wide-only"
          aria-label={words.shortcuts.title}
          title={`${words.shortcuts.title} (?)`}
          onClick={toggleShortcuts}
        >
          <kbd>?</kbd>
        </button>
        <button
          type="button"
          className="button plain wide-only"
          aria-label={words.palette.open}
          title={`${words.palette.open} (${MAC ? "⌘ K" : "Ctrl K"})`}
          onClick={() => void openPalette()}
        >
          <kbd>{MAC ? "⌘ K" : "Ctrl K"}</kbd>
        </button>
      </header>
      <nav aria-label="Cornera Studio">
        {SCREEN_ORDER.map((id, index) => (
          <button
            key={id}
            type="button"
            aria-current={id === screen ? "page" : undefined}
            title={`${words.screens[id]} (G ${index + 1})`}
            onClick={() => go(id)}
          >
            <Icon name={SCREENS[id].icon} size={20} />
            {words.screens[id]}
          </button>
        ))}
      </nav>
      <main>
        <View />
      </main>
      <Status />
      <MenuLayer />
      <ChooserLayer />
      <QuestionLayer />
      <ShortcutsLayer />
      {notice && (
        <output className={notice.bad ? "notice wrong" : "notice"} style={{ padding: 0 }}>
          <button
            type="button"
            className="notice-btn"
            title={words.common.close}
            onClick={dismissNotice}
          >
            {notice.text}
          </button>
        </output>
      )}
    </div>
  );
}
