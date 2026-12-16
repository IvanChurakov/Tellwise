import { describe, expect, it } from 'vitest'
import { duration, readingMs, stillReading } from './pace'

describe('time in the overlay', () => {
  it('shows how long the conversation lasts', () => {
    expect([0, 7_900, 65_000, 3_907_000, -5].map(duration)).toEqual(['0:00', '0:07', '1:05', '1:05:07', '0:00'])
  })

  it('a new answer waits while the one on screen is being read aloud', () => {
    const answer = 'слово '.repeat(46) // 20 seconds
    expect(readingMs(answer)).toBe(20_000)
    expect([stillReading(answer, 12_000), stillReading(answer, 21_000)]).toEqual([true, false])
    expect(readingMs('Так.')).toBe(5_000)
    expect(readingMs('слово '.repeat(900))).toBe(45_000)
  })

  it('an empty answer holds nothing back', () => {
    expect(stillReading('  ', 0)).toBe(false)
  })
})
