import { mount } from 'svelte'
import './app.css'
import App from './App.svelte'
import Region from './lib/region/Region.svelte'

// The region-selection window loads the same bundle with ?view=region.
const view = new URLSearchParams(window.location.search).get('view')
const app = mount(view === 'region' ? Region : App, {
  target: document.getElementById('app')!,
})

export default app
