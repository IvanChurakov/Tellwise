import { describe, expect, it } from 'vitest'
import type { Readiness } from '../ipc'
import { answerState, audioState, canStart, engineKey, recognitionState } from './preflight'

const ready = (patch: Partial<Readiness> = {}): Readiness => ({
  provider: 'deepgram', deepgram_key: true, google_key: false, anthropic_key: true, whisper_model_ready: false, listen_ready: true,
  answer_model: 'Claude Sonnet 5.5', answer_key: 'anthropic', prep_ready: true, ...patch,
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

  it('reports the key of the model that answers separately', () => {
    expect(answerState(ready({ answer_model: null, answer_key: null }), undefined)).toBe('no_key')
    expect(answerState(ready(), { status: 'invalid' })).toBe('bad_key')
    expect(answerState(ready(), undefined)).toBe('checking')
  })

  it('looks at the key of the engine that listens', () => {
    expect([engineKey('deepgram'), engineKey('gemini'), engineKey('whisper')]).toEqual(['deepgram', 'google', null])
    expect(recognitionState(ready({ provider: 'gemini' }), undefined)).toBe('no_key')
    expect(recognitionState(ready({ provider: 'gemini', google_key: true }), { status: 'ok' })).toBe('ok')
  })

  it('audio is heard once the level rose, and an error wins', () => {
    expect(audioState(0.01, null)).toBe('silent')
    expect(audioState(0.3, null)).toBe('heard')
    expect(audioState(0.3, 'no device')).toBe('error')
  })
})
