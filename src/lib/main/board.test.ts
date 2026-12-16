import { describe, expect, it } from 'vitest'
import type { OrderCard, OrderGroup } from '../ipc'
import { dropIndex, moved, stepped, working } from './board'

const card = (id: string, state: OrderCard['state'] = 'ok'): OrderCard => ({ id, label: id, usd_per_hour: 1, free_tier: false, state, until_ms: null, effort: 'low', efforts: ['low', 'medium'] })
const group = (on: string[], off: string[]): OrderGroup => ({ id: 'live', on: on.map((x) => card(x)), off: off.map((x) => card(x)) })
const ids = (g: OrderGroup | null) => g && [g.on.map((c) => c.id).join(''), g.off.map((c) => c.id).join('')]

describe('models board', () => {
  it('moves a card within its zone and into the other one', () => {
    const g = group(['a', 'b', 'c'], ['x', 'y'])
    expect(ids(moved(g, 'a', { zone: 'on', index: 2 }))).toEqual(['bca', 'xy'])
    expect(ids(moved(g, 'c', { zone: 'on', index: 0 }))).toEqual(['cab', 'xy'])
    expect(ids(moved(g, 'b', { zone: 'off', index: 1 }))).toEqual(['ac', 'xby'])
    expect(ids(moved(g, 'y', { zone: 'on', index: 99 }))).toEqual(['abcy', 'x'])
  })

  it('refuses a move that changes nothing or leaves nobody to work', () => {
    const g = group(['a'], ['x'])
    expect(moved(g, 'a', { zone: 'on', index: 0 })).toBeNull()
    expect(moved(g, 'a', { zone: 'off', index: 0 })).toBeNull()
    expect(moved(g, 'gone', { zone: 'on', index: 0 })).toBeNull()
  })

  it('steps with the keyboard across the zones', () => {
    const g = group(['a', 'b'], ['x', 'y'])
    expect(ids(stepped(g, 'b', -1))).toEqual(['ba', 'xy'])
    expect(ids(stepped(g, 'a', 1))).toEqual(['ba', 'xy'])
    expect(ids(stepped(g, 'b', 1))).toEqual(['a', 'bxy'])
    expect(ids(stepped(g, 'x', -1))).toEqual(['abx', 'y'])
    expect(stepped(g, 'a', -1)).toBeNull()
    expect(stepped(g, 'y', 1)).toBeNull()
  })

  it('the first card that can work does', () => {
    expect(working({ id: 'live', on: [card('a', 'limit'), card('b', 'no_key'), card('c')], off: [card('d')] })).toBe('c')
    expect(working({ id: 'live', on: [card('a', 'no_key')], off: [] })).toBeNull()
  })

  it('drops before the card whose middle is below the pointer', () => {
    expect([dropIndex([10, 30, 50], 5), dropIndex([10, 30, 50], 31), dropIndex([10, 30, 50], 80), dropIndex([], 5)]).toEqual([0, 2, 3, 0])
  })
})
