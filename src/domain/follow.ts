export type Span = { top: number; bottom: number }

/**
 * Whether the list must scroll to show the passage playing now. A passage
 * taller than the list only needs its start on screen; a row that is not
 * mounted (undefined) is off screen.
 */
export function needsScroll(row: Span | undefined, list: Span): boolean {
  if (row === undefined || row.top < list.top || row.top >= list.bottom) {
    return true
  }
  return row.bottom > list.bottom && row.bottom - row.top <= list.bottom - list.top
}
