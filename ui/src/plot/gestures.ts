/** What people do on a plot with a mouse, a pen or their fingers. */
export interface Gestures {
  /** The pointer is here. Nothing: it left. */
  hover(x: number | null): void;
  /** Keeps the cursor where it is, or lets it go. */
  pin(): void;
  pan(pixels: number): void;
  zoom(factor: number, x: number): void;
  measure(from: number, to: number | null): void;
  fit(): void;
  menu(event: { clientX: number; clientY: number }): void;
}

/** Less than this is a click with a shaky hand. */
const SLOP = 5;
const LONG_PRESS = 500;

export function attachGestures(element: HTMLElement, on: Gestures): () => void {
  const stop = new AbortController();
  const options = { signal: stop.signal };
  /** Where the fingers or the pressed mouse are. */
  const down = new Map<number, { x: number; y: number }>();
  let mode: "none" | "press" | "pan" | "measure" | "cursor" | "pinch" = "none";
  let begun = { x: 0, y: 0 };
  let timer = 0;

  const local = (event: MouseEvent) => event.clientX - element.getBoundingClientRect().left;
  const pinch = () => {
    const [a, b] = [...down.values()];
    if (!a || !b) return { middle: 0, apart: 1 };
    return { middle: (a.x + b.x) / 2, apart: Math.max(20, Math.hypot(a.x - b.x, a.y - b.y)) };
  };
  let last = { middle: 0, apart: 1 };

  element.addEventListener(
    "pointerdown",
    (event) => {
      if (event.pointerType === "mouse" && event.button !== 0) return;
      const x = local(event);
      down.set(event.pointerId, { x, y: event.clientY });
      element.setPointerCapture(event.pointerId);
      window.clearTimeout(timer);
      if (down.size === 2) {
        mode = "pinch";
        last = pinch();
        return;
      }
      begun = { x, y: event.clientY };
      if (event.pointerType === "touch") {
        mode = "cursor";
        on.hover(x);
        timer = window.setTimeout(() => {
          mode = "none";
          on.menu(event);
        }, LONG_PRESS);
      } else {
        mode = event.shiftKey ? "measure" : "press";
      }
    },
    options,
  );

  element.addEventListener(
    "pointermove",
    (event) => {
      const x = local(event);
      const before = down.get(event.pointerId);
      if (!before) {
        if (event.pointerType !== "touch") on.hover(x);
        return;
      }
      down.set(event.pointerId, { x, y: event.clientY });
      const far = Math.hypot(x - begun.x, event.clientY - begun.y) > SLOP;
      if (far) window.clearTimeout(timer);
      if (mode === "press" && far) mode = "pan";
      if (mode === "pan") on.pan(x - before.x);
      else if (mode === "measure") on.measure(begun.x, x);
      else if (mode === "cursor") on.hover(x);
      else if (mode === "pinch") {
        const now = pinch();
        on.pan(now.middle - last.middle);
        on.zoom(last.apart / now.apart, now.middle);
        last = now;
      }
    },
    options,
  );

  const up = (event: PointerEvent) => {
    window.clearTimeout(timer);
    if (!down.delete(event.pointerId)) return;
    if (event.type === "pointerup" && mode === "press") {
      on.measure(0, null);
      on.pin();
    }
    // The finger that is left does not move the cursor away.
    if (down.size === 0) mode = "none";
    else if (mode === "pinch") mode = "none";
  };
  element.addEventListener("pointerup", up, options);
  element.addEventListener("pointercancel", up, options);
  element.addEventListener("pointerleave", () => down.size === 0 && on.hover(null), options);
  element.addEventListener("dblclick", () => on.fit(), options);
  element.addEventListener(
    "contextmenu",
    (event) => {
      event.preventDefault();
      // On a touch screen this is the long press that was handled above.
      if (mode !== "cursor" && mode !== "none") return;
      if (event.button === 2) on.menu(event);
    },
    options,
  );
  element.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      const unit = event.deltaMode === 1 ? 30 : 1;
      const [dx, dy] = [event.deltaX * unit, event.deltaY * unit];
      // Two fingers sideways on a touch pad, or Shift with a wheel.
      if (Math.abs(dx) > Math.abs(dy)) on.pan(-dx);
      else if (event.shiftKey) on.pan(-dy);
      else on.zoom(Math.exp(dy * (event.ctrlKey ? 0.01 : 0.0022)), local(event));
    },
    { ...options, passive: false },
  );
  return () => {
    window.clearTimeout(timer);
    stop.abort();
  };
}
