import { describe, expect, it } from 'vitest'
import { badgeFor, leadOf, needsOf } from './home'

describe('one green button on Home', () => {
  it('goes to the most urgent thing', () => {
    expect(leadOf({ call: true, setup: true, reminder: true, ended: true })).toBe('call')
    expect(leadOf({ call: false, setup: true, reminder: true, ended: true })).toBe('setup')
    expect(leadOf({ call: false, setup: false, reminder: true, ended: true })).toBe('reminder')
    expect(leadOf({ call: false, setup: false, reminder: false, ended: true })).toBe('ended')
    expect(leadOf({ call: false, setup: false, reminder: false, ended: false })).toBe('quick')
  })
})

describe('what Home asks for before a call can start', () => {
  const ok = { provider: 'deepgram' as const, listen_ready: true, answer_model: 'Claude Sonnet 5.5' }
  const both = { mic: true, call: true }

  it('asks for nothing when all is set', () => {
    expect(needsOf(ok, both)).toEqual([])
    expect(needsOf(ok, null)).toEqual([])
  })

  it('names what recognition lacks for the chosen engine, first', () => {
    expect(needsOf({ ...ok, listen_ready: false }, both)).toEqual(['stt_deepgram'])
    expect(needsOf({ ...ok, provider: 'gemini', listen_ready: false }, both)).toEqual(['stt_google'])
    expect(needsOf({ ...ok, provider: 'whisper', listen_ready: false }, both)).toEqual(['stt_whisper'])
  })

  it('lists devices and the answer key after it', () => {
    expect(needsOf({ ...ok, listen_ready: false, answer_model: null }, { mic: false, call: false })).toEqual([
      'stt_deepgram',
      'mic',
      'call_audio',
      'answers',
    ])
    expect(needsOf({ ...ok, answer_model: null }, both)).toEqual(['answers'])
  })
})

describe('badge on a card row', () => {
  const at = '2026-12-20T15:00'
  const t = (hhmm: string) => new Date(`2026-12-20T${hhmm}`)

  it('marks the card whose call runs', () => {
    expect(badgeFor(at, t('09:00'), true)).toEqual({ kind: 'live' })
    expect(badgeFor(null, t('09:00'), true)).toEqual({ kind: 'live' })
  })

  it('counts down the last 15 minutes', () => {
    expect(badgeFor(at, t('14:50'), false)).toEqual({ kind: 'soon', mins: 10 })
    expect(badgeFor(at, t('14:45'), false)).toEqual({ kind: 'soon', mins: 15 })
    expect(badgeFor(at, t('14:59:30'), false)).toEqual({ kind: 'soon', mins: 1 })
    expect(badgeFor(at, t('14:44'), false)).toBeNull()
  })

  it('says "now" until an hour after the start', () => {
    expect(badgeFor(at, t('15:00'), false)).toEqual({ kind: 'now' })
    expect(badgeFor(at, t('16:00'), false)).toEqual({ kind: 'now' })
    expect(badgeFor(at, t('16:01'), false)).toBeNull()
  })

  it('has nothing to say without a time', () => {
    expect(badgeFor(null, t('15:00'), false)).toBeNull()
    expect(badgeFor('не дата', t('15:00'), false)).toBeNull()
  })
})
