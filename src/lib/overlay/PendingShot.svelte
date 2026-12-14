<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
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
    <img src={shot.thumbnail} alt={t('shot.alt', { w: shot.width, h: shot.height })} title="{shot.width}×{shot.height}" />
    <div class="side">
      <input
        type="text"
        placeholder={t('shot.note_placeholder')}
        bind:value={note}
        onkeydown={(e) => e.key === 'Enter' && send()} />
      <div class="actions">
        <span class="size">{shot.width}×{shot.height}</span>
        <span class="spacer"></span>
        <button class="icon" title={t('shot.discard')} aria-label={t('shot.discard')} onclick={() => run(discardScreenshot)}><Icon name="close" size={13} /></button>
        <button class="primary" title={t('shot.send_tip', { key: hk('answer_now') ? `, ${hk('answer_now')}` : '' })} onclick={send} disabled={sending}>
          <Icon name="send" size={13} />{t('shot.send')}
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
    border-radius: var(--radius);
    background: var(--field);
  }
  img {
    width: 96px;
    max-height: 72px;
    object-fit: contain;
    border-radius: 4px;
    background: var(--code-bg);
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
    border-radius: var(--radius);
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
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  button.icon {
    padding: 4px;
  }
  button.primary {
    border-color: transparent;
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }
  button.primary:hover {
    background: var(--accent);
    color: var(--on-accent);
  }
  button:disabled {
    opacity: 0.5;
  }
</style>
