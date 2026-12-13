import { mount } from 'svelte'
import './app.css'
import App from './App.svelte'
import Region from './lib/region/Region.svelte'
import Settings from './lib/settings/Settings.svelte'

// The region-selection window loads the same bundle with ?view=region.
const view = new URLSearchParams(window.location.search).get('view')
const app = mount(view === 'region' ? Region : view === 'settings' ? Settings : App, {
  target: document.getElementById('app')!,
})

export default app
