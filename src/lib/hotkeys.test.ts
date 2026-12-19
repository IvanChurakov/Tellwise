import { describe, expect, it } from 'vitest'
import { comboFromEvent, formatCombo } from './hotkeys'

const ev = (code: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) => ({
  code,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
})

describe('comboFromEvent', () => {
  it('records letters and digits with modifiers in a fixed order', () => {
    expect(comboFromEvent(ev('KeyH', { altKey: true, ctrlKey: true }))).toBe('Ctrl+Alt+H')
    expect(comboFromEvent(ev('Digit5', { ctrlKey: true, shiftKey: true }))).toBe('Ctrl+Shift+5')
    expect(comboFromEvent(ev('KeyQ', { metaKey: true, altKey: true }))).toBe('Alt+Super+Q')
  })

  it('keeps code names for other keys (the parser accepts them)', () => {
    expect(comboFromEvent(ev('Equal', { ctrlKey: true, altKey: true }))).toBe('Ctrl+Alt+Equal')
    expect(comboFromEvent(ev('BracketLeft', { ctrlKey: true, altKey: true }))).toBe('Ctrl+Alt+BracketLeft')
    expect(comboFromEvent(ev('F9', { altKey: true }))).toBe('Alt+F9')
    expect(comboFromEvent(ev('ArrowUp', { ctrlKey: true }))).toBe('Ctrl+ArrowUp')
  })

  it('never records a lock key', () => {
    for (const code of ['CapsLock', 'NumLock', 'ScrollLock']) expect(comboFromEvent(ev(code, { ctrlKey: true, altKey: true }))).toBeNull()
  })

  it('ignores lone modifier presses', () => {
    expect(comboFromEvent(ev('ControlLeft', { ctrlKey: true }))).toBeNull()
    expect(comboFromEvent(ev('AltRight', { altKey: true }))).toBeNull()
  })

  it('falls back to the key name when the event has no code', () => {
    const e = { ...ev('', { ctrlKey: true, altKey: true }), key: 'j' }
    expect(comboFromEvent(e)).toBe('Ctrl+Alt+J')
    expect(comboFromEvent({ ...ev('', { ctrlKey: true, altKey: true }), key: '7' })).toBe('Ctrl+Alt+7')
  })

  it('never produces a combo without a main key', () => {
    expect(comboFromEvent({ ...ev('', { ctrlKey: true }), key: 'Control' })).toBeNull()
    expect(comboFromEvent({ ...ev('', { ctrlKey: true }), key: '' })).toBeNull()
    expect(comboFromEvent(ev('', { ctrlKey: true }))).toBeNull()
  })

  it('requires Ctrl, Alt or Super so plain typing is never swallowed globally', () => {
    expect(comboFromEvent(ev('KeyA'))).toBeNull()
    expect(comboFromEvent(ev('KeyA', { shiftKey: true }))).toBeNull()
  })
})

describe('formatCombo', () => {
  it('shows symbols for code names', () => {
    expect(formatCombo('Ctrl+Alt+Equal')).toBe('Ctrl+Alt+=')
    expect(formatCombo('Ctrl+Alt+BracketRight')).toBe('Ctrl+Alt+]')
    expect(formatCombo('Ctrl+Alt+-')).toBe('Ctrl+Alt+-')
    expect(formatCombo('')).toBe('—')
  })
})
