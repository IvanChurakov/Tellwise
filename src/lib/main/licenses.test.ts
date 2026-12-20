import { describe, expect, it } from 'vitest'
import { filterComponents, parseNotices } from './licenses'
import shipped from '../../../THIRD-PARTY-NOTICES.txt?raw'

const R = '='.repeat(78)
const FILE = [
  'Tellwise: third-party notices\r\n\r\nheader text\r\n',
  `${R}\r\nzeta 1.0.0  [MIT OR Apache-2.0]\r\nalpha 0.2.0  [MIT]\r\n${R}\r\n\r\nMIT License\r\n\r\nCopyright (c) someone\r\n`,
  `${R}\r\nzeta 1.0.0  [MIT OR Apache-2.0]\r\n@fontsource/ibm-plex-sans 5.3.1 (npm)  [OFL-1.1]\r\n${R}\r\n\r\nApache License\r\nVersion 2.0\r\n`,
  `${R}\r\nNo tag here\r\n${R}\r\n\r\nSome text\r\n`,
].join('\r\n')

describe('parseNotices', () => {
  it('gives one entry per component with every text it is offered under', () => {
    const list = parseNotices(FILE)
    expect(list.map((c) => c.name)).toEqual(['alpha 0.2.0', '@fontsource/ibm-plex-sans 5.3.1 (npm)', 'No tag here', 'zeta 1.0.0'])
    const zeta = list.find((c) => c.name === 'zeta 1.0.0')!
    expect(zeta.license).toBe('MIT OR Apache-2.0')
    expect(zeta.texts).toEqual(['MIT License\n\nCopyright (c) someone', 'Apache License\nVersion 2.0'])
    expect(list.find((c) => c.name === 'No tag here')!.license).toBe('')
  })

  it('reads nothing from a file without blocks', () => {
    expect(parseNotices('just a header')).toEqual([])
  })
})

describe('filterComponents', () => {
  it('matches part of the name, ignoring case and spaces around', () => {
    const list = parseNotices(FILE)
    expect(filterComponents(list, '  ZET ').map((c) => c.name)).toEqual(['zeta 1.0.0'])
    expect(filterComponents(list, '')).toHaveLength(4)
  })
})

describe('the shipped notices file', () => {
  it('parses into the components the generator counted', () => {
    const file = shipped
    const counted = /(\d+) Rust crates, (\d+) web packages and (\d+) other components/.exec(file)!
    const list = parseNotices(file)
    expect(list).toHaveLength(counted.slice(1).reduce((n, x) => n + Number(x), 0))
    expect(list.every((c) => c.texts.length > 0 && c.texts.every((t) => t.length > 20))).toBe(true)
  })
})
