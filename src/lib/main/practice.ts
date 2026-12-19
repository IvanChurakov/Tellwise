// Pure helpers for "Practice": which questions to ask, which voice reads them, placeholders.
import type { Interview, PracticeItem, PracticeSources, PrepQuestion } from '../ipc'

export const COUNTS = [5, 10, 15] as const
/** A rough ceiling per reviewed answer, for the hint before the start. */
export const USD_PER_ANSWER = 0.02
/** The microphone never stays on longer than this for one answer. */
export const MAX_LISTEN_MS = 5 * 60_000

export const toItem = (q: PrepQuestion): PracticeItem => ({ question_id: q.id, topic: q.topic, question: q.question.trim() })

/** Weak answers first, then questions without a draft. */
export function weakItems(s: PracticeSources, count: number): PracticeItem[] {
  return [...s.weak, ...s.undrafted].slice(0, count)
}

/** The card's question an item stands for. */
export function cardQuestion(card: Interview, item: PracticeItem): PrepQuestion | null {
  const key = (s: string) => s.trim().toLowerCase()
  return card.prep.find((q) => q.id === item.question_id) ?? card.prep.find((q) => key(q.question) === key(item.question)) ?? null
}

export const VOICE_LANGUAGES = ['uk', 'en', 'no', 'it'] as const
export type VoiceLanguage = (typeof VOICE_LANGUAGES)[number]

/** Common Norwegian words that English does not have. */
const NORWEGIAN =
  /[æøå]|(?<!\p{L})(?:og|er|ikke|det|hva|hvordan|hvorfor|hvor|hvem|hvilke[nt]?|jeg|deg|din|ditt|dine|av|til|har|hvis|fortell|beskriv|forklar|noe|noen|skal)(?!\p{L})/iu

/** Common Italian words that neither English nor Norwegian has. */
const ITALIAN =
  /[àèìòù]|(?<!\p{L})(?:che|come|perch[eé]|quando|dove|chi|qual[ei]?|il|lo|gli|della|dello|delle|degli|del|una|non|sei|hai|puoi|raccontami|parlami|descrivi|spiega|spiegami|tuo|tua|tuoi|questo|questa)(?!\p{L})/iu

export function languageOf(text: string): VoiceLanguage {
  if (/\p{Script=Cyrillic}/u.test(text)) return 'uk'
  if (ITALIAN.test(text)) return 'it'
  return NORWEGIAN.test(text) ? 'no' : 'en'
}

/** A voice that works on this computer. Online voices would send the question to their service. */
export function localVoice(voices: SpeechSynthesisVoice[], lang: VoiceLanguage): SpeechSynthesisVoice | null {
  // Windows calls Norwegian by its written form: nb-NO.
  const codes = lang === 'no' ? ['nb', 'no', 'nn'] : [lang]
  const mine = voices.filter((v) => v.localService && codes.includes(v.lang.toLowerCase().split(/[-_]/)[0]))
  return mine.find((v) => v.default) ?? mine[0] ?? null
}

/** Splits a suggested answer so that "[what is missing?]" can be marked. */
export function gaps(text: string): { text: string; gap: boolean }[] {
  return text
    .split(/(\[[^\]\n]+\])/)
    .map((part, i) => ({ text: part, gap: i % 2 === 1 }))
    .filter((p) => p.text)
}

export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000))
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}
