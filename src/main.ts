import { mount } from 'svelte'
// Fonts ship with the app (no network): IBM Plex Sans 400/500/600 and Plex Mono 400.
import '@fontsource/ibm-plex-sans/400.css'
import '@fontsource/ibm-plex-sans/500.css'
import '@fontsource/ibm-plex-sans/600.css'
import '@fontsource/ibm-plex-mono/400.css'
import './app.css'
import { initTheme } from './lib/theme'
import { initI18n } from './lib/i18n/index.svelte'
import { initHotkeyStore } from './lib/hotkeyStore.svelte'
import App from './App.svelte'
import Region from './lib/region/Region.svelte'
import Settings from './lib/settings/Settings.svelte'
import Onboarding from './lib/onboarding/Onboarding.svelte'

async function start() {
  // Design preview in a plain browser (dev server only): sample data instead of the native app.
  if (import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)) await import('./dev/mockTauri')
  initTheme()
  await initI18n()
  initHotkeyStore()
  // The region-selection and settings windows load the same bundle with ?view=region / ?view=settings.
  const view = new URLSearchParams(window.location.search).get('view')
  if (view) document.documentElement.classList.add(`${view}-view`)
  const root = view === 'region' ? Region : view === 'settings' ? Settings : view === 'onboarding' ? Onboarding : App
  mount(root, {
    target: document.getElementById('app')!,
  })
}

start()
