export interface ToastItem {
  id: number
  text: string
  /** A fix the toast offers, "setup" (opens the keys) or "undo" (brings a cleared conversation back). */
  action?: string
  /** How many times this message arrived. */
  count: number
  /** Info toasts are neutral and close by themselves. */
  info?: boolean
}

export const MAX_TOASTS = 3

/** New list with `text` added: a repeat bumps the existing toast; at most MAX_TOASTS stay. */
export function addToast(list: ToastItem[], text: string, action: string | undefined, id: number): ToastItem[] {
  if (list.some((t) => t.text === text)) {
    return list.map((t) => (t.text === text ? { ...t, count: t.count + 1, action: action ?? t.action } : t))
  }
  return [...list, { id, text, action, count: 1 }].slice(-MAX_TOASTS)
}
