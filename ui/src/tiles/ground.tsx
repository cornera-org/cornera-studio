import { useEffect, useState } from "react";
import type { Place } from "../plot/ground.ts";
import type { SurfaceHandle } from "../plot/surface.tsx";
import { reasonOf } from "../service/client.ts";
import { imageryAt, onImages } from "../service/images.ts";
import type { Imagery } from "../service/types.ts";
import { useText } from "../state/studio.ts";

export interface Ground {
  origin: Place;
  source: Imagery;
}

/** The aerial images for a map, or why there are none. */
export function useGround(
  origin: Place | null | undefined,
  on: boolean | undefined,
  surface: React.RefObject<SurfaceHandle | null>,
): { ground: Ground | null; problem: "none" | "offline" | null } {
  const [ground, setGround] = useState<Ground | null>(null);
  const [problem, setProblem] = useState<"none" | "offline" | null>(null);
  const [lat, lon] = origin ?? [];
  useEffect(() => {
    setGround(null);
    setProblem(null);
    if (!on || lat === undefined || lon === undefined) return;
    let current = true;
    imageryAt([lat, lon]).then(
      (source) => current && setGround({ origin: [lat, lon], source }),
      (error) => current && setProblem(reasonOf(error).kind === "device" ? "offline" : "none"),
    );
    const stop = onImages(() => surface.current?.draw());
    return () => {
      current = false;
      stop();
    };
  }, [on, lat, lon, surface]);
  return { ground, problem };
}

/** Around lines and texts on a photograph. */
export const OUTLINE = "rgb(0 0 0 / 0.6)";

/** Colours read better on darker images. */
export function dim(context: CanvasRenderingContext2D, width: number, height: number) {
  context.fillStyle = "rgb(0 0 0 / 0.3)";
  context.fillRect(0, 0, width, height);
}

export function paintLabel(
  context: CanvasRenderingContext2D,
  label: string,
  x: number,
  y: number,
  colour: string,
  outlined: boolean,
) {
  if (outlined) {
    context.strokeStyle = OUTLINE;
    context.lineWidth = 4;
    context.strokeText(label, x, y);
  }
  context.fillStyle = colour;
  context.fillText(label, x, y);
}

/** Whose images they are, which has to be there. */
export function Credit({ ground, problem }: ReturnType<typeof useGround>) {
  const words = useText();
  if (ground) return <span className="credit">{ground.source.credit}</span>;
  if (!problem) return null;
  return (
    <span className="credit">
      {problem === "offline" ? words.tile.imagesOffline : words.tile.noImages}
    </span>
  );
}
