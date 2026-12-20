<script lang="ts">
  import { t, type MsgKey } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { onMount } from 'svelte'
  import { comboFromEvent, formatCombo } from '../hotkeys'
  import { defaultHotkeys, getHotkeys, hotkeyClashes, setHotkeys, suspendHotkeys, type HotkeyClash, type HotkeyMap } from '../ipc'

  let { onError, page = false }: { onError: (msg: string) => void; /** The page has its own title. */ page?: boolean } = $props()

  const actions: (keyof HotkeyMap)[] = [
    'toggle_visibility',
    'open_main',
    'finish_call',
    'answer_now',
    'stop_generation',
    'prev_answer',
    'next_answer',
    'scroll_down',
    'scroll_up',
    'camera_line',
    'toggle_sheet',
    'text_bigger',
    'text_smaller',
    'move_left',
    'move_right',
    'move_up',
    'move_down',
    'snap_corner',
    'screenshot',
    'screenshot_region',
    'toggle_pause',
    'clear_session',
    'toggle_click_through',
    'opacity_up',
    'opacity_down',
    'next_preset',
    'prev_preset',
  ]

  let map = $state<HotkeyMap | null>(null)
  let recording = $state<keyof HotkeyMap | null>(null)
  let warnings = $state<string[]>([])
  let saved = $state(false)
  let clashes = $state<HotkeyClash[]>([])

  // What each binding types on the user's keyboard layouts (Ctrl+Alt is AltGr there).
  $effect(() => {
    const now = map
    if (!now) return
    hotkeyClashes($state.snapshot(now))
      .then((c) => (clashes = c))
      .catch(() => (clashes = []))
  })
  const clashOf = (a: keyof HotkeyMap) => clashes.find((c) => c.action === a)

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
    {#if !page}<h3>{t('hotkeys.title')}</h3>{/if}
    <span class="spacer"></span>
    {#if saved}<span class="ok">{t('common.saved')}</span>{/if}
    <button class="link" onclick={() => run(defaultHotkeys).then((d) => d && apply(d))}>{t('common.defaults')}</button>
  </div>
  {#if map}
    <div class="list">
      {#each actions as a (a)}
        <span class="label">{t(`action.${a}` as MsgKey)}</span>
        <button class="combo" class:recording={recording === a} class:warned={!!clashOf(a)} onclick={() => startRecording(a)}>
          {recording === a ? t('hotkeys.recording') : formatCombo(map[a])}
        </button>
        <button
          class="clear"
          title={t('hotkeys.disable')}
          disabled={!map[a]}
          onclick={() => map && apply({ ...map, [a]: '' })}><Icon name="close" size={13} /></button>
        {@const clash = clashOf(a)}
        {#if clash}
          <p class="clash">
            <Icon name="warn" size={12} />{t('hotkeys.clash', { layout: clash.layout, typed: clash.typed })}
            {#if clash.instead}<button class="link" onclick={() => map && apply({ ...map, [a]: clash.instead! })}>{t('hotkeys.instead', { key: formatCombo(clash.instead) })}</button>{/if}
          </p>
        {/if}
      {/each}
    </div>
    <p class="hint">{#if !page}{t('hotkeys.hint')} {/if}{t('hotkeys.layouts_hint')}</p>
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
    font-size: 12px;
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
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .combo {
    text-align: left;
    font-family: var(--font-mono);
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
    font-size: 12px;
  }
  .warn {
    margin: 0;
    color: var(--warn);
  }
  .ok {
    color: var(--them);
  }
  .clash {
    grid-column: 1 / -1;
    margin: -2px 0 4px;
    color: var(--warn);
    line-height: 1.5;
  }
  .clash :global(svg) {
    display: inline-block;
    margin-right: 5px;
    vertical-align: -2px;
  }
  .clash .link {
    margin-left: 6px;
    padding: 0;
    color: var(--accent);
  }
  .combo.warned {
    border-color: var(--warn);
  }
</style>
