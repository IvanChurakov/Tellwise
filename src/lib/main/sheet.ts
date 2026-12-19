// What the cheat sheet shows, shared by its editor's preview and the overlay.
import type { Interview, Story } from '../ipc'

export interface SheetContent {
  facts: string[]
  stories: { title: string; short: string }[]
  questions: { question: string; answer: string }[]
  /** The user's questions to them. */
  ask: string[]
}

const lines = (text: string) => text.split('\n').map((l) => l.trim()).filter(Boolean)

export function sheetOf(card: Interview, stories: Story[]): SheetContent {
  return {
    facts: lines(card.sheet.facts),
    stories: stories
      .filter((s) => card.sheet.stories.includes(s.id) && s.short.trim())
      .map((s) => ({ title: s.title.trim(), short: s.short.trim() })),
    questions: card.prep
      .filter((q) => q.pinned && q.question.trim())
      .map((q) => ({ question: q.question.trim(), answer: firstSentence(q.answer) })),
    ask: lines(card.questions),
  }
}

export function isEmptySheet(s: SheetContent): boolean {
  return !s.facts.length && !s.stories.length && !s.questions.length && !s.ask.length
}

/** Markdown without its marks, for a line of plain text. */
export function plain(markdown: string): string {
  return markdown
    .replace(/```[\s\S]*?(```|$)/g, ' ')
    .replace(/^\s*(?:#+|[-*+]|\d+\.|>)\s+/gm, '')
    .replace(/(\*\*|__|`)/g, '')
    .trim()
}

/** Enough of an answer to remember the rest by. */
export function firstSentence(text: string): string {
  const flat = text.replace(/\s+/g, ' ').trim()
  return flat.match(/^.*?[.!?…](?=\s|$)/u)?.[0] ?? flat
}

// A number, possibly with a currency before and a unit after, standing on its own.
const NUMBER =
  /(?<![\p{L}\d])(?:[$€₴£]\s?)?\d+(?:[.,:/ ]\d+)*(?:\s?(?:%|млрд|млн|тис\.?|хв|год|мс|сек|ms|min|sec|sek|timer|mill\.?|mrd\.?|kr|mln|mld|mila|ore|bn|k|m|h|s)(?![\p{L}\d]))?(?![\p{L}\d])/giu

/** Splits a line so that numbers can be shown in bold. */
export function emphasize(text: string): { text: string; strong: boolean }[] {
  const parts: { text: string; strong: boolean }[] = []
  let at = 0
  for (const m of text.matchAll(NUMBER)) {
    if (m.index > at) parts.push({ text: text.slice(at, m.index), strong: false })
    parts.push({ text: m[0], strong: true })
    at = m.index + m[0].length
  }
  if (at < text.length) parts.push({ text: text.slice(at), strong: false })
  return parts
}
