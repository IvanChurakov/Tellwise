// Pure rules for Home: which block gets the one green button, and the badge on a card row.
import type { SttProviderKind } from '../ipc'
import { startOf } from './interviews'

/** What Home leads with: a running call, what is missing before any call can start, a reminder,
 *  a call that just ended, or the quick start. */
export type Lead = 'call' | 'setup' | 'reminder' | 'ended' | 'quick'

export function leadOf(s: { call: boolean; setup: boolean; reminder: boolean; ended: boolean }): Lead {
  if (s.call) return 'call'
  if (s.setup) return 'setup'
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

/** Something Home asks to set up. Only an `stt_*` one stops a call from starting. */
export type Need = 'stt_deepgram' | 'stt_google' | 'stt_whisper' | 'mic' | 'call_audio' | 'answers'

export function needsOf(
  r: { provider: SttProviderKind; listen_ready: boolean; answer_model: string | null },
  devices: { mic: boolean; call: boolean } | null,
): Need[] {
  const out: Need[] = []
  if (!r.listen_ready) out.push(r.provider === 'gemini' ? 'stt_google' : r.provider === 'whisper' ? 'stt_whisper' : 'stt_deepgram')
  if (devices && !devices.mic) out.push('mic')
  if (devices && !devices.call) out.push('call_audio')
  if (!r.answer_model) out.push('answers')
  return out
}

export const blocks = (n: Need) => n.startsWith('stt_')
