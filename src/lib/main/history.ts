// Pure helpers for "History": grouping, durations and search highlighting.
import type { SessionSummary } from '../ipc'

export type SessionGroup = 'recent' | 'earlier'

/** The last seven calendar days, then the rest; the order inside stays. */
export function groupSessions(list: SessionSummary[], now: Date): { group: SessionGroup; items: SessionSummary[] }[] {
  const from = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 6).getTime()
  const recent = list.filter((s) => s.started_ms >= from)
  const earlier = list.filter((s) => s.started_ms < from)
  return (
    [
      { group: 'recent', items: recent },
      { group: 'earlier', items: earlier },
    ] as const
  )
    .filter((g) => g.items.length > 0)
    .map((g) => ({ ...g }))
}

export function spanParts(ms: number): { h: number; m: number; s: number } {
  const total = Math.max(0, Math.round(ms / 1000))
  return { h: Math.floor(total / 3600), m: Math.floor((total % 3600) / 60), s: total % 60 }
}

/** Local "YYYY-MM-DDTHH:MM", the form the interview date helpers read. */
export function localStamp(ms: number): string {
  const d = new Date(ms)
  const two = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:${two(d.getMinutes())}`
}

/** Splits text so that matches of `query` can be marked. */
export function highlight(text: string, query: string): { text: string; hit: boolean }[] {
  const q = query.trim()
  if (!q) return [{ text, hit: false }]
  const escaped = q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  return text
    .split(new RegExp(`(${escaped})`, 'giu'))
    .map((part, i) => ({ text: part, hit: i % 2 === 1 }))
    .filter((p) => p.text)
}
