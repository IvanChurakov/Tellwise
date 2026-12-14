<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { t } from '../i18n/index.svelte'
  import {
    clearTranscript,
    hideOverlay,
    quitApp,
    setCaptureProtection,
    startListening,
    stopListening,
    type OverlayState,
  } from '../ipc'
  import Icon from '../Icon.svelte'
  import QuickMenu from './QuickMenu.svelte'
  import HotkeySheet from './HotkeySheet.svelte'

  let {
    overlay,
    listening,
    listenReady = true,
    onError,
  }: { overlay: OverlayState; listening: boolean; listenReady?: boolean; onError: (msg: string) => void } = $props()
  let menuOpen = $state(false)
  let sheetOpen = $state(false)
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
  <!-- The capture warning needs the room more than the app name does. -->
  {#if overlay.capture_protection}<span class="title" data-tauri-drag-region>Interview Helper</span>{/if}
  <span class="status" class:live={listening} data-tauri-drag-region>
    <span class="dot"></span>{listening ? t('status.rec') : t('status.pause')}
    {clock}
  </span>
  {#if !overlay.capture_protection}
    <button
      class="exposed"
      title={t('capture.visible_tip')}
      onclick={() => run(() => setCaptureProtection(true))}>{t('capture.visible')}</button>
  {/if}
  <span class="drag" data-tauri-drag-region></span>
  <div class="actions">
    <button
      class="icon"
      class:on={listening}
      title={!listening && !listenReady
        ? t('topbar.listen_blocked')
        : withKey(listening ? t('topbar.pause') : t('topbar.listen'), 'toggle_pause')}
      disabled={!listening && !listenReady}
      aria-label={listening ? t('topbar.pause') : t('topbar.listen')}
      onclick={() => run(listening ? stopListening : startListening)}>
      <Icon name={listening ? 'pause' : 'play'} />
    </button>
    <button class="icon" title={withKey(t('topbar.clear'), 'clear_session')} aria-label={t('topbar.clear')} onclick={() => run(clearTranscript)}>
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
    <button class="icon" title={hk('toggle_visibility') ? t('topbar.hide_tip', { key: hk('toggle_visibility') }) : t('topbar.hide_tip_relaunch')} aria-label={t('topbar.hide')} onclick={() => run(hideOverlay)}>
      <Icon name="minus" />
    </button>
    <span class="sep" aria-hidden="true"></span>
    <button class="icon close" title={t('topbar.quit')} aria-label={t('topbar.quit')} onclick={() => run(quitApp)}>
      <Icon name="close" />
    </button>
  </div>

  {#if menuOpen}
    <QuickMenu
      {overlay}
      {onError}
      onHotkeys={() => {
        menuOpen = false
        sheetOpen = true
      }} />
  {/if}
  {#if sheetOpen}
    <HotkeySheet onClose={() => (sheetOpen = false)} {onError} />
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
  .exposed {
    padding: 2px 7px;
    border: none;
    border-radius: 999px;
    background: var(--danger);
    color: #fff;
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.03em;
    white-space: nowrap;
    cursor: pointer;
    animation: pulse 1.6s ease-in-out infinite;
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
  .icon:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .icon:disabled:hover {
    background: transparent;
    color: var(--muted);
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
