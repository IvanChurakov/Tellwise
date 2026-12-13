<script lang="ts">
  import { t } from '../i18n/index.svelte'
  import {
    clearTranscript,
    hideOverlay,
    quitApp,
    startListening,
    stopListening,
    type OverlayState,
  } from '../ipc'
  import Icon from '../Icon.svelte'
  import QuickMenu from './QuickMenu.svelte'

  let {
    overlay,
    listening,
    onError,
  }: { overlay: OverlayState; listening: boolean; onError: (msg: string) => void } = $props()
  let menuOpen = $state(false)
  let clock = $state(time())

  function time() {
    return new Date().toLocaleTimeString('uk-UA', { hour: '2-digit', minute: '2-digit' })
  }

  $effect(() => {
    const id = setInterval(() => (clock = time()), 15_000)
    return () => clearInterval(id)
  })

  async function run(action: () => Promise<void>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }
</script>

<header class="topbar" data-tauri-drag-region>
  <span class="brand" data-tauri-drag-region></span>
  <span class="title" data-tauri-drag-region>Interview Helper</span>
  <span class="status" class:live={listening} data-tauri-drag-region>
    <span class="dot"></span>{listening ? t('status.rec') : t('status.pause')}
    {clock}
  </span>
  <span class="drag" data-tauri-drag-region></span>
  <div class="actions">
    <button
      class="icon"
      class:on={listening}
      title={listening ? t('topbar.pause_tip') : t('topbar.listen_tip')}
      aria-label={listening ? t('topbar.pause') : t('topbar.listen')}
      onclick={() => run(listening ? stopListening : startListening)}>
      <Icon name={listening ? 'pause' : 'play'} />
    </button>
    <button class="icon" title={t('topbar.clear_tip')} aria-label={t('topbar.clear')} onclick={() => run(clearTranscript)}>
      <Icon name="trash" />
    </button>
    <button
      class="icon"
      class:on={menuOpen}
      title={t('topbar.settings')}
      aria-label={t('topbar.settings')}
      aria-expanded={menuOpen}
      onclick={() => (menuOpen = !menuOpen)}>
      <Icon name="sliders" />
    </button>
    <button class="icon" title={t('topbar.hide_tip')} aria-label={t('topbar.hide')} onclick={() => run(hideOverlay)}>
      <Icon name="minus" />
    </button>
    <span class="sep" aria-hidden="true"></span>
    <button class="icon close" title={t('topbar.quit')} aria-label={t('topbar.quit')} onclick={() => run(quitApp)}>
      <Icon name="close" />
    </button>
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
    gap: 8px;
    height: 44px;
    padding: 0 8px 0 14px;
    border-bottom: 1px solid var(--divider);
    cursor: grab;
    user-select: none;
  }
  .brand {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
  }
  .title {
    font-weight: 600;
    white-space: nowrap;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--hover);
    color: var(--muted);
    font-family: var(--font-mono);
    font-size: 11px;
    white-space: nowrap;
  }
  .status .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }
  .status.live {
    background: var(--accent-soft);
    color: var(--them);
  }
  .status.live .dot {
    animation: pulse 1.6s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  .drag {
    flex: 1;
    align-self: stretch;
  }
  /* Buttons touch each other: no dead gaps between click targets. */
  .actions {
    display: flex;
    align-items: center;
    gap: 0;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--hover);
    color: var(--text);
  }
  .icon.on {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .sep {
    width: 1px;
    height: 16px;
    margin: 0 3px;
    background: var(--border);
  }
  .icon.close:hover {
    background: var(--danger);
    color: #fff;
  }
</style>
