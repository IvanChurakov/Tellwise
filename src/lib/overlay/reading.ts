// Reading an answer aloud: its key phrases, how far the speaker has got, and how long they talk.
import type { Segment } from '../ipc'

export interface Theses {
  theses: string[]
  /** The answer without the line of key phrases. */
  body: string
  /** The line of key phrases is still arriving. */
  pending: boolean
}

/** Answers may start with ">> a | b | c" (key phrases), then an empty line and the answer. */
export function parseTheses(text: string): Theses {
  if (text === '>') return { theses: [], body: '', pending: true }
  if (!text.startsWith('>>')) return { theses: [], body: text, pending: false }
  const nl = text.indexOf('\n')
  const line = nl < 0 ? text : text.slice(0, nl)
  const theses = line
    .slice(2)
    .split('|')
    .map((s) => s.trim())
    .filter(Boolean)
  return { theses, body: nl < 0 ? '' : text.slice(nl + 1).replace(/^\s+/, ''), pending: nl < 0 }
}

/** The answer as it is copied, saved and shown on the cheat sheet. */
export const bodyOf = (text: string) => parseTheses(text).body

/** Lower case letters and digits; long words keep their start, so inflected forms match. */
export function stem(word: string): string {
  const core = word.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')
  return core.length > 5 ? core.slice(0, 5) : core
}

export const words = (text: string) => text.split(/\s+/).filter(Boolean)

/** The same word, or forms of one: "платежі" and "платіжки" share their first letters. */
export const alike = (a: string, b: string) => a === b || (a.length >= 4 && b.length >= 4 && a.slice(0, 4) === b.slice(0, 4))

/** How far ahead a spoken word may jump: paraphrase skips words, but not whole paragraphs. */
const WINDOW = 14

/**
 * How many words of the answer have been said: each spoken word moves the place on to the
 * next matching word a little ahead. Short words are too common to place anyone.
 */
export function said(answer: string[], spoken: string[]): number {
  let pos = 0
  for (const s of spoken) {
    if (s.length < 3 && !/\d/.test(s)) continue
    const end = Math.min(answer.length, pos + WINDOW)
    for (let j = pos; j < end; j++) {
      if (alike(answer[j], s)) {
        pos = j + 1
        break
      }
    }
  }
  return pos
}

/**
 * The key phrase being talked about: the last one whose words the speaker has reached, or whose
 * sentence (`starts`: the first word of each) they have begun.
 */
export function thesisAt(theses: string[], answer: string[], pos: number, starts: number[] = []): number {
  if (!theses.length || !answer.length || pos <= 0) return -1
  let from = 0
  let current = -1
  theses.forEach((thesis, i) => {
    const keys = words(thesis).map(stem).filter((k) => k.length >= 3 || /\d/.test(k))
    let at = answer.findIndex((w, j) => j >= from && keys.some((k) => alike(k, w)))
    // A phrase in other words than the text: its share of the answer.
    if (at < 0) at = Math.max(from, Math.floor((i / theses.length) * answer.length))
    from = at
    const begins = starts.filter((s) => s <= at).at(-1) ?? at
    if (Math.min(at, begins) < pos) current = i
  })
  return current
}

/** Word indices of each sentence of the answer. */
export function sentences(answer: string[]): number[][] {
  const out: number[][] = []
  let current: number[] = []
  answer.forEach((w, i) => {
    current.push(i)
    if (/[.!?…]["»”)]*$/.test(w)) {
      out.push(current)
      current = []
    }
  })
  if (current.length) out.push(current)
  return out
}

const TAG = /(<[^>]+>)/

/** Wraps every word outside code in a numbered span, starting at `from`. */
export function wordify(html: string, from: number): { html: string; words: string[] } {
  const found: string[] = []
  let code = 0
  const out = html.split(TAG).map((part) => {
    if (part.startsWith('<')) {
      if (/^<(pre|code)\b/i.test(part)) code++
      else if (/^<\/(pre|code)>/i.test(part)) code = Math.max(0, code - 1)
      return part
    }
    if (code) return part
    return part.replace(/[^\s]+/g, (w) => {
      found.push(w.replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'"))
      return `<span class="w" data-w="${from + found.length - 1}">${w}</span>`
    })
  })
  return { html: out.join(''), words: found }
}

export interface Pace {
  /** How long the user has been talking without the interviewer saying anything. */
  ms: number
  /** What they said meanwhile. */
  text: string
}

/** The user's current stretch of speech, if they are still talking. */
export function pace(segments: Segment[], started: Map<number, number>, now: number, quietMs = 8_000): Pace | null {
  let first = -1
  for (let i = segments.length - 1; i >= 0; i--) {
    const s = segments[i]
    const text = (s.final_text + s.interim_text).trim()
    if (!text) continue
    if (s.speaker === 'them') break
    first = i
  }
  if (first < 0) return null
  const mine = segments.slice(first).filter((s) => s.speaker === 'me')
  const last = mine.at(-1)!
  if (now - last.at_ms > quietMs) return null
  const start = started.get(mine[0].id) ?? mine[0].at_ms
  return { ms: Math.max(0, now - start), text: mine.map((s) => `${s.final_text} ${s.interim_text}`.trim()).join(' ') }
}
