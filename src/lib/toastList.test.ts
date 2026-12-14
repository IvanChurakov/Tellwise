import { describe, expect, it } from 'vitest'
import { addToast, type ToastItem } from './toastList'

describe('addToast', () => {
  it('appends a new message with count 1', () => {
    const list = addToast([], 'boom', undefined, 1)
    expect(list).toEqual([{ id: 1, text: 'boom', action: undefined, count: 1 }])
  })

  it('merges a repeated message instead of stacking copies', () => {
    let list: ToastItem[] = addToast([], 'boom', undefined, 1)
    list = addToast(list, 'boom', undefined, 2)
    list = addToast(list, 'boom', undefined, 3)
    expect(list).toHaveLength(1)
    expect(list[0].count).toBe(3)
  })

  it('keeps at most three, dropping the oldest', () => {
    let list: ToastItem[] = []
    for (const [i, text] of ['a', 'b', 'c', 'd'].entries()) list = addToast(list, text, undefined, i + 1)
    expect(list.map((t) => t.text)).toEqual(['b', 'c', 'd'])
  })

  it('keeps the action offered with the message', () => {
    const list = addToast([], 'no key', 'setup', 7)
    expect(list[0].action).toBe('setup')
  })
})
