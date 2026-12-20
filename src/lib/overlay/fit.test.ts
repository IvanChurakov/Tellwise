import { describe, expect, it } from 'vitest'
import { fitCount } from './fit'

describe('rewrite chips in a narrow overlay', () => {
  const chips = [60, 80, 60, 50, 70] // widths; 4 px between them

  it('shows them all when they fit', () => {
    expect(fitCount(chips, 4, 336, 40)).toBe(5)
    expect(fitCount(chips, 4, 500, 40)).toBe(5)
  })

  it('keeps room for "More" when some do not fit', () => {
    // 60+4+80+4+60 = 208, then 4+40 for "More" = 252
    expect(fitCount(chips, 4, 260, 40)).toBe(3)
    expect(fitCount(chips, 4, 251, 40)).toBe(2)
  })

  it('never shows half a chip', () => {
    expect(fitCount(chips, 4, 335, 40)).toBe(4)
  })

  it('hides all but "More" when even one does not fit', () => {
    expect(fitCount(chips, 4, 90, 40)).toBe(0)
  })

  it('shows everything until it has been measured', () => {
    expect(fitCount(chips, 4, 0, 40)).toBe(5)
    expect(fitCount([], 4, 100, 40)).toBe(0)
  })
})
