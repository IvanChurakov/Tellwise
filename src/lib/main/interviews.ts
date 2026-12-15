// Pure helpers for the interview list: grouping by date, what to open first, and dates in words.
import type { Interview } from '../ipc'

export type Group = 'today' | 'upcoming' | 'undated' | 'past'
export interface InterviewGroup {
  group: Group
  items: Interview[]
}

/** An interview counts as past this long after it was due to start. */
const PAST_AFTER_MS = 3 * 60 * 60 * 1000
const DAY_MS = 24 * 60 * 60 * 1000

/** Local start time, or null when there is none (or it is unreadable). */
export function startOf(at: string | null): Date | null {
  if (!at) return null
  const d = new Date(at)
  return Number.isNaN(d.getTime()) ? null : d
}

/** Whole calendar days from `now` to `d` (0 = today, 1 = tomorrow). */
function dayDiff(d: Date, now: Date): number {
  const midnight = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime()
  return Math.round((midnight(d) - midnight(now)) / DAY_MS)
}

function groupOf(i: Interview, now: Date): Group {
  const d = startOf(i.at)
  if (!d) return 'undated'
  if (now.getTime() - d.getTime() > PAST_AFTER_MS) return 'past'
  return dayDiff(d, now) <= 0 ? 'today' : 'upcoming'
}

export function groupInterviews(list: Interview[], now: Date): InterviewGroup[] {
  const order: Group[] = ['today', 'upcoming', 'undated', 'past']
  return order
    .map((group) => {
      const items = list.filter((i) => groupOf(i, now) === group)
      const time = (i: Interview) => startOf(i.at)?.getTime() ?? 0
      items.sort((a, b) => (group === 'past' ? time(b) - time(a) : time(a) - time(b)))
      return { group, items }
    })
    .filter((g) => g.items.length > 0)
}

/** The card to open first: the active one unless it is past, then the soonest. */
export function pickInitial(list: Interview[], activeId: string | null, now: Date): string | null {
  const active = list.find((i) => i.id === activeId)
  if (active && groupOf(active, now) !== 'past') return active.id
  return groupInterviews(list, now)[0]?.items[0].id ?? null
}

export interface DayWords {
  yesterday: string
  today: string
  tomorrow: string
}

/** "вчора 18:20", "сьогодні 15:00", "завтра 11:30", "чт, 17 груд., 16:00"; '' without a date. */
export function formatWhen(at: string | null, now: Date, lang: string, words: DayWords): string {
  const d = startOf(at)
  if (!d) return ''
  const time = formatTime(at, lang)
  const diff = dayDiff(d, now)
  if (diff === 0) return `${words.today} ${time}`
  if (diff === -1) return `${words.yesterday} ${time}`
  if (diff === 1) return `${words.tomorrow} ${time}`
  const sameYear = d.getFullYear() === now.getFullYear()
  const date = d.toLocaleDateString(lang, {
    weekday: 'short', day: 'numeric', month: 'short', year: sameYear ? undefined : 'numeric',
  })
  return `${date}, ${time}`
}

export function formatTime(at: string | null, lang: string): string {
  return startOf(at)?.toLocaleTimeString(lang, { hour: '2-digit', minute: '2-digit', hour12: false }) ?? ''
}
