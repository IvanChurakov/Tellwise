// Recording global hotkeys in the settings window.

export interface KeyLike {
  code: string
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
  metaKey: boolean
  /** Fallback when `code` is empty (synthetic input, some layouts). */
  key?: string
}

const MODIFIER_CODES = /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/
/** Lock keys switch their state as they are pressed, so they are never part of a hotkey. */
const LOCK_CODES = /^(CapsLock|NumLock|ScrollLock)$/

/** "Ctrl+Alt+H"-style accelerator for the global-hotkey parser, or null if not a usable combo. */
export function comboFromEvent(e: KeyLike): string | null {
  if (MODIFIER_CODES.test(e.code) || LOCK_CODES.test(e.code)) return null
  // A global hotkey without Ctrl/Alt/Super would swallow ordinary typing in every app.
  if (!e.ctrlKey && !e.altKey && !e.metaKey) return null
  const key = mainKey(e)
  if (!key) return null
  const parts: string[] = []
  if (e.ctrlKey) parts.push('Ctrl')
  if (e.altKey) parts.push('Alt')
  if (e.shiftKey) parts.push('Shift')
  if (e.metaKey) parts.push('Super')
  parts.push(key)
  return parts.join('+')
}

function mainKey(e: KeyLike): string | null {
  if (e.code) {
    if (e.code.startsWith('Key')) return e.code.slice(3)
    if (e.code.startsWith('Digit')) return e.code.slice(5)
    return e.code
  }
  const k = e.key ?? ''
  return /^[a-z0-9]$/i.test(k) ? k.toUpperCase() : null
}

const SYMBOLS: Record<string, string> = {
  Equal: '=',
  Minus: '-',
  BracketLeft: '[',
  BracketRight: ']',
  Backquote: '`',
  Backslash: '\\',
  Semicolon: ';',
  Quote: "'",
  Comma: ',',
  Period: '.',
  Slash: '/',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
}

/** Human-friendly label for an accelerator string. */
export function formatCombo(accel: string): string {
  if (!accel.trim()) return '—'
  return accel
    .split('+')
    .map((p) => SYMBOLS[p] ?? p)
    .join('+')
}
