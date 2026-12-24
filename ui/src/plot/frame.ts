/**
 * Draws what changed, once for each frame of the screen. Browsers give no
 * frames to a window that nobody sees, and then nothing is drawn.
 */
const waiting = new Set<() => void>();
let asked = false;

function run() {
  asked = false;
  const tasks = [...waiting];
  waiting.clear();
  for (const task of tasks) task();
}

export function nextFrame(task: () => void) {
  waiting.add(task);
  if (!asked) {
    asked = true;
    requestAnimationFrame(run);
  }
}

export function forget(task: () => void) {
  waiting.delete(task);
}
