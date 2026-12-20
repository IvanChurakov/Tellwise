<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { t } from '../i18n/index.svelte'
  import {
    clearTranscript,
    hideOverlay,
    finishCall,
    setCaptureProtection,
    startListening,
    stopListening,
    type OverlayState,
    type SessionState,
  } from '../ipc'
  import { duration } from './pace'
  import Icon from '../Icon.svelte'
  import QuickMenu from './QuickMenu.svelte'
  import InterviewPicker from './InterviewPicker.svelte'
  import HotkeySheet from './HotkeySheet.svelte'

  let {
    overlay,
    session,
    listenReady = true,
    onError,
  }: { overlay: OverlayState; session: SessionState; listenReady?: boolean; onError: (msg: string) => void } = $props()
  let menuOpen = $state(false)
  let sheetOpen = $state(false)
  let now = $state(Date.now())
  const listening = $derived(session.listening)
  /** How long this conversation has been listened to. */
  const listened = $derived(duration(session.listened_ms + (session.since_ms ? Math.max(0, now - session.since_ms) : 0)))

  $effect(() => {
    if (!listening) return
    now = Date.now()
    const id = setInterval(() => (now = Date.now()), 1000)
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
  <InterviewPicker {onError} />
  <span class="status" class:live={listening} class:paused={!listening} title={t('status.time_tip', { state: listening ? t('status.rec') : t('status.pause') })} data-tauri-drag-region>
    {#if listening}<span class="dot"></span>{:else}<Icon name="pause" size={10} />{/if}<span class="word">{listening ? t('status.rec') : t('status.pause')}</span>
    <span class="time">{listened}</span>
  </span>
  {#if !overlay.capture_protection}
    <button
      class="exposed"
      title={t('capture.visible_tip')}
      aria-label={t('capture.visible')}
      onclick={() => run(() => setCaptureProtection(true))}><span>{t('capture.visible')}</span><Icon name="eye" size={14} /></button>
  {/if}
  <span class="drag" data-tauri-drag-region></span>
  <div class="actions">
    <button
      class="icon"
      class:on={listening}
      class:resume={!listening && listenReady}
      title={!listening && !listenReady
        ? t('topbar.listen_blocked')
        : withKey(listening ? t('topbar.pause') : t('topbar.listen'), 'toggle_pause')}
      disabled={!listening && !listenReady}
      aria-label={listening ? t('topbar.pause') : t('topbar.listen')}
      onclick={() => run(listening ? stopListening : startListening)}>
      <Icon name={listening ? 'pause' : 'play'} />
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
    <span class="sep" aria-hidden="true"></span>
    <button class="icon" title={hk('toggle_visibility') ? t('topbar.hide_tip', { key: hk('toggle_visibility') }) : t('topbar.hide_tip_relaunch')} aria-label={t('topbar.hide')} onclick={() => run(hideOverlay)}>
      <Icon name="minus" />
    </button>
    <!-- Ends the call (not a pause): the overlay goes and the main window comes back. -->
    <button class="finish" title={withKey(t('topbar.finish_tip'), 'finish_call')} aria-label={t('topbar.finish')} onclick={() => run(finishCall)}>
      <Icon name="stop" size={11} /><span>{t('topbar.finish')}</span>
    </button>
  </div>

  {#if menuOpen}
    <QuickMenu
      {overlay}
      {onError}
      onClear={() => {
        menuOpen = false
        run(clearTranscript)
      }}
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
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
  }
  .status {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--hover);
    color: var(--muted);
    font-family: var(--font-mono);
    font-size: 12px;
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
  /* Paused: never just grey. The word stays at any width. */
  .status.paused {
    background: var(--warn);
    color: var(--on-warn);
    font-weight: 600;
  }
  .status.paused .word {
    font-family: var(--font-ui);
    letter-spacing: 0.04em;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  .exposed {
    display: inline-flex;
    flex: none;
    padding: 2px 7px;
    border: none;
    border-radius: 999px;
    background: var(--danger);
    color: #fff;
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.03em;
    white-space: nowrap;
    cursor: pointer;
    animation: pulse 1.6s ease-in-out infinite;
  }
  .drag {
    flex: 1;
    min-width: 0;
    align-self: stretch;
  }
  /* Buttons touch each other: no dead gaps between click targets. */
  .actions {
    display: flex;
    flex: none;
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
  .icon.resume {
    background: var(--warn-bg);
    color: var(--warn);
  }
  .sep {
    width: 1px;
    height: 16px;
    margin: 0 3px;
    background: var(--border);
  }
  .exposed :global(svg) {
    display: none;
  }
  /* The buttons stay reachable at any width; words go first. */
  @media (max-width: 460px) {
    .exposed {
      padding: 4px 6px;
    }
    .exposed span {
      display: none;
    }
    .exposed :global(svg) {
      display: block;
    }
  }
  /* Paused and narrow: the word stays, the timer gives way to the card's name. */
  @media (max-width: 460px) {
    .paused .time {
      display: none;
    }
  }
  @media (max-width: 400px) {
    .topbar {
      gap: 5px;
      padding: 0 4px 0 10px;
    }
    .brand,
    .live .word {
      display: none;
    }
    .icon {
      width: 27px;
    }
  }
  .finish {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
    margin-left: 4px;
    padding: 3px 9px;
    border: 1px solid var(--danger);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--danger) 14%, transparent);
    color: var(--danger-text);
    font: inherit;
    font-size: 12px;
    white-space: nowrap;
    cursor: pointer;
  }
  .finish:hover {
    background: var(--danger);
    color: #fff;
  }
  /* The narrowest overlay keeps the red square; its name is in the tooltip. */
  @media (max-width: 370px) {
    .finish {
      padding: 5px 7px;
    }
    .finish span {
      display: none;
    }
  }
</style>
