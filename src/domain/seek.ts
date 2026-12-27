/** Milliseconds under the finger at x on a bar of the given width. */
export function seekAt(x: number, width: number, durationMs: number): number {
  if (width <= 0) {
    return 0
  }
  return Math.round(Math.min(1, Math.max(0, x / width)) * durationMs)
}

/** Moves a position by delta without leaving the recording. */
export function skip(fromMs: number, deltaMs: number, durationMs: number): number {
  return Math.min(durationMs, Math.max(0, fromMs + deltaMs))
}
