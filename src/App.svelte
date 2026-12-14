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
    onWarning,
    takePendingWarnings,
    type OverlayState,
    type PresetsSnapshot,
    type Segment,
    type SessionState,
  } from './lib/ipc'
  import TopBar from './lib/overlay/TopBar.svelte'
  import StatusBar from './lib/overlay/StatusBar.svelte'
  import ResizeHandles from './lib/overlay/ResizeHandles.svelte'
  import Transcript from './lib/overlay/Transcript.svelte'
  import Answer from './lib/overlay/Answer.svelte'
  import PresetEditor from './lib/overlay/PresetEditor.svelte'
  import PendingShot from './lib/overlay/PendingShot.svelte'
  import ReadinessBanner from './lib/overlay/ReadinessBanner.svelte'
  import Toasts, { pushToast } from './lib/Toasts.svelte'

  let overlay = $state<OverlayState>({ opacity: 0.9, click_through: false, capture_protection: true, text_scale: 1 })
  let session = $state<SessionState>({ listening: false, me: 'off', them: 'off' })
  let segments = $state<Segment[]>([])
  let levels = $state({ me: 0, them: 0 })
  let presets = $state<PresetsSnapshot | null>(null)
  let readiness = $state<Readiness | null>(null)
  let editingPresets = $state(false)
  let transcript: Transcript | undefined = $state()
  const toast = (text: string, action?: string) => pushToast(text, action)

  function upsertSegment(s: Segment) {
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
      onSessionState((s) => (session = s)),
      onTranscript(upsertSegment),
      onTranscriptCleared(() => (segments = [])),
      onLevel((speaker, level) => (levels[speaker] = level)),
      onPresets((p) => (presets = p)),
      onReadiness((r) => (readiness = r)),
      onWarning(toast),
      onHotkey((a) => {
        // The selection lives in the webview, so this hotkey is completed here.
        if (a === 'answer_now') answerNow(transcript?.selectedText() ?? null).catch((e) => toast(String(e)))
      }),
    ]
    getReadiness()
      .then((r) => (readiness = r))
      .catch((e) => toast(String(e)))
    Promise.all([getOverlayState(), getSessionState(), getTranscript(), getPresets(), takePendingWarnings()])
      .then(([o, s, t, p, warnings]) => {
        overlay = o
        session = s
        segments = t
        presets = p
        warnings.forEach((w) => toast(w))
      })
      .catch((e) => toast(String(e)))
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

<main class="panel" style:opacity={overlay.opacity} style:font-size="{13 * overlay.text_scale}px">
  <TopBar {overlay} listening={session.listening} listenReady={readiness?.listen_ready ?? true} onError={toast} />
  <ReadinessBanner {readiness} onError={toast} />

  <Toasts />

  <section class="zone transcript" aria-label={t('transcript.title')}>
    <div class="zone-head"><span class="label-caps">{t('transcript.title')}</span></div>
    <Transcript bind:this={transcript} {segments} listening={session.listening} onError={toast} />
  </section>

  <section class="zone answer" aria-label={t('answer.title')}>
    <PendingShot onError={toast} />
    <Answer {presets} onEditPresets={() => (editingPresets = !editingPresets)} onError={toast} />
  </section>

  <StatusBar
    {session}
    {presets}
    micLevel={levels.me}
    systemLevel={levels.them}
    clickThrough={overlay.click_through} />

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
  .transcript {
    display: flex;
    flex: 2;
    flex-direction: column;
    border-bottom: 1px solid var(--divider);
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
    flex: 3;
    flex-direction: column;
  }
</style>
