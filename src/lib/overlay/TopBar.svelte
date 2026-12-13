<script lang="ts">
  import {
    clearTranscript,
    hideOverlay,
    startListening,
    stopListening,
    type OverlayState,
  } from '../ipc'
  import QuickMenu from './QuickMenu.svelte'

  let {
    overlay,
    listening,
    onError,
  }: { overlay: OverlayState; listening: boolean; onError: (msg: string) => void } = $props()
  let menuOpen = $state(false)

  async function run(action: () => Promise<void>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }
</script>

<header class="topbar" data-tauri-drag-region>
  <span class="title" data-tauri-drag-region>Interview Helper</span>
  <div class="actions">
    <button
      class="icon"
      class:active={listening}
      title={listening ? 'Пауза (Ctrl+Alt+P)' : 'Слухати (Ctrl+Alt+P)'}
      onclick={() => run(listening ? stopListening : startListening)}>
      {listening ? '⏸' : '▶'}
    </button>
    <button class="icon" title="Очистити сесію (Ctrl+Alt+K)" onclick={() => run(clearTranscript)}
      >⌫</button>
    <button
      class="icon"
      title="Налаштування"
      aria-expanded={menuOpen}
      onclick={() => (menuOpen = !menuOpen)}>⚙</button>
    <button class="icon" title="Сховати (Ctrl+Alt+H)" onclick={() => run(hideOverlay)}>—</button>
  </div>

  {#if menuOpen}
    <QuickMenu {overlay} {onError} />
  {/if}
</header>

<style>
  .topbar {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 32px;
    padding: 0 6px 0 12px;
    border-bottom: 1px solid var(--border);
    cursor: grab;
    user-select: none;
  }
  .title {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--muted);
  }
  .actions {
    display: flex;
    gap: 2px;
  }
  .icon {
    width: 26px;
    height: 24px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--hover);
    color: var(--text);
  }
  .icon.active {
    color: var(--them);
  }
</style>
