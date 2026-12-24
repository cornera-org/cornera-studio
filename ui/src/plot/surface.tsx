import { type ReactNode, type Ref, useEffect, useImperativeHandle, useRef } from "react";
import { colours } from "./colours.ts";
import { forget, nextFrame } from "./frame.ts";

export type Paint = (context: CanvasRenderingContext2D, width: number, height: number) => void;

export interface SurfaceHandle {
  /** Something on it changed. */
  draw: () => void;
}

/**
 * A canvas as large as its place. It is painted when its size, its theme or
 * the function that paints it changes, and when somebody asks for it.
 */
export function Surface({
  paint,
  handle,
  box,
  className = "surface",
  children,
}: {
  paint: Paint;
  handle?: Ref<SurfaceHandle>;
  box?: Ref<HTMLDivElement>;
  className?: string;
  children?: ReactNode;
}) {
  const outer = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const latest = useRef(paint);

  const draw = useRef(() => {
    const element = canvas.current;
    const context = element?.getContext("2d");
    if (!element || !context || !outer.current) return;
    const { clientWidth: width, clientHeight: height } = outer.current;
    if (width === 0 || height === 0) return;
    const scale = window.devicePixelRatio || 1;
    const [w, h] = [Math.round(width * scale), Math.round(height * scale)];
    if (element.width !== w || element.height !== h) {
      element.width = w;
      element.height = h;
    }
    context.setTransform(scale, 0, 0, scale, 0, 0);
    context.clearRect(0, 0, width, height);
    latest.current(context, width, height);
  }).current;

  useImperativeHandle(handle, () => ({ draw: () => nextFrame(draw) }), [draw]);
  useImperativeHandle(box, () => outer.current as HTMLDivElement, []);

  useEffect(() => {
    latest.current = paint;
    nextFrame(draw);
  }, [paint, draw]);

  useEffect(() => {
    const redraw = () => nextFrame(draw);
    const size = new ResizeObserver(redraw);
    if (outer.current) size.observe(outer.current);
    const theme = colours.subscribe(redraw);
    void document.fonts.ready.then(redraw);
    return () => {
      size.disconnect();
      theme();
      forget(draw);
    };
  }, [draw]);

  return (
    <div ref={outer} className={className}>
      <canvas ref={canvas} />
      {children}
    </div>
  );
}
