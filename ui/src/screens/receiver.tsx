import { useEffect, useState } from "react";
import { Dialog } from "../parts/menu.tsx";
import { ask } from "../service/client.ts";
import type { ReceiverInfo } from "../service/types.ts";
import { attempt, describe, useStudio, useText } from "../state/studio.ts";

/** A code for cameras, as one path in a square. */
function ScanCode({ content, label }: { content: string; label: string }) {
  const [code, setCode] = useState<{ size: number; path: string } | null>(null);
  useEffect(() => {
    let wanted = true;
    void import("uqr").then(({ encode }) => {
      const { data, size } = encode(content, { ecc: "M", border: 2 });
      const dots = data.flatMap((row, y) => row.map((on, x) => (on ? `M${x} ${y}h1v1h-1z` : "")));
      if (wanted) setCode({ size, path: dots.join("") });
    });
    return () => {
      wanted = false;
    };
  }, [content]);
  // Cameras want it dark on light, whatever the theme.
  return (
    <svg
      className="scancode"
      viewBox={`0 0 ${code?.size ?? 1} ${code?.size ?? 1}`}
      shapeRendering="crispEdges"
      role="img"
      aria-label={label}
    >
      <path d={code?.path ?? ""} />
    </svg>
  );
}

function Connect({ receiver, onClose }: { receiver: ReceiverInfo; onClose: () => void }) {
  const words = useText();
  return (
    <Dialog title={words.receiver.connect} onClose={onClose}>
      <p>{words.receiver.scan}</p>
      {receiver.link && <ScanCode content={receiver.link} label={words.receiver.connect} />}
      <p className="quiet">
        {words.receiver.firewall} <b className="figure">{receiver.port}</b>
      </p>
      <div className="row end">
        <button type="button" className="button main" onClick={onClose}>
          {receiver.device ? words.common.done : words.common.close}
        </button>
      </div>
    </Dialog>
  );
}

/** Lets devices copy their recordings to this computer by themselves. */
export function ReceiverCard() {
  const words = useText();
  const receiver = useStudio((state) => state.receiver);
  const [connecting, setConnecting] = useState(false);
  if (!receiver) return null;
  const turn = async (on: boolean) => {
    const next = await attempt(ask({ do: "receive", on }));
    if (!next) return;
    useStudio.setState({ receiver: next });
    if (on && !next.problem) setConnecting(true);
  };
  const { on, problem, device } = receiver;
  return (
    <div className="card">
      <label className="row">
        <h3 className="grow">{words.receiver.title}</h3>
        <input type="checkbox" checked={on} onChange={(event) => void turn(event.target.checked)} />
      </label>
      {problem ? (
        <p className="bad">{describe(problem)}</p>
      ) : (
        <span className="quiet">
          {on
            ? device
              ? `${words.receiver.from} ${device}`
              : words.receiver.waiting
            : words.receiver.hint}
        </span>
      )}
      {on && !problem && (
        <button
          type="button"
          className={device ? "button" : "button main"}
          onClick={() => setConnecting(true)}
        >
          {words.receiver.connect}
        </button>
      )}
      {connecting && on && <Connect receiver={receiver} onClose={() => setConnecting(false)} />}
    </div>
  );
}
