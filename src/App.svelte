<script lang="ts">
  import { onMount } from 'svelte'
  import {
    getOverlayState,
    onHotkey,
    onOverlayState,
    onWarning,
    takePendingWarnings,
    type OverlayState,
  } from './lib/ipc'
  import TopBar from './lib/overlay/TopBar.svelte'
  import StatusBar from './lib/overlay/StatusBar.svelte'
  import ResizeHandles from './lib/overlay/ResizeHandles.svelte'

  let overlay = $state<OverlayState>({ opacity: 0.9, click_through: false, capture_protection: true })
  let toasts = $state<{ id: number; text: string }[]>([])
  let lastHotkey = $state<string | null>(null)
  let nextToastId = 0

  function toast(text: string) {
    const id = nextToastId++
    toasts.push({ id, text })
    setTimeout(() => (toasts = toasts.filter((t) => t.id !== id)), 6000)
  }

  onMount(() => {
    const unlisten: Promise<() => void>[] = [
      onOverlayState((s) => (overlay = s)),
      onWarning(toast),
      // Stage (a): actions owned by later stages are only acknowledged.
      onHotkey((a) => (lastHotkey = a)),
    ]
    getOverlayState()
      .then((s) => (overlay = s))
      .catch((e) => toast(String(e)))
    takePendingWarnings()
      .then((ws) => ws.forEach(toast))
      .catch((e) => toast(String(e)))
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

<main class="panel" style:opacity={overlay.opacity}>
  <TopBar {overlay} onError={toast} />

  {#if toasts.length}
    <div class="toasts" role="status">
      {#each toasts as t (t.id)}
        <div class="toast">{t.text}</div>
      {/each}
    </div>
  {/if}

  <section class="zone transcript" aria-label="Транскрипт">
    <p class="placeholder">Тут з'явиться живий транскрипт («Я» / «Співрозмовник»).</p>
  </section>

  <section class="zone answer" aria-label="Відповідь Claude">
    <p class="placeholder">Тут стрімом з'являтимуться відповіді Claude.</p>
    {#if lastHotkey}
      <p class="placeholder small">Остання гаряча клавіша: {lastHotkey}</p>
    {/if}
  </section>

  <StatusBar clickThrough={overlay.click_through} status="етап (a)" />
</main>

{#if !overlay.click_through}
  <ResizeHandles />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100vh;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--panel);
    overflow: hidden;
  }
  .zone {
    padding: 10px 12px;
    overflow-y: auto;
  }
  .transcript {
    flex: 2;
    border-bottom: 1px solid var(--border);
  }
  .answer {
    flex: 3;
  }
  .placeholder {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
  }
  .small {
    margin-top: 6px;
    font-size: 11px;
  }
  .toasts {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px 8px 0;
  }
  .toast {
    padding: 6px 10px;
    border-radius: 6px;
    background: var(--warn-bg);
    color: var(--warn);
    font-size: 12px;
  }
</style>
