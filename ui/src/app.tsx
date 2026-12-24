import { type ComponentType, useEffect, useRef } from "react";
import { go, onKey, openPalette, openSheet } from "./commands.ts";
import { lapTime, metres } from "./i18n/format.ts";
import {
  addSheet,
  currentSheet,
  deleteSheet,
  moveSheet,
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
import { refreshColours } from "./plot/colours.ts";
import { forget, nextFrame } from "./plot/frame.ts";
import { ChannelsScreen } from "./screens/channels.tsx";
import { LapsScreen } from "./screens/laps.tsx";
import { LibraryScreen } from "./screens/library.tsx";
import { MathsScreen } from "./screens/maths.tsx";
import { sessionTitle } from "./screens/names.ts";
import { SettingsScreen } from "./screens/settings.tsx";
import { TracksScreen } from "./screens/tracks.tsx";
import { browse } from "./service/client.ts";
import {
  attempt,
  currentWorkbook,
  cursor,
  deleteWorkbook,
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

const MAC = navigator.userAgent.includes("Mac");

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

function ViewControls() {
  const words = useText();
  const editing = useStudio((state) => state.editing);
  const wanted = useStudio((state) => state.axis);
  const axis = useAxis();
  if (editing) {
    return (
      <>
        <span className="quiet">{words.view.editing}</span>
        <button type="button" className="button" onClick={undo}>
          {words.common.undo}
        </button>
        <button
          type="button"
          className="button main"
          onClick={() => useStudio.setState({ editing: false, selected: null })}
        >
          {words.common.done}
        </button>
      </>
    );
  }
  return (
    <>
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
      <button
        type="button"
        className="button wide-only"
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
  const place = useRef<HTMLElement>(null);
  const part = useRef<HTMLElement>(null);
  useEffect(() => {
    const write = () => {
      const state = useStudio.getState();
      const distance = shownAxis(state) === "distance";
      const say = (it: number) => (distance ? metres(it) : lapTime(it, 2));
      const [at, seen] = [cursor.get(), range.get()];
      if (place.current) place.current.textContent = at === null ? "–" : say(at);
      if (part.current) {
        const whole = fitText(state);
        part.current.textContent = seen ? `${say(seen[0])} – ${say(seen[1])}` : whole;
      }
    };
    write();
    const soon = () => nextFrame(write);
    const stops = [cursor.subscribe(soon), range.subscribe(soon), useStudio.subscribe(soon)];
    return () => {
      for (const stop of stops) stop();
      forget(write);
    };
  }, []);
  return (
    <footer className="status">
      {session && (
        <>
          <span>
            {words.view.cursor} <b ref={place} />
          </span>
          <span>
            {words.view.view} <b ref={part} />
          </span>
          <span className="grow" />
          <span>{sessionTitle(session)}</span>
        </>
      )}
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
        {screen === "laps" && session && <SheetTabs />}
        <span className="grow" />
        {screen === "laps" && session && <ViewControls />}
        <NewVersion />
        <button
          type="button"
          className="button plain wide-only"
          aria-label={words.palette.open}
          onClick={() => void openPalette()}
        >
          <kbd>{MAC ? "⌘ K" : "Ctrl K"}</kbd>
        </button>
      </header>
      <nav aria-label="Cornera Studio">
        {Object.entries(SCREENS).map(([id, { icon }]) => (
          <button
            key={id}
            type="button"
            aria-current={id === screen ? "page" : undefined}
            onClick={() => go(id as Screen)}
          >
            <Icon name={icon} size={20} />
            {words.screens[id as Screen]}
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
      {notice && (
        <div className={notice.bad ? "notice wrong" : "notice"} role="status">
          {notice.text}
        </div>
      )}
    </div>
  );
}
