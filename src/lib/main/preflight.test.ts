import { describe, expect, it } from 'vitest'
import type { Readiness } from '../ipc'
import { audioState, canStart, claudeState, recognitionState } from './preflight'

const ready = (patch: Partial<Readiness> = {}): Readiness => ({
  provider: 'deepgram', deepgram_key: true, anthropic_key: true, whisper_model_ready: false, listen_ready: true, ...patch,
})

describe('pre-start check', () => {
  it('blocks the start only when speech cannot be recognised', () => {
    expect(recognitionState(ready({ deepgram_key: false }), undefined)).toBe('no_key')
    expect(recognitionState(ready(), { status: 'invalid' })).toBe('bad_key')
    expect(recognitionState(ready({ provider: 'whisper' }), undefined)).toBe('no_model')
    for (const bad of ['no_key', 'bad_key', 'no_model'] as const) expect(canStart(bad)).toBe(false)
  })

  it('lets the start through while a key is being checked or the network is down', () => {
    expect(recognitionState(ready(), 'checking')).toBe('checking')
    expect(recognitionState(ready(), { status: 'error', message: 'offline' })).toBe('unchecked')
    expect(recognitionState(ready(), { status: 'ok' })).toBe('ok')
    expect(recognitionState(ready({ provider: 'whisper', whisper_model_ready: true }), undefined)).toBe('ok')
    for (const fine of ['checking', 'unchecked', 'ok'] as const) expect(canStart(fine)).toBe(true)
  })

  it('reports the Anthropic key separately', () => {
    expect(claudeState(ready({ anthropic_key: false }), undefined)).toBe('no_key')
    expect(claudeState(ready(), { status: 'invalid' })).toBe('bad_key')
    expect(claudeState(ready(), undefined)).toBe('checking')
  })

  it('audio is heard once the level rose, and an error wins', () => {
    expect(audioState(0.01, null)).toBe('silent')
    expect(audioState(0.3, null)).toBe('heard')
    expect(audioState(0.3, 'no device')).toBe('error')
  })
})
