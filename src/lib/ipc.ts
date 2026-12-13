// Typed bridge to the Rust side. Names mirror src-tauri/src/{overlay,session,secrets}.rs.
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

// ---- overlay -------------------------------------------------------------------------------

export interface OverlayState {
  opacity: number
  click_through: boolean
  capture_protection: boolean
}

export type HotkeyAction =
  | 'toggle_visibility'
  | 'answer_now'
  | 'screenshot'
  | 'screenshot_region'
  | 'stop_generation'
  | 'toggle_click_through'
  | 'opacity_up'
  | 'opacity_down'
  | 'next_preset'
  | 'prev_preset'
  | 'toggle_pause'
  | 'clear_session'

export const getOverlayState = () => invoke<OverlayState>('get_overlay_state')
export const takePendingWarnings = () => invoke<string[]>('take_pending_warnings')
export const setOpacity = (value: number) => invoke<void>('set_opacity', { value })
export const setClickThrough = (enabled: boolean) => invoke<void>('set_click_through', { enabled })
export const setCaptureProtection = (enabled: boolean) =>
  invoke<void>('set_capture_protection', { enabled })
export const hideOverlay = () => invoke<void>('hide_overlay')

export const onOverlayState = (cb: (s: OverlayState) => void): Promise<UnlistenFn> =>
  listen<OverlayState>('overlay://state', (e) => cb(e.payload))
export const onWarning = (cb: (message: string) => void): Promise<UnlistenFn> =>
  listen<string>('overlay://warning', (e) => cb(e.payload))
export const onHotkey = (cb: (action: HotkeyAction) => void): Promise<UnlistenFn> =>
  listen<HotkeyAction>('hotkey://action', (e) => cb(e.payload))

// ---- keys ----------------------------------------------------------------------------------

export type SecretName = 'anthropic' | 'deepgram'
export interface KeyStatus {
  anthropic: boolean
  deepgram: boolean
}
export const apiKeyStatus = () => invoke<KeyStatus>('api_key_status')
export const setApiKey = (name: SecretName, value: string) =>
  invoke<void>('set_api_key', { name, value })
export const deleteApiKey = (name: SecretName) => invoke<void>('delete_api_key', { name })

// ---- session / transcript ------------------------------------------------------------------

export type Speaker = 'me' | 'them'
export type ChannelStatus = 'off' | 'connecting' | 'live' | 'reconnecting' | 'error'
export type SttLanguage = 'uk' | 'en' | 'auto'

export interface SessionState {
  listening: boolean
  me: ChannelStatus
  them: ChannelStatus
}

export interface Segment {
  id: number
  speaker: Speaker
  final_text: string
  interim_text: string
  closed: boolean
}

export interface AudioDeviceInfo {
  id: string
  name: string
  is_default: boolean
}
export interface AudioDevices {
  inputs: AudioDeviceInfo[]
  outputs: AudioDeviceInfo[]
}
export type SttProviderKind = 'whisper' | 'deepgram'

export interface AudioConfig {
  mic_device: string | null
  output_device: string | null
  provider: SttProviderKind
  whisper_model: string
  language_me: SttLanguage
  language_them: SttLanguage
}

export interface WhisperModelInfo {
  id: string
  label: string
  size_bytes: number
  downloaded: boolean
}

export interface DownloadProgress {
  id: string
  received: number
  total: number
}

export const startListening = () => invoke<void>('start_listening')
export const stopListening = () => invoke<void>('stop_listening')
export const getSessionState = () => invoke<SessionState>('get_session_state')
export const getTranscript = () => invoke<Segment[]>('get_transcript')
export const clearTranscript = () => invoke<void>('clear_transcript')
export const listAudioDevices = () => invoke<AudioDevices>('list_audio_devices')
export const getAudioConfig = () => invoke<AudioConfig>('get_audio_config')
export const setAudioConfig = (config: AudioConfig) => invoke<void>('set_audio_config', { config })
export const listWhisperModels = () => invoke<WhisperModelInfo[]>('list_whisper_models')
export const downloadWhisperModel = (id: string) => invoke<void>('download_whisper_model', { id })
export const onModelDownload = (cb: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
  listen<DownloadProgress>('whisper://download', (e) => cb(e.payload))

export const onSessionState = (cb: (s: SessionState) => void): Promise<UnlistenFn> =>
  listen<SessionState>('session://state', (e) => cb(e.payload))
export const onTranscript = (cb: (s: Segment) => void): Promise<UnlistenFn> =>
  listen<Segment>('transcript://update', (e) => cb(e.payload))
export const onTranscriptCleared = (cb: () => void): Promise<UnlistenFn> =>
  listen<null>('transcript://cleared', () => cb())
export const onLevel = (cb: (speaker: Speaker, level: number) => void): Promise<UnlistenFn> =>
  listen<{ speaker: Speaker; level: number }>('audio://level', (e) =>
    cb(e.payload.speaker, e.payload.level),
  )
