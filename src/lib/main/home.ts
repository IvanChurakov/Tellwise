// Pure rules for Home: which block gets the one green button, and the badge on a card row.
import { startOf } from './interviews'

/** What Home leads with: a running call, a reminder, a call that just ended, or the quick start. */
export type Lead = 'call' | 'reminder' | 'ended' | 'quick'

export function leadOf(s: { call: boolean; reminder: boolean; ended: boolean }): Lead {
  if (s.call) return 'call'
  if (s.reminder) return 'reminder'
  if (s.ended) return 'ended'
  return 'quick'
}

export type Badge = { kind: 'live' } | { kind: 'soon'; mins: number } | { kind: 'now' } | null

const SOON_MS = 15 * 60_000
const NOW_FOR_MS = 60 * 60_000

/** "live": this card's call runs; "soon": it starts within 15 minutes; "now": it began up to an hour ago. */
export function badgeFor(at: string | null, now: Date, live: boolean): Badge {
  if (live) return { kind: 'live' }
  const start = startOf(at)
  if (!start) return null
  const ahead = start.getTime() - now.getTime()
  if (ahead > 0 && ahead <= SOON_MS) return { kind: 'soon', mins: Math.ceil(ahead / 60_000) }
  if (ahead <= 0 && -ahead <= NOW_FOR_MS) return { kind: 'now' }
  return null
}
