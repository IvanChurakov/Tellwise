// Light/dark theme for every window: the setting is shared, the resolution happens per window.
import { getTheme, onTheme, type ThemeMode } from './ipc'

export type ResolvedTheme = 'light' | 'dark'

export function resolveTheme(mode: ThemeMode, systemDark: boolean): ResolvedTheme {
  if (mode === 'system') return systemDark ? 'dark' : 'light'
  return mode
}

/** Sets `data-theme` on <html> now (from Windows), then from the saved setting, and keeps it current. */
export function initTheme(): void {
  const media = window.matchMedia('(prefers-color-scheme: dark)')
  let mode: ThemeMode = 'system'
  const apply = () => {
    document.documentElement.dataset.theme = resolveTheme(mode, media.matches)
  }
  apply()
  media.addEventListener('change', apply)
  getTheme()
    .then((m) => {
      mode = m
      apply()
    })
    .catch(() => {})
  onTheme((m) => {
    mode = m
    apply()
  })
}
