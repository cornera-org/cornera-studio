import { type ReactNode, useEffect, useState } from "react";

/** A few choices next to each other. */
export function Switch<T extends string>({
  value,
  options,
  onChange,
  label,
  off = false,
}: {
  value: T;
  options: [T, string][];
  onChange: (value: T) => void;
  label: string;
  off?: boolean;
}) {
  return (
    <fieldset className="switch" aria-label={label} style={{ margin: 0, padding: 0 }}>
      {options.map(([id, name]) => (
        <button
          key={id}
          type="button"
          aria-pressed={id === value}
          disabled={off}
          onClick={() => onChange(id)}
        >
          {name}
        </button>
      ))}
    </fieldset>
  );
}

export function Field({
  label,
  children,
  inline = false,
}: {
  label: string;
  children: ReactNode;
  inline?: boolean;
}) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the control is one of the children
    <label className={inline ? "field inline" : "field"}>
      <span>{label}</span>
      {children}
    </label>
  );
}

/** Text that counts once people are done with it. */
export function TextInput({
  value,
  onCommit,
  ...rest
}: {
  value: string;
  onCommit: (value: string) => void;
  placeholder?: string;
  className?: string;
  "aria-label"?: string;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (draft === value) return;
    onCommit(draft);
    // Ready for the next one, if nothing is kept in it.
    if (value === "") setDraft("");
  };
  return (
    <input
      {...rest}
      className={rest.className ?? "input"}
      value={draft}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => event.key === "Enter" && commit()}
    />
  );
}

/** A number, or nothing for what is chosen automatically. */
export function NumberInput({
  value,
  onCommit,
  placeholder,
  ...rest
}: {
  value: number | null | undefined;
  onCommit: (value: number | undefined) => void;
  placeholder?: string;
  "aria-label"?: string;
}) {
  const commit = (text: string) => {
    const number = Number(text.trim().replace(",", ".").replace("−", "-"));
    if (text.trim() === "") onCommit(undefined);
    else if (Number.isFinite(number)) onCommit(number);
  };
  const shown = value == null ? "" : String(value);
  return <TextInput {...rest} value={shown} placeholder={placeholder} onCommit={commit} />;
}
