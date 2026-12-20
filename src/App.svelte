<script lang="ts">
  import { t } from './lib/i18n/index.svelte'
  import { onMount } from 'svelte'
  import {
    answerNow,
    getOverlayState,
    getPresets,
    getReadiness,
    onReadiness,
    type Readiness,
    getSessionState,
    getTranscript,
    onHotkey,
    onLevel,
    onOverlayState,
    onPresets,
    onSessionState,
    onTranscript,
    onTranscriptCleared,
    onTranscriptRestored,
    onAskQuit,
    UNDO_MS,
    onNotice,
    onWarning,
    setLayout,
    takePendingWarnings,
    type OverlayState,
    type PresetsSnapshot,
    type Segment,
    type SessionState,
    type AnswerSettings,
    getAnswerSettings,
    onAnswerSettings,
    countFillers,
  } from './lib/ipc'
  import { pace } from './lib/overlay/reading'
  import TopBar from './lib/overlay/TopBar.svelte'
  import StatusBar from './lib/overlay/StatusBar.svelte'
  import ResizeHandles from './lib/overlay/ResizeHandles.svelte'
  import Transcript from './lib/overlay/Transcript.svelte'
  import Answer from './lib/overlay/Answer.svelte'
  import PresetEditor from './lib/overlay/PresetEditor.svelte'
  import ReadinessBanner from './lib/overlay/ReadinessBanner.svelte'
  import PauseBar from './lib/overlay/PauseBar.svelte'
  import Toasts, { pushInfo, pushToast } from './lib/Toasts.svelte'
  import Icon from './lib/Icon.svelte'
  import QuitDialog, { showQuit } from './lib/QuitDialog.svelte'

  let overlay = $state<OverlayState>({
    opacity: 0.9,
    click_through: false,
    capture_protection: true,
    text_scale: 1,
    answer_scale: 1,
    layout: { transcript_share: 0.28, answer_only: false },
    camera_line: false,
  })
  /** Transcript share while the divider is being dragged (saved on release). */
  let dragShare = $state<number | null>(null)
  let zones: HTMLElement | undefined = $state()
  /** A low window has no room for two zones: the transcript is one line there. */
  let winHeight = $state(window.innerHeight)
  const tight = $derived(winHeight < 430)
  const share = $derived(dragShare ?? overlay.layout.transcript_share)
  const lastLine = $derived.by(() => {
    for (let i = segments.length - 1; i >= 0; i--) {
      const s = segments[i]
      const text = (s.final_text + ' ' + s.interim_text).trim()
      if (text) return { speaker: s.speaker, text }
    }
    return null
  })

  function saveLayout(layout: OverlayState['layout']) {
    overlay.layout = layout
    setLayout(layout).catch((e) => toast(String(e)))
  }

  function startDrag(e: PointerEvent) {
    if (!zones) return
    const target = e.currentTarget as HTMLElement
    target.setPointerCapture(e.pointerId)
    const box = zones.getBoundingClientRect()
    const move = (ev: PointerEvent) => {
      dragShare = Math.min(0.85, Math.max(0.15, (ev.clientY - box.top) / box.height))
    }
    const up = () => {
      target.removeEventListener('pointermove', move)
      target.removeEventListener('pointerup', up)
      if (dragShare !== null) saveLayout({ ...overlay.layout, transcript_share: Math.round(dragShare * 1000) / 1000 })
      dragShare = null
    }
    target.addEventListener('pointermove', move)
    target.addEventListener('pointerup', up)
  }

  function nudge(e: KeyboardEvent) {
    const step = e.key === 'ArrowUp' ? -0.05 : e.key === 'ArrowDown' ? 0.05 : 0
    if (!step) return
    e.preventDefault()
    const next = Math.min(0.85, Math.max(0.15, overlay.layout.transcript_share + step))
    saveLayout({ ...overlay.layout, transcript_share: Math.round(next * 1000) / 1000 })
  }
  let session = $state<SessionState>({ listening: false, listened_ms: 0, since_ms: null, me: 'off', them: 'off' })
  /** Until the real state arrives the default "not listening" must not flash as a pause. */
  let sessionKnown = $state(false)
  const paused = $derived(sessionKnown && !session.listening)
  /** Height the answer zone needs for what it shows now; the transcript gets the rest.
   *  (The zones' flex-grow is scaled by 1000: grows summing under 1 would leave that space empty.) */
  let answerNeed = $state<number | null>(null)
  const twoZones = $derived(!overlay.camera_line && !overlay.layout.answer_only && !tight)
  let segments = $state<Segment[]>([])
  let levels = $state({ me: 0, them: 0 })
  let presets = $state<PresetsSnapshot | null>(null)
  let readiness = $state<Readiness | null>(null)
  let editingPresets = $state(false)
  let transcript: Transcript | undefined = $state()
  let answerView: Answer | undefined = $state()
  const toast = (text: string, action?: string) => pushToast(text, action)

  // ---- pace: how long the user has been talking ----
  let answerSettings = $state<AnswerSettings | null>(null)
  /** When each segment first appeared: a segment only knows when it last changed. */
  const started = new Map<number, number>()
  let now = $state(Date.now())
  $effect(() => {
    if (!answerSettings?.pace_hint || !session.listening) return
    const id = setInterval(() => (now = Date.now()), 1000)
    return () => clearInterval(id)
  })
  const stretch = $derived(answerSettings?.pace_hint && session.listening ? pace(segments, started, now) : null)
  const overLimit = $derived(!!stretch && stretch.ms >= (answerSettings?.pace_after_secs ?? 120) * 1000)
  let filler = $state<{ word: string; count: number } | null>(null)
  let fillerText = ''
  $effect(() => {
    const text = overLimit ? (stretch?.text ?? '') : ''
    if (text === fillerText) return
    fillerText = text
    if (!text) {
      filler = null
      return
    }
    const id = setTimeout(() => {
      countFillers(text)
        .then((f) => (filler = f[0] ?? null))
        .catch(() => (filler = null))
    }, 400)
    return () => clearTimeout(id)
  })
  const paceHint = $derived(overLimit && stretch ? { ms: stretch.ms, filler } : null)

  function upsertSegment(s: Segment) {
    if (!started.has(s.id)) started.set(s.id, Date.now())
    const i = segments.findIndex((x) => x.id === s.id)
    const remove = s.closed && !s.final_text
    if (i === -1) {
      if (!remove) segments.push(s)
    } else if (remove) {
      segments.splice(i, 1)
    } else {
      segments[i] = s
    }
  }

  onMount(() => {
    const unlisten: Promise<() => void>[] = [
      onOverlayState((s) => (overlay = s)),
      onSessionState((s) => {
        session = s
        sessionKnown = true
      }),
      onTranscript(upsertSegment),
      onTranscriptCleared((canUndo) => {
        segments = []
        if (canUndo) pushInfo(t('clear.done'), 'undo', UNDO_MS)
      }),
      onTranscriptRestored((s) => (segments = s)),
      onAskQuit(showQuit),
      onLevel((speaker, level) => (levels[speaker] = level)),
      onPresets((p) => (presets = p)),
      onAnswerSettings((s) => (answerSettings = s)),
      onReadiness((r) => (readiness = r)),
      onWarning(toast),
      onNotice(pushInfo),
      onHotkey((a) => {
        // The selection lives in the webview, so this hotkey is completed here.
        if (a === 'answer_now' && (answerView?.submitShots() || answerView?.submitFocusedAsk())) return
        if (a === 'answer_now') answerNow(transcript?.selectedText() ?? null).catch((e) => toast(String(e)))
      }),
    ]
    getAnswerSettings()
      .then((s) => (answerSettings = s))
      .catch(() => {})
    getReadiness()
      .then((r) => (readiness = r))
      .catch((e) => toast(String(e)))
    Promise.all([getOverlayState(), getSessionState(), getTranscript(), getPresets(), takePendingWarnings()])
      .then(([o, s, t, p, warnings]) => {
        overlay = o
        session = s
        sessionKnown = true
        segments = t
        presets = p
        warnings.forEach((w) => toast(w))
      })
      .catch((e) => toast(String(e)))
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

<svelte:window bind:innerHeight={winHeight} />

<main class="panel" class:paused style:opacity={overlay.opacity} style:font-size="{13 * overlay.text_scale}px">
  {#if !overlay.camera_line}
  <TopBar {overlay} {session} listenReady={readiness?.listen_ready ?? true} onError={toast} />
  {#if paused}<PauseBar listenReady={readiness?.listen_ready ?? true} onError={toast} />{/if}
  <ReadinessBanner {readiness} onError={toast} />
  {/if}

  {#if !overlay.camera_line}<Toasts />{/if}

  <div class="zones" bind:this={zones}>
  {#if overlay.camera_line}
    <!-- The strip under the webcam: only the answer. -->
  {:else if overlay.layout.answer_only || tight}
    <section class="zone folded" aria-label={t('transcript.title')}>
      <span class="label-caps">{t('transcript.title')}</span>
      <span class="last" title={lastLine?.text ?? ''}>
        {#if lastLine}<b class:them={lastLine.speaker === 'them'}>{lastLine.speaker === 'me' ? t('speaker.me') : t('transcript.them')}</b>
          {lastLine.text}{:else}{t('layout.empty')}{/if}
      </span>
      {#if !tight}
        <button
          class="fold"
          title={t('layout.show_transcript')}
          aria-label={t('layout.show_transcript')}
          onclick={() => saveLayout({ ...overlay.layout, answer_only: false })}><Icon name="chevron" size={14} /></button>
      {/if}
    </section>
  {:else}
    <section class="zone transcript" aria-label={t('transcript.title')} style:flex="{share * 1000} 1 0">
      <div class="zone-head">
        <span class="label-caps">{t('transcript.title')}</span>
        <span class="spacer"></span>
        <button
          class="fold"
          title={t('layout.answer_only')}
          aria-label={t('layout.answer_only')}
          onclick={() => saveLayout({ ...overlay.layout, answer_only: true })}><span class="up"><Icon name="chevron" size={14} /></span></button>
      </div>
      <Transcript bind:this={transcript} {segments} listening={session.listening} {paused} onError={toast} />
    </section>
    <!-- A focusable separator is the ARIA window-splitter pattern. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="divider"
      class:dragging={dragShare !== null}
      role="separator"
      aria-orientation="horizontal"
      aria-valuemin={15}
      aria-valuemax={85}
      aria-valuenow={Math.round(share * 100)}
      aria-label={t('layout.resize')}
      title={t('layout.resize')}
      tabindex="0"
      onpointerdown={startDrag}
      onkeydown={nudge}></div>
  {/if}

  <section
    class="zone answer"
    aria-label={t('answer.title')}
    style:flex={overlay.camera_line || overlay.layout.answer_only || tight ? '1 1 0' : `${(1 - share) * 1000} 1 0`}
    style:max-height={twoZones && dragShare === null && answerNeed !== null ? `${Math.max(120, Math.ceil(answerNeed))}px` : null}
    style:font-size="{overlay.answer_scale}em">
    <Answer
      bind:this={answerView}
      {presets}
      {segments}
      compact={overlay.camera_line}
      onNeed={(px) => (answerNeed = px)}
      onEditPresets={() => (editingPresets = !editingPresets)}
      onError={toast} />
  </section>
  </div>

  {#if !overlay.camera_line}
  <StatusBar
    {session}
    pace={paceHint}
    {presets}
    micLevel={levels.me}
    systemLevel={levels.them}
    answerModel={readiness?.answer_model ?? null}
    clickThrough={overlay.click_through} />
  {/if}

  <QuitDialog onError={toast} />

  {#if editingPresets && presets}
    <PresetEditor snapshot={presets} onClose={() => (editingPresets = false)} onError={toast} />
  {/if}
</main>

{#if !overlay.click_through}
  <ResizeHandles />
{/if}

<style>
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100vh;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel);
    overflow: hidden;
  }
  .zone {
    min-height: 0;
  }
  /* Paused: a strip along the top edge, seen even when only the answer is shown. */
  .panel.paused::before {
    position: absolute;
    inset: 0 0 auto;
    z-index: 20;
    height: 3px;
    background: var(--warn);
    content: '';
    pointer-events: none;
  }
  .zones {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .transcript {
    display: flex;
    flex-direction: column;
    min-height: 60px;
  }
  .divider {
    position: relative;
    flex: none;
    height: 1px;
    background: var(--divider);
    cursor: row-resize;
    outline: none;
  }
  .divider::after {
    position: absolute;
    inset: -4px 0;
    content: '';
  }
  .divider:hover,
  .divider:focus-visible,
  .divider.dragging {
    background: var(--accent);
  }
  .folded {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 8px 0 14px;
    border-bottom: 1px solid var(--divider);
    flex: none;
    font-size: 12px;
  }
  .last {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .last b {
    margin-right: 6px;
    color: var(--text);
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 500;
    text-transform: uppercase;
  }
  .last b.them {
    color: var(--accent);
  }
  .spacer {
    flex: 1;
  }
  .fold {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .fold:hover {
    background: var(--hover);
    color: var(--text);
  }
  .up {
    display: grid;
    transform: rotate(180deg);
  }
  .transcript > :global(.transcript) {
    flex: 1;
    min-height: 0;
  }
  .zone-head {
    display: flex;
    align-items: center;
    height: 34px;
    padding: 0 14px;
    flex: none;
  }
  .answer {
    display: flex;
    flex-direction: column;
    min-height: 120px;
  }
</style>
