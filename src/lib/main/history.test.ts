import { describe, expect, it } from 'vitest'
import type { SessionSummary } from '../ipc'
import { groupSessions, highlight, spanParts } from './history'

const now = new Date(2026, 11, 15, 12, 0)
const at = (daysAgo: number, id: string): SessionSummary => ({
  id, started_ms: new Date(2026, 11, 15 - daysAgo, 23, 0).getTime(), ended_ms: 0, card: null, conclusion: null, practice: false,
})

describe('groupSessions', () => {
  it('splits the last seven calendar days from the rest and keeps the order', () => {
    const groups = groupSessions([at(0, 'a'), at(6, 'b'), at(7, 'c'), at(40, 'd')], now)
    expect(groups.map((g) => [g.group, g.items.map((s) => s.id)])).toEqual([
      ['recent', ['a', 'b']],
      ['earlier', ['c', 'd']],
    ])
    expect(groupSessions([], now)).toEqual([])
  })
})

describe('spanParts', () => {
  it('rounds to what is worth reading', () => {
    expect(spanParts(47 * 60_000)).toEqual({ h: 0, m: 47, s: 0 })
    expect(spanParts(190_400)).toEqual({ h: 0, m: 3, s: 10 })
    expect(spanParts(3_900_000)).toEqual({ h: 1, m: 5, s: 0 })
    expect(spanParts(-5)).toEqual({ h: 0, m: 0, s: 0 })
  })
})

describe('highlight', () => {
  const marked = (text: string, q: string) => highlight(text, q).filter((p) => p.hit).map((p) => p.text)
  it('marks every match in any case and keeps the text whole', () => {
    expect(marked('Redis, а потім REDIS', 'redis')).toEqual(['Redis', 'REDIS'])
    expect(highlight('a.b', '.').map((p) => p.text).join('')).toBe('a.b')
    expect(marked('a.b axb', 'a.b')).toEqual(['a.b'])
    expect(highlight('текст', '  ')).toEqual([{ text: 'текст', hit: false }])
  })
})
