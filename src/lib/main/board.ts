// Pure helpers for the "Models & voice" board: moving cards and finding who works now.
import type { OrderCard, OrderGroup } from '../ipc'

export type Zone = 'on' | 'off'
export interface Place {
  zone: Zone
  /** Among the cards of the zone, the moved one not counted. */
  index: number
}

/** The group with one card elsewhere; null if that is not allowed or changes nothing. */
export function moved(group: OrderGroup, id: string, to: Place): OrderGroup | null {
  const card = [...group.on, ...group.off].find((c) => c.id === id)
  if (!card) return null
  const without = (list: OrderCard[]) => list.filter((c) => c.id !== id)
  const next = { ...group, on: without(group.on), off: without(group.off) }
  const at = Math.max(0, Math.min(next[to.zone].length, to.index))
  next[to.zone] = [...next[to.zone].slice(0, at), card, ...next[to.zone].slice(at)]
  // Somebody has to do the work.
  if (!next.on.length) return null
  const same = (a: OrderCard[], b: OrderCard[]) => a.length === b.length && a.every((c, i) => c.id === b[i].id)
  return same(next.on, group.on) && same(next.off, group.off) ? null : next
}

/** One step up or down; past the end of a zone the card crosses into the other one. */
export function stepped(group: OrderGroup, id: string, delta: -1 | 1): OrderGroup | null {
  const zone: Zone = group.on.some((c) => c.id === id) ? 'on' : 'off'
  const index = group[zone].findIndex((c) => c.id === id) + delta
  if (zone === 'on' && index >= group.on.length) return moved(group, id, { zone: 'off', index: 0 })
  if (zone === 'off' && index < 0) return moved(group, id, { zone: 'on', index: group.on.length })
  if (index < 0 || index >= group[zone].length) return null
  return moved(group, id, { zone, index })
}

/** The card that does the work now: the first one that can. */
export function working(group: OrderGroup): string | null {
  return group.on.find((c) => c.state === 'ok')?.id ?? null
}

/** Where a card dropped at height `y` goes: before the first card whose middle is lower. */
export function dropIndex(middles: number[], y: number): number {
  const i = middles.findIndex((m) => y < m)
  return i < 0 ? middles.length : i
}
