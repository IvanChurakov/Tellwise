// Typed bridge to the Rust side. All names here mirror src-tauri/src/overlay.rs.
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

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
