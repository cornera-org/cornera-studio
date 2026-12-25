import { type Language, languages } from "../i18n/index.ts";
import { Field, Switch, TextInput } from "../parts/fields.tsx";
import { Icon } from "../parts/icons.tsx";
import { openShortcuts } from "../parts/shortcuts.tsx";
import { ask } from "../service/client.ts";
import { forgetPlaces } from "../service/images.ts";
import type { Imagery } from "../service/types.ts";
import {
  attempt,
  languageOf,
  lookForUpdate,
  saveSettings,
  useStudio,
  useText,
} from "../state/studio.ts";

declare const __VERSION__: string;

/** The key itself stays with the service. */
function KeyField({ source }: { source: Imagery }) {
  const words = useText();
  const known = useStudio((state) => state.keys.includes(source.id));
  const save = async (key: string) => {
    const keys = await attempt(ask({ do: "save_key", source: source.id, key }));
    if (!keys) return;
    forgetPlaces();
    useStudio.setState({ keys });
  };
  return (
    <Field label={source.name} inline>
      <TextInput
        value=""
        placeholder={known ? "••••••••" : words.settings.key}
        aria-label={`${source.name}: ${words.settings.key}`}
        onCommit={(key) => void save(key)}
      />
      {known && (
        <button type="button" className="button" onClick={() => void save("")}>
          {words.common.delete}
        </button>
      )}
    </Field>
  );
}

export function SettingsScreen() {
  const words = useText();
  const settings = useStudio((state) => state.settings);
  const language = useStudio(languageOf);
  const folder = useStudio((state) => state.folder);
  const imagery = useStudio((state) => state.catalog.imagery);
  const keyed = imagery.filter((it) => it.url.includes("{key}"));
  return (
    <div className="panel" style={{ height: "100%", padding: 24, background: "var(--ground)" }}>
      <div style={{ display: "grid", gap: 14, width: "min(560px, 100%)" }}>
        <div className="surface-card">
          <h2>{words.settings.appearance}</h2>
          <Field label={words.settings.theme} inline>
            <Switch
              label={words.settings.theme}
              value={settings.theme}
              options={[
                ["system", words.settings.system],
                ["dark", words.settings.dark],
                ["light", words.settings.light],
              ]}
              onChange={(theme) => saveSettings({ theme })}
            />
          </Field>
          <Field label={words.settings.language} inline>
            <select
              className="input"
              value={language}
              onChange={(event) => saveSettings({ language: event.target.value as Language })}
            >
              {Object.entries(languages).map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
          </Field>
          <Field label={words.settings.touch} inline>
            <input
              type="checkbox"
              checked={settings.touch}
              onChange={(event) => saveSettings({ touch: event.target.checked })}
            />
          </Field>
        </div>
        {keyed.length > 0 && (
          <div className="surface-card">
            <h2>{words.settings.imagery}</h2>
            {keyed.map((it) => (
              <KeyField key={it.id} source={it} />
            ))}
          </div>
        )}
        <div className="surface-card">
          <h2>{words.settings.data}</h2>
          {folder === null ? (
            <p className="quiet">{words.browser.kept}</p>
          ) : (
            <Field label={words.settings.folder}>
              <input className="input figure" readOnly value={folder} />
            </Field>
          )}
        </div>
        <div className="surface-card">
          <div className="row">
            <h2 className="grow">
              {words.settings.version} <span className="figure">{__VERSION__}</span>
            </h2>
            <button type="button" className="button" onClick={openShortcuts}>
              <Icon name="keyboard" size={16} />
              {words.shortcuts.title}
              <kbd>?</kbd>
            </button>
          </div>
          {folder === null ? (
            <a href="THIRD-PARTY.txt" target="_blank" rel="noreferrer">
              {words.browser.licences}
            </a>
          ) : (
            <Field label={words.settings.updates} inline>
              <input
                type="checkbox"
                checked={settings.updates}
                onChange={(event) => {
                  const updates = event.target.checked;
                  saveSettings({ updates });
                  if (updates) void lookForUpdate();
                  else useStudio.setState({ newer: null });
                }}
              />
            </Field>
          )}
        </div>
      </div>
    </div>
  );
}
