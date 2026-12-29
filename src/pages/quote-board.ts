// SPDX-License-Identifier: GPL-3.0-only
// Keep this in sync with the native live session's board capacity.
export const LIVE_BOARD_LIMIT = 200;

/** `rows` with the objects of `before` for the rows that did not change, and `before` itself when
 * nothing did: a list that is read again every second then only redraws what is new. */
export function keepUnchangedRows<T extends { symbol: string }>(before: T[], rows: T[]): T[] {
  const known = new Map(before.map((row) => [row.symbol, row]));
  const kept = rows.map((row) => {
    const old = known.get(row.symbol);
    return old && (Object.keys(row) as (keyof T)[]).every((key) => old[key] === row[key]) ? old : row;
  });
  return kept.length === before.length && kept.every((row, index) => row === before[index]) ? before : kept;
}

/** The most quotes set aside for alerts, radars and the status bar while a page is on screen. */
export const WATCH_RESERVE = 80;

export function liveBoardWindowStart(total: number, firstRow: number, visibleRows: number, limit = LIVE_BOARD_LIMIT): number {
  if (total <= limit) return 0;
  const first = Math.max(0, Math.floor(firstRow));
  // Overlap windows so that moving through a boundary keeps the visible rows subscribed.
  const stride = Math.max(1, Math.min(Math.floor(limit / 2), limit - Math.ceil(visibleRows) - 1));
  return Math.min(Math.floor(first / stride) * stride, total - limit);
}

/** Empty rows that carry the quote grid down to the bottom of the pane, including a short last page. */
export function quoteBoardPadCount(rowCount: number, viewportHeight: number, rowHeight: number): number {
  if (!(viewportHeight > 0) || !(rowHeight > 0)) return 0;
  const fit = Math.max(1, Math.ceil(viewportHeight / rowHeight));
  const count = Math.max(0, rowCount);
  if (count === 0) return fit;
  if (count < fit) return fit - count;
  const remainder = count % fit;
  return remainder === 0 ? 0 : fit - remainder;
}

/** Table width fills the pane; wider column sets keep their own width and scroll. */
export function quoteBoardFillWidth(columnsWidth: number, paneWidth: number): number {
  return Math.max(0, columnsWidth, paneWidth);
}
