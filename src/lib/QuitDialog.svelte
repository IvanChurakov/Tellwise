<script lang="ts" module>
  // Closing the app during a conversation, or with one that is not saved, asks first.
  import { quitApp, type Unfinished } from './ipc'

  let asked = $state<Unfinished | null>(null)

  export function showQuit(u: Unfinished) {
    asked = u
  }

  /** Closes the app, or asks if something would be lost. */
  export async function requestQuit() {
    asked = await quitApp()
  }
</script>

<script lang="ts">
  import { t } from './i18n/index.svelte'

  let { onError }: { onError: (msg: string) => void } = $props()
  let stay: HTMLButtonElement | undefined = $state()
  let box: HTMLElement | undefined = $state()

  $effect(() => {
    if (asked) stay?.focus()
  })

  /** While it is open the keyboard belongs to the dialog: Tab goes round, Escape closes it. */
  function keys(e: KeyboardEvent) {
    if (!asked || !box) return
    e.stopPropagation()
    if (e.key === 'Escape') asked = null
    if (e.key !== 'Tab') return
    e.preventDefault()
    const all = [...box.querySelectorAll('button')]
    const at = all.indexOf(document.activeElement as HTMLButtonElement)
    all[(at + (e.shiftKey ? -1 : 1) + all.length) % all.length].focus()
  }

  async function leave(how: 'discard' | 'save') {
    try {
      await quitApp(how)
    } catch (e) {
      asked = null
      onError(String(e))
    }
  }
</script>

<svelte:window onkeydowncapture={keys} />

{#if asked}
  <div class="back">
    <div class="box" bind:this={box} role="alertdialog" aria-modal="true" aria-labelledby="quit-title" aria-describedby="quit-text">
      <h2 id="quit-title">{t('quit.title')}</h2>
      <p id="quit-text">{asked.listening ? t('quit.listening') : ''} {asked.unsaved ? t('quit.unsaved') : ''}</p>
      <div>
        {#if asked.unsaved}
          <button class="main" onclick={() => leave('save')}>{t('quit.save')}</button>
          <button class="danger" onclick={() => leave('discard')}>{t('quit.discard')}</button>
        {:else}
          <button class="danger" onclick={() => leave('discard')}>{t('quit.close')}</button>
        {/if}
        <button bind:this={stay} onclick={() => (asked = null)}>{t('common.cancel')}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .back {
    position: absolute;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    padding: 14px;
    background: rgba(0, 0, 0, 0.5);
  }
  .box {
    width: min(360px, 100%);
    padding: 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel-solid);
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.45);
  }
  h2 {
    margin: 0 0 6px;
    font-size: 15px;
    font-weight: 600;
  }
  p {
    margin: 0 0 14px;
    color: var(--muted);
    font-size: 13px;
  }
  .box div {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  button {
    padding: 6px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  button:hover {
    border-color: var(--accent);
  }
  .main {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }
  .danger {
    color: var(--danger-text);
  }
  .danger:hover {
    border-color: var(--danger);
  }
</style>
