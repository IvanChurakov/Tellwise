// What the pre-start check concludes from readiness, key checks and levels. Only recognition
// can block the start: without it there is nothing to listen with.
import type { KeyCheck, Readiness, SecretName, SttProviderKind } from '../ipc'

export type CheckResult = KeyCheck | 'checking' | undefined
export type KeyState = 'ok' | 'checking' | 'unchecked' | 'no_key' | 'bad_key'
export type RecognitionState = KeyState | 'no_model'

function keyState(hasKey: boolean, check: CheckResult): KeyState {
  if (!hasKey) return 'no_key'
  if (!check || check === 'checking') return 'checking'
  if (check.status === 'ok') return 'ok'
  if (check.status === 'invalid') return 'bad_key'
  if (check.status === 'missing') return 'no_key'
  return 'unchecked' // No network: the key may still be fine.
}

/** The key the engine that listens now needs. */
export function engineKey(provider: SttProviderKind): SecretName | null {
  return { deepgram: 'deepgram', gemini: 'google', whisper: null }[provider] as SecretName | null
}

/** `check`: the result for that key. */
export function recognitionState(r: Readiness, check: CheckResult): RecognitionState {
  if (r.provider === 'whisper') return r.whisper_model_ready ? 'ok' : 'no_model'
  return keyState(r.provider === 'gemini' ? r.google_key : r.deepgram_key, check)
}

/** `check`: the result for the key of the model that answers now. */
export function answerState(r: Readiness, check: CheckResult): KeyState {
  return keyState(r.answer_key !== null, check)
}

export function canStart(recognition: RecognitionState): boolean {
  return recognition === 'ok' || recognition === 'checking' || recognition === 'unchecked'
}

/** Level (0–1) above which a channel counts as heard (the setup wizard uses the same). */
export const HEARD_LEVEL = 0.15

export function audioState(peak: number, error: string | null): 'error' | 'heard' | 'silent' {
  if (error) return 'error'
  return peak >= HEARD_LEVEL ? 'heard' : 'silent'
}
