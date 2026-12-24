import { useMemo, useState } from "react";
import { number } from "../i18n/format.ts";
import { channelName } from "../i18n/index.ts";
import { Field, NumberInput, TextInput } from "../parts/fields.tsx";
import type { ChannelInfo } from "../service/types.ts";
import { languageOf, saveStyle, useStudio, useText } from "../state/studio.ts";
import { useLook } from "../tiles/hooks.ts";

function Editor({ channel }: { channel: ChannelInfo }) {
  const words = useText();
  const language = useStudio(languageOf);
  const style = useStudio((state) => state.catalog.channels[channel.id]);
  const look = useLook(channel.id);
  const change = (part: Partial<NonNullable<typeof style>>) =>
    void saveStyle(channel.id, { name: {}, hold: channel.step, ...style, ...part });
  return (
    <section className="panel" style={{ gap: 14 }}>
      <div>
        <h2>{look.name}</h2>
        <span className="figure quiet">{channel.id}</span>
      </div>
      <div style={{ display: "grid", gap: 6, maxWidth: 360 }}>
        <Field label={words.common.name}>
          <TextInput
            value={look.name}
            onCommit={(name) => change({ name: { ...style?.name, [language]: name } })}
          />
        </Field>
        <Field label={words.common.unit} inline>
          <select
            className="input"
            value={channel.unit}
            disabled={channel.units.length < 2}
            onChange={(event) => change({ unit: event.target.value })}
          >
            {channel.units.map((it) => (
              <option key={it} value={it}>
                {it || "–"}
              </option>
            ))}
          </select>
        </Field>
        <Field label={words.channels.decimals} inline>
          <NumberInput
            value={style?.decimals}
            placeholder={words.tile.auto}
            onCommit={(it) =>
              change({
                decimals: it === undefined ? undefined : Math.max(0, Math.min(6, Math.round(it))),
              })
            }
          />
        </Field>
        <Field label={words.channels.min} inline>
          <NumberInput
            value={style?.min}
            placeholder={words.tile.auto}
            onCommit={(min) => change({ min })}
          />
        </Field>
        <Field label={words.channels.max} inline>
          <NumberInput
            value={style?.max}
            placeholder={words.tile.auto}
            onCommit={(max) => change({ max })}
          />
        </Field>
      </div>
      <p className="quiet">
        {words.channels.range}:{" "}
        <b className="figure">
          {number(channel.min, look.decimals)} … {number(channel.max, look.decimals)} {channel.unit}
        </b>
        {" · "}
        <b className="figure">{number(channel.rate, channel.rate < 10 ? 1 : 0)} Hz</b>
      </p>
    </section>
  );
}

export function ChannelsScreen() {
  const words = useText();
  const channels = useStudio((state) =>
    state.session ? state.details[state.session]?.channels : undefined,
  );
  const catalog = useStudio((state) => state.catalog);
  const language = useStudio(languageOf);
  const [query, setQuery] = useState("");
  const [chosen, setChosen] = useState<string | null>(null);
  const named = useMemo(() => {
    const all = (channels ?? []).map((it) => ({
      ...it,
      text: channelName(catalog, it.id, language, it.name),
    }));
    return all.sort((a, b) => a.text.localeCompare(b.text));
  }, [channels, catalog, language]);
  if (!channels) {
    return (
      <div className="empty">
        <span>{words.laps.choose}</span>
      </div>
    );
  }
  const found = named.filter((it) =>
    `${it.text} ${it.id}`.toLowerCase().includes(query.toLowerCase()),
  );
  const selected = channels.find((it) => it.id === (chosen ?? found[0]?.id));
  return (
    <div className="pair">
      <aside className="panel">
        <input
          className="input"
          type="search"
          placeholder={words.common.search}
          aria-label={words.common.search}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <div className="list">
          {found.map((it) => (
            <button
              key={it.id}
              type="button"
              aria-current={it.id === selected?.id}
              onClick={() => setChosen(it.id)}
            >
              {it.text}
              <small>{it.unit}</small>
            </button>
          ))}
        </div>
      </aside>
      {selected && <Editor key={selected.id} channel={selected} />}
    </div>
  );
}
