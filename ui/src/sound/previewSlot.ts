// Sole active 试听 handle shared by 落子声 and 读秒声: starting any preview stops the previous one.
let stopPreviewing: (() => void) | null = null;

/** Stops the previous preview and registers `stop` as the active preview. */
export function claimPreview(stop: () => void): void {
  stopPreview();
  stopPreviewing = stop;
}

/** Stops the active preview, if any. */
export function stopPreview(): void {
  const stop = stopPreviewing;
  stopPreviewing = null;
  stop?.();
}
