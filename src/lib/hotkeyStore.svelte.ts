// Current global hotkeys, kept in sync across windows, so hints never show stale combos.
import { formatCombo } from './hotkeys'
import { getHotkeys, onHotkeysChanged, type HotkeyMap } from './ipc'

let map = $state<HotkeyMap | null>(null)

export type HotkeyAction = keyof HotkeyMap

/** Display form of an action's combo, or '' when it is unbound or not loaded yet. */
export function hk(action: HotkeyAction): string {
  const accel = map?.[action] ?? ''
  return accel.trim() ? formatCombo(accel) : ''
}

/** "Label (Ctrl+Alt+X)", or just the label when the action has no hotkey. */
export function withKey(label: string, action: HotkeyAction): string {
  const key = hk(action)
  return key ? `${label} (${key})` : label
}

export function initHotkeyStore(): void {
  getHotkeys()
    .then((m) => (map = m))
    .catch(() => {})
  onHotkeysChanged((m) => (map = m))
}
