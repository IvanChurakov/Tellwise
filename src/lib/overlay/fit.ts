/**
 * How many items of a row fit in `room` px, in order. When not all of them fit, room is kept
 * for a "More" button of `moreWidth` px that holds the rest. Before the row is measured
 * (`room` 0) everything is shown.
 */
export function fitCount(widths: number[], gap: number, room: number, moreWidth: number): number {
  if (room <= 0) return widths.length
  const total = widths.reduce((sum, w, i) => sum + w + (i ? gap : 0), 0)
  if (total <= room) return widths.length
  let used = 0
  let n = 0
  for (const w of widths) {
    const next = used + (n ? gap : 0) + w
    if (next + gap + moreWidth > room) break
    used = next
    n++
  }
  return n
}
