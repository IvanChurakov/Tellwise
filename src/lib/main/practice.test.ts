import { describe, expect, it } from 'vitest'
import type { Interview, PracticeItem } from '../ipc'
import { cardQuestion, clock, gaps, languageOf, localVoice, weakItems } from './practice'

const item = (question: string, question_id: string | null = null): PracticeItem => ({ question, question_id, topic: 'technical' })
const voice = (name: string, lang: string, localService: boolean, isDefault = false) =>
  ({ name, lang, localService, default: isDefault }) as SpeechSynthesisVoice

describe('practice', () => {
  it('asks weak answers before questions without a draft', () => {
    const s = { weak: [item('a'), item('b')], undrafted: [item('c'), item('d')] }
    expect(weakItems(s, 3).map((i) => i.question)).toEqual(['a', 'b', 'c'])
    expect(weakItems({ weak: [], undrafted: [] }, 5)).toEqual([])
  })

  it('never picks an online voice', () => {
    const voices = [voice('Aria Online', 'en-US', false, true), voice('Hazel', 'en-GB', true), voice('Zira', 'en-US', true)]
    expect(localVoice(voices, 'en')?.name).toBe('Hazel')
    expect(localVoice(voices, 'uk')).toBeNull()
    expect(localVoice([voice('Polina Online', 'uk-UA', false)], 'uk')).toBeNull()
    expect(localVoice([voice('Jon', 'nb-NO', true)], 'no')?.name).toBe('Jon')
    expect(localVoice(voices, 'no')).toBeNull()
  })

  it('tells the language of a question with foreign terms', () => {
    expect(languageOf('Коли Arc<Mutex<T>> стає вузьким місцем?')).toBe('uk')
    expect(languageOf('Why Acme?')).toBe('en')
    expect(languageOf('How do you deal with a slow database query?')).toBe('en')
    expect(languageOf('Hva er en indeks?')).toBe('no')
    expect(languageOf('Fortell om deg selv')).toBe('no')
    expect(languageOf('Hvordan finner du en treg spørring i PostgreSQL?')).toBe('no')
    expect(languageOf('Come trovi una query lenta?')).toBe('it')
    expect(languageOf('Raccontami del tuo ultimo progetto')).toBe('it')
    expect(languageOf('Perché vuoi lavorare qui?')).toBe('it')
    expect(languageOf('Tell me about your last project')).toBe('en')
    expect(localVoice([voice('Elsa', 'it-IT', true)], 'it')?.name).toBe('Elsa')
  })

  it('finds the question on the card by id, then by words', () => {
    const card = { prep: [{ id: 'q1', question: 'Why Acme? ' }, { id: 'q2', question: 'Deadlocks?' }] } as Interview
    expect(cardQuestion(card, item('reworded', 'q2'))?.id).toBe('q2')
    expect(cardQuestion(card, item('why acme?'))?.id).toBe('q1')
    expect(cardQuestion(card, item('new'))).toBeNull()
  })

  it('marks what an answer still lacks', () => {
    expect(gaps('It became [how much?] faster.')).toEqual([
      { text: 'It became ', gap: false },
      { text: '[how much?]', gap: true },
      { text: ' faster.', gap: false },
    ])
    expect(gaps('All here')).toEqual([{ text: 'All here', gap: false }])
  })

  it('shows the time as a clock', () => {
    expect([clock(-5), clock(48_900), clock(125_000)]).toEqual(['0:00', '0:48', '2:05'])
  })
})
