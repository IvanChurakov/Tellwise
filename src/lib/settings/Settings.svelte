<script lang="ts">
  import { onMount } from 'svelte'
  import {
    getAppFlags,
    getOverlayState,
    getPresets,
    onOverlayState,
    onPresets,
    onWarning,
    quitApp,
    setSaveHistory,
    setShowTray,
    type AppFlags,
    type OverlayState,
    type PresetsSnapshot,
  } from '../ipc'
  import QuickMenu from '../overlay/QuickMenu.svelte'
  import PresetEditor from '../overlay/PresetEditor.svelte'
  import HotkeyEditor from './HotkeyEditor.svelte'

  type Tab = 'general' | 'presets' | 'hotkeys'
  let tab = $state<Tab>('general')
  let overlay = $state<OverlayState | null>(null)
  let presets = $state<PresetsSnapshot | null>(null)
  let flags = $state<AppFlags | null>(null)
  let toasts = $state<{ id: number; text: string }[]>([])
  let nextId = 0

  function toast(text: string) {
    const id = nextId++
    toasts.push({ id, text })
    setTimeout(() => (toasts = toasts.filter((t) => t.id !== id)), 6000)
  }

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      toast(String(e))
    }
  }

  onMount(() => {
    document.documentElement.classList.add('settings-view')
    const unlisten = [onOverlayState((s) => (overlay = s)), onPresets((p) => (presets = p)), onWarning(toast)]
    Promise.all([getOverlayState(), getPresets(), getAppFlags()])
      .then(([o, p, f]) => {
        overlay = o
        presets = p
        flags = f
      })
      .catch((e) => toast(String(e)))
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

<div class="settings">
  <nav>
    <h1>Interview Helper</h1>
    <button class:active={tab === 'general'} onclick={() => (tab = 'general')}>Загальні</button>
    <button class:active={tab === 'presets'} onclick={() => (tab = 'presets')}>Пресети</button>
    <button class:active={tab === 'hotkeys'} onclick={() => (tab = 'hotkeys')}>Гарячі клавіші</button>
    <span class="spacer"></span>
    <button class="quit" onclick={() => run(quitApp)}>Вийти з програми</button>
  </nav>

  <main>
    {#each toasts as t (t.id)}<div class="toast">{t.text}</div>{/each}

    {#if tab === 'general'}
      {#if overlay}
        <QuickMenu {overlay} onError={toast} page />
      {/if}
      {#if flags}
        <section>
          <h3>Програма</h3>
          <label class="row">
            <input
              type="checkbox"
              checked={flags.show_tray}
              onchange={(e) => {
                const on = e.currentTarget.checked
                run(async () => {
                  await setShowTray(on)
                  flags!.show_tray = on
                })
              }} />
            <span>Іконка в треї (показати/сховати, налаштування, вихід)</span>
          </label>
          <label class="row">
            <input
              type="checkbox"
              checked={flags.save_history}
              onchange={(e) => {
                const on = e.currentTarget.checked
                run(async () => {
                  await setSaveHistory(on)
                  flags!.save_history = on
                })
              }} />
            <span>Зберігати історію сесій (транскрипт і відповіді, без звуку й скріншотів)</span>
          </label>
          {#if flags.save_history}<p class="hint">Файли: {flags.history_dir}</p>{/if}
        </section>
      {/if}
    {:else if tab === 'presets'}
      {#if presets}
        <PresetEditor snapshot={presets} onClose={() => (tab = 'general')} onError={toast} page />
      {/if}
    {:else}
      <HotkeyEditor onError={toast} />
    {/if}
  </main>
</div>

<style>
  :global(html.settings-view),
  :global(html.settings-view body) {
    background: var(--panel-solid);
    overflow: auto;
  }
  .settings {
    display: grid;
    grid-template-columns: 180px 1fr;
    min-height: 100vh;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 16px 10px;
    border-right: 1px solid var(--border);
  }
  h1 {
    margin: 0 6px 12px;
    font-size: 13px;
    color: var(--muted);
  }
  nav button {
    padding: 7px 10px;
    border: none;
    border-radius: 6px;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  nav button:hover {
    background: var(--hover);
  }
  nav button.active {
    background: rgba(110, 168, 254, 0.16);
  }
  nav .quit {
    color: var(--warn);
  }
  .spacer {
    flex: 1;
  }
  main {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 640px;
    padding: 18px 22px 28px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }
  h3 {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 11px;
    word-break: break-all;
  }
  .toast {
    padding: 6px 10px;
    border-radius: 6px;
    background: var(--warn-bg);
    color: var(--warn);
    font-size: 12px;
  }
</style>
