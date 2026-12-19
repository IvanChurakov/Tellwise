import { describe, expect, it } from 'vitest'
import type { Interview, PrepQuestion, Story } from '../ipc'
import { emphasize, firstSentence, isEmptySheet, plain, sheetOf } from './sheet'

const strong = (text: string) => emphasize(text).filter((p) => p.strong).map((p) => p.text)
const question = (patch: Partial<PrepQuestion>): PrepQuestion => ({
  id: 'q', topic: 'technical', question: 'Q?', answer: '', story_id: null, needs_story: false, pinned: false, ...patch,
})
const story = (id: string, short: string): Story => ({
  id, title: `Story ${id}`, tags: [], situation: '', task: '', action: '', result: '', short,
})
const card = (patch: Partial<Interview>): Interview => ({
  id: 'a', kind: 'interview', no_reminder: false, company: 'Acme', role: '', stage: 'technical', at: null, preset_id: null, language_them: 'auto', job: '', notes: '',
  questions: '', prep: [], sheet: { facts: '', stories: [] }, ...patch,
})

describe('emphasize', () => {
  it('marks numbers with their units and keeps the text whole', () => {
    expect(strong('12 млн транзакцій, відкат за 1 хв, втрат 0')).toEqual(['12 млн', '1 хв', '0'])
    expect(strong('99.95% uptime, $2,500 saved, 40 ms')).toEqual(['99.95%', '$2,500', '40 ms'])
    expect(strong('HTTP2 і p99 без змін')).toEqual([])
    const text = 'від 3 до 5 людей'
    expect(emphasize(text).map((p) => p.text).join('')).toBe(text)
  })
})

describe('firstSentence', () => {
  it('stops at the end of a sentence, not inside a number', () => {
    expect(firstSentence('Ліміт 99.95 відсотка. Далі деталі.')).toBe('Ліміт 99.95 відсотка.')
    expect(firstSentence('Без крапки')).toBe('Без крапки')
    expect(firstSentence('  Рядок\nдругий. Ні.')).toBe('Рядок другий.')
  })
})

describe('plain', () => {
  it('drops markdown marks and code blocks', () => {
    expect(plain('## Суть\n**Так**, бо `Lua`.\n- раз')).toBe('Суть\nТак, бо Lua.\nраз')
    expect(plain('До\n```lua\nx = 1\n```\nпісля').replace(/\s+/g, ' ')).toBe('До після')
  })
})

describe('sheetOf', () => {
  it('collects facts, chosen stories, pinned questions and questions to ask', () => {
    const sheet = sheetOf(
      card({
        questions: 'Чергування?\n\n Успіх? ',
        prep: [question({ id: '1', question: 'A?', answer: 'Так. Бо.', pinned: true }), question({ id: '2', question: 'B?' })],
        sheet: { facts: '12 млн\n\n', stories: ['2', 'gone', '1', '3'] },
      }),
      [story('1', 'перша'), story('2', 'друга'), story('3', ' ')],
    )
    expect(sheet.facts).toEqual(['12 млн'])
    expect(sheet.stories.map((s) => s.short)).toEqual(['перша', 'друга'])
    expect(sheet.questions).toEqual([{ question: 'A?', answer: 'Так.' }])
    expect(sheet.ask).toEqual(['Чергування?', 'Успіх?'])
    expect(isEmptySheet(sheet)).toBe(false)
  })

  it('is empty for a bare card', () => {
    expect(isEmptySheet(sheetOf(card({}), []))).toBe(true)
  })
})
