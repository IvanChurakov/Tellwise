// Time in the overlay: how long a conversation lasts and whether an answer is still being read.

/** 5:07, 1:05:07. */
export function duration(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000))
  const two = (n: number) => String(n).padStart(2, '0')
  const h = Math.floor(s / 3600)
  const m = Math.floor(s / 60) % 60
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`
}

/** Words said aloud in a second at a calm pace. */
const PACE = 2.3
/** Nobody reads a long answer to the end; after this a new one may take its place. */
const LONGEST_MS = 45_000
const SHORTEST_MS = 5_000

/** How long reading this text aloud takes. */
export function readingMs(text: string): number {
  const words = text.trim() ? text.trim().split(/\s+/).length : 0
  return words ? Math.min(LONGEST_MS, Math.max(SHORTEST_MS, (words / PACE) * 1000)) : 0
}

/** The answer has been on screen (or was scrolled) too recently to have been read out. */
export const stillReading = (text: string, sinceMs: number) => sinceMs < readingMs(text)
