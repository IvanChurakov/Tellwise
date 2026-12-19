import { describe, expect, it } from 'vitest'
import type { Interview } from '../ipc'
import { formatWhen, groupInterviews, pickInitial } from './interviews'

const now = new Date(2026, 11, 15, 14, 0)
const words = { yesterday: 'вчора', today: 'сьогодні', tomorrow: 'завтра' }
const iv = (id: string, at: string | null): Interview => ({
  id, at, kind: 'interview', no_reminder: false, company: id, role: '', stage: 'technical', preset_id: null, language_them: 'auto', job: '', notes: '', questions: '',
  prep: [], sheet: { facts: '', stories: [] },
})

describe('groupInterviews', () => {
  it('splits by day, soonest first, past newest first, and skips empty groups', () => {
    const list = [
      iv('later', '2026-12-17T16:00'), iv('old', '2026-12-01T10:00'), iv('none', null), iv('tomorrow', '2026-12-16T11:30'),
      iv('today', '2026-12-15T15:00'), iv('recent', '2026-12-10T12:00'),
    ]
    expect(groupInterviews(list, now).map((g) => [g.group, g.items.map((i) => i.id)])).toEqual([
      ['today', ['today']],
      ['upcoming', ['tomorrow', 'later']],
      ['undated', ['none']],
      ['past', ['recent', 'old']],
    ])
    expect(groupInterviews([iv('none', null)], now).map((g) => g.group)).toEqual(['undated'])
  })

  it('keeps a running interview in today and moves it to past three hours in', () => {
    expect(groupInterviews([iv('a', '2026-12-15T11:30')], now)[0].group).toBe('today')
    expect(groupInterviews([iv('a', '2026-12-15T10:30')], now)[0].group).toBe('past')
  })

  it('treats a broken date as no date', () => {
    expect(groupInterviews([iv('a', 'soon')], now)[0].group).toBe('undated')
  })
})

describe('pickInitial', () => {
  it('prefers the active card unless it is past, then the soonest one', () => {
    const list = [iv('past', '2026-12-10T12:00'), iv('later', '2026-12-17T16:00'), iv('next', '2026-12-16T11:30')]
    expect(pickInitial(list, 'later', now)).toBe('later')
    expect(pickInitial(list, 'past', now)).toBe('next')
    expect(pickInitial(list, null, now)).toBe('next')
    expect(pickInitial([list[0]], null, now)).toBe('past')
    expect(pickInitial([], null, now)).toBeNull()
  })
})

describe('formatWhen', () => {
  it('names today and tomorrow and gives the date otherwise', () => {
    expect(formatWhen('2026-12-15T15:00', now, 'uk', words)).toBe('сьогодні 15:00')
    expect(formatWhen('2026-12-14T18:20', now, 'uk', words)).toBe('вчора 18:20')
    expect(formatWhen('2026-12-16T11:30', now, 'uk', words)).toBe('завтра 11:30')
    const far = formatWhen('2026-12-17T16:00', now, 'uk', words)
    expect(far).toContain('17')
    expect(far).toContain('16:00')
    expect(formatWhen(null, now, 'uk', words)).toBe('')
  })
})
