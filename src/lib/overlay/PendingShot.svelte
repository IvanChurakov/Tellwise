<script lang="ts">
  import { onMount } from 'svelte'
  import {
    discardScreenshot,
    getPendingScreenshot,
    onPendingScreenshot,
    sendScreenshot,
    type PendingShot,
  } from '../ipc'

  let { onError }: { onError: (msg: string) => void } = $props()

  let shot = $state<PendingShot | null>(null)
  let note = $state('')
  let sending = $state(false)

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  async function send() {
    if (sending) return
    sending = true
    await run(() => sendScreenshot(note.trim() || null))
    note = ''
    sending = false
  }

  onMount(() => {
    getPendingScreenshot()
      .then((s) => (shot = s))
      .catch((e) => onError(String(e)))
    const unlisten = onPendingScreenshot((s) => {
      shot = s
      if (!s) note = ''
    })
    return () => {
      unlisten.then((f) => f())
    }
  })
</script>

{#if shot}
  <div class="shot">
    <img src={shot.thumbnail} alt="Скріншот {shot.width}×{shot.height}" title="{shot.width}×{shot.height}" />
    <div class="side">
      <input
        type="text"
        placeholder="Уточнення (необов'язково)"
        bind:value={note}
        onkeydown={(e) => e.key === 'Enter' && send()} />
      <div class="actions">
        <span class="size">{shot.width}×{shot.height}</span>
        <span class="spacer"></span>
        <button title="Видалити скріншот" onclick={() => run(discardScreenshot)}>✕</button>
        <button class="primary" title="Надіслати Claude (Enter, Ctrl+Alt+Enter)" onclick={send} disabled={sending}>
          Надіслати
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .shot {
    display: flex;
    gap: 8px;
    margin: 0 8px 6px;
    padding: 6px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.03);
  }
  img {
    width: 96px;
    max-height: 72px;
    object-fit: contain;
    border-radius: 4px;
    background: #000;
  }
  .side {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: space-between;
    gap: 6px;
    min-width: 0;
  }
  input {
    width: 100%;
    padding: 4px 6px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--hover);
    color: var(--text);
    font: inherit;
    font-size: 12px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
  }
  .size {
    color: var(--muted);
  }
  .spacer {
    flex: 1;
  }
  button {
    padding: 3px 8px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button.primary {
    border-color: rgba(110, 168, 254, 0.5);
  }
  button:disabled {
    opacity: 0.5;
  }
</style>
