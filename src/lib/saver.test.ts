import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Saver } from './saver.svelte'

describe('saving a form', () => {
  beforeEach(() => void vi.useFakeTimers())
  afterEach(() => void vi.useRealTimers())

  it('saves once after the last change and says so', async () => {
    const write = vi.fn(async () => {})
    const s = new Saver(write, () => {})
    expect(s.saved).toBe(true)
    s.changed()
    vi.advanceTimersByTime(1000)
    s.changed()
    expect(s.saved).toBe(false)
    await vi.advanceTimersByTimeAsync(1600)
    expect(write).toHaveBeenCalledTimes(1)
    expect(s.saved).toBe(true)
  })

  it('saves at once with the button, and not again', async () => {
    const write = vi.fn(async () => {})
    const s = new Saver(write, () => {})
    await s.flush()
    expect(write).not.toHaveBeenCalled()
    s.changed()
    await s.flush()
    await vi.advanceTimersByTimeAsync(5000)
    expect(write).toHaveBeenCalledTimes(1)
  })

  it('stays unsaved when saving fails', async () => {
    const errors: string[] = []
    const write = vi.fn().mockRejectedValueOnce('disk full').mockResolvedValue(undefined)
    const s = new Saver(write, (e) => errors.push(e))
    s.changed()
    await s.flush()
    expect([s.saved, errors]).toEqual([false, ['disk full']])
    await s.flush()
    expect(s.saved).toBe(true)
  })

  it('forgets what was deleted', async () => {
    const write = vi.fn(async () => {})
    const s = new Saver(write, () => {})
    s.changed()
    s.drop()
    await vi.advanceTimersByTimeAsync(5000)
    expect(write).not.toHaveBeenCalled()
  })
})
