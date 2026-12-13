<script lang="ts">
  import { onMount } from 'svelte'
  import { comboFromEvent, formatCombo } from '../hotkeys'
  import { defaultHotkeys, getHotkeys, setHotkeys, suspendHotkeys, type HotkeyMap } from '../ipc'

  let { onError }: { onError: (msg: string) => void } = $props()

  const actions: { key: keyof HotkeyMap; label: string }[] = [
    { key: 'toggle_visibility', label: 'Показати / сховати оверлей' },
    { key: 'answer_now', label: 'Відповісти зараз' },
    { key: 'stop_generation', label: 'Зупинити відповідь' },
    { key: 'screenshot', label: 'Скріншот (режим за замовчуванням)' },
    { key: 'screenshot_region', label: 'Скріншот області' },
    { key: 'toggle_pause', label: 'Слухати / пауза' },
    { key: 'clear_session', label: 'Очистити сесію' },
    { key: 'toggle_click_through', label: 'Click-through' },
    { key: 'opacity_up', label: 'Прозорість +' },
    { key: 'opacity_down', label: 'Прозорість −' },
    { key: 'next_preset', label: 'Наступний пресет' },
    { key: 'prev_preset', label: 'Попередній пресет' },
  ]

  let map = $state<HotkeyMap | null>(null)
  let recording = $state<keyof HotkeyMap | null>(null)
  let warnings = $state<string[]>([])
  let saved = $state(false)

  async function run<T>(action: () => Promise<T>): Promise<T | undefined> {
    try {
      return await action()
    } catch (e) {
      onError(String(e))
    }
  }

  // Global hotkeys are off while recording, so a combination already in use reaches this window.
  async function startRecording(key: keyof HotkeyMap) {
    if (!recording) await run(() => suspendHotkeys(true))
    recording = key
  }

  async function stopRecording() {
    recording = null
    const w = await run(() => suspendHotkeys(false))
    if (w?.length) warnings = w
  }

  async function apply(next: HotkeyMap) {
    map = next
    const w = await run(() => setHotkeys($state.snapshot(next)))
    warnings = w ?? []
    saved = true
    setTimeout(() => (saved = false), 1500)
  }

  function onKey(e: KeyboardEvent) {
    if (!recording || !map) return
    e.preventDefault()
    e.stopPropagation()
    if (e.code === 'Escape' || e.key === 'Escape') {
      stopRecording()
      return
    }
    const combo = comboFromEvent(e)
    if (!combo) return // waiting for a non-modifier key
    const key = recording
    recording = null
    // set_hotkeys re-registers everything, which also ends the suspension.
    apply({ ...map, [key]: combo })
  }

  onMount(() => {
    run(getHotkeys).then((m) => m && (map = m))
    window.addEventListener('keydown', onKey, true)
    return () => {
      window.removeEventListener('keydown', onKey, true)
      if (recording) suspendHotkeys(false)
    }
  })
</script>

<section>
  <div class="head">
    <h3>Гарячі клавіші</h3>
    <span class="spacer"></span>
    {#if saved}<span class="ok">збережено ✓</span>{/if}
    <button class="link" onclick={() => run(defaultHotkeys).then((d) => d && apply(d))}>Стандартні</button>
  </div>
  {#if map}
    <div class="list">
      {#each actions as a (a.key)}
        <span class="label">{a.label}</span>
        <button class="combo" class:recording={recording === a.key} onclick={() => startRecording(a.key)}>
          {recording === a.key ? 'Натисніть комбінацію… (Esc — скасувати)' : formatCombo(map[a.key])}
        </button>
        <button
          class="clear"
          title="Вимкнути"
          disabled={!map[a.key]}
          onclick={() => map && apply({ ...map, [a.key]: '' })}>✕</button>
      {/each}
    </div>
    <p class="hint">Комбінація має містити Ctrl, Alt або Win. Клавіші діють у всіх програмах.</p>
    {#each warnings as w (w)}<p class="warn">{w}</p>{/each}
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  h3 {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .spacer {
    flex: 1;
  }
  .list {
    display: grid;
    grid-template-columns: 1fr 230px auto;
    gap: 6px 8px;
    align-items: center;
  }
  .label {
    color: var(--text);
  }
  button {
    padding: 4px 8px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .combo {
    text-align: left;
    font-family: 'Cascadia Code', Consolas, monospace;
  }
  .combo.recording {
    border-color: var(--accent);
    color: var(--accent);
    font-family: inherit;
  }
  .clear:disabled {
    opacity: 0.4;
  }
  .link {
    border: none;
    background: none;
    color: var(--muted);
    text-decoration: underline;
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 11px;
  }
  .warn {
    margin: 0;
    color: var(--warn);
  }
  .ok {
    color: var(--them);
  }
</style>
