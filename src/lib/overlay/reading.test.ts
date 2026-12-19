import { describe, expect, it } from 'vitest'
import type { Segment } from '../ipc'
import { bodyOf, pace, parseTheses, said, sentences, stem, thesisAt, wordify, words } from './reading'

const stems = (text: string) => words(text).map(stem)

describe('key phrases', () => {
  it('splits the first line off the answer', () => {
    expect(parseTheses('>> Kafka | ризик втрат | прототип\n\nТорік ми…')).toEqual({
      theses: ['Kafka', 'ризик втрат', 'прототип'],
      body: 'Торік ми…',
      pending: false,
    })
  })
  it('waits for the line while it streams', () => {
    expect(parseTheses('>')).toEqual({ theses: [], body: '', pending: true })
    expect(parseTheses('>> Kafka | ри')).toEqual({ theses: ['Kafka', 'ри'], body: '', pending: true })
  })
  it('leaves an ordinary answer and a quote alone', () => {
    expect(parseTheses('Торік ми…').body).toBe('Торік ми…')
    expect(bodyOf('> цитата')).toBe('> цитата')
  })
})

describe('following the voice', () => {
  const answer = stems('Торік ми переводили платежі на Kafka, і я не погодився з планом вимкнути стару чергу одразу.')

  it('moves on with the words said, in other forms too', () => {
    expect(said(answer, stems('торік ми переводили платежі'))).toBe(4)
    expect(said(answer, stems('торік ми переводили платіжки на кафку'))).toBe(4)
    expect(said(answer, stems('я не погоджувався'))).toBe(10)
  })
  it('skips a retold part but never jumps far or back', () => {
    expect(said(answer, stems('торік … стару чергу'))).toBe(15)
    expect(said(answer, stems('одразу'))).toBe(0)
    expect(said(answer, stems('платежі торік'))).toBe(4)
  })
  it('ignores short common words', () => {
    expect(said(answer, stems('і я'))).toBe(0)
  })
})

describe('current key phrase', () => {
  const text = 'Ми перейшли на Kafka. Ризик був у втраті подій. Тому зробили прототип за два дні.'
  const answer = stems(text)
  const theses = ['перехід на Kafka', 'ризик втрат', 'прототип за 2 дні']
  it('follows the place in the text', () => {
    expect(thesisAt(theses, answer, 0)).toBe(-1)
    expect(thesisAt(theses, answer, 4)).toBe(0)
    expect(thesisAt(theses, answer, 6)).toBe(1)
    expect(thesisAt(theses, answer, 12)).toBe(2)
  })
  it('switches as the phrase\'s sentence begins', () => {
    const starts = sentences(words(text)).map((s) => s[0])
    expect(starts).toEqual([0, 4, 9])
    expect(thesisAt(theses, answer, 10, starts)).toBe(2)
    expect(thesisAt(theses, answer, 10)).toBe(1)
    expect(thesisAt(theses, answer, 8, starts)).toBe(1)
  })
})

describe('sentences and words', () => {
  it('ends sentences at their punctuation', () => {
    expect(sentences(words('Раз два. Три? Чотири «п’ять»… шість'))).toEqual([[0, 1], [2], [3, 4], [5]])
  })
  it('numbers words outside code only', () => {
    const r = wordify('<p>Hi <b>there</b> &amp; you</p><pre><code>let x</code></pre>', 3)
    expect(r.words).toEqual(['Hi', 'there', '&', 'you'])
    expect(r.html).toContain('<span class="w" data-w="3">Hi</span>')
    expect(r.html).toContain('<span class="w" data-w="6">you</span>')
    expect(r.html).toContain('<code>let x</code>')
  })
})

describe('pace', () => {
  const seg = (id: number, speaker: 'me' | 'them', text: string, at: number): Segment => ({
    id,
    speaker,
    final_text: text,
    interim_text: '',
    closed: true,
    at_ms: at,
  })
  it('counts from the first own words after the interviewer', () => {
    const s = [seg(1, 'them', 'Розкажіть', 0), seg(2, 'me', 'ну отже', 5_000), seg(3, 'me', 'далі', 130_000)]
    const p = pace(s, new Map([[2, 4_000]]), 131_000)
    expect(p).toEqual({ ms: 127_000, text: 'ну отже далі' })
  })
  it('ends when the interviewer speaks or the user stops', () => {
    expect(pace([seg(1, 'me', 'так', 0), seg(2, 'them', 'Добре', 1_000)], new Map(), 2_000)).toBeNull()
    expect(pace([seg(1, 'me', 'так', 0)], new Map(), 20_000)).toBeNull()
  })
})
