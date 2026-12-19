import { describe, expect, it } from 'vitest'
import { format, placeholders } from './format'

const catalogs = import.meta.glob<Record<string, string>>('../../locales/*.json', { eager: true, import: 'default' })
const byCode = Object.fromEntries(
  Object.entries(catalogs).map(([path, cat]) => [path.match(/([\w-]+)\.json$/)![1], cat]),
)

describe('format', () => {
  it('fills named parameters and keeps unknown ones', () => {
    expect(format('{a} and {b}', { a: 1, b: 'two' })).toBe('1 and two')
    expect(format('{a} {missing}', { a: 'x' })).toBe('x {missing}')
    expect(format('no params')).toBe('no params')
  })
})

describe('catalogs', () => {
  it('bundles Ukrainian, English, Norwegian and Italian', () => {
    expect(Object.keys(byCode).sort()).toEqual(['en', 'it', 'no', 'uk'])
  })

  it('every language has every Ukrainian key with the same parameters', () => {
    const base = byCode.uk
    for (const [code, cat] of Object.entries(byCode)) {
      expect(Object.keys(cat).sort(), code).toEqual(Object.keys(base).sort())
      for (const key of Object.keys(base)) {
        expect(placeholders(cat[key]), `${code}: ${key}`).toEqual(placeholders(base[key]))
      }
    }
  })
})
