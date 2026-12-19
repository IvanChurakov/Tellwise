<script lang="ts" module>
  // Messages for the user in one window: they stay until closed, repeats merge (×N), at most
  // three are shown, and a message may offer its fix (e.g. "Set up").
  import { addToast, type ToastItem } from './toastList'

  let items = $state<ToastItem[]>([])
  let nextId = 1

  export function pushToast(text: string, action?: string) {
    items = addToast(items, text, action, nextId++)
  }

  /** A neutral confirmation ("copied", "saved") that closes after a few seconds. */
  export function pushInfo(text: string, action?: string, ms = 4000) {
    const id = nextId++
    // A second "cleared" is another conversation, so it gets a toast and a time of its own.
    if (action) items = items.filter((x) => x.action !== action)
    items = addToast(items, text, action, id).map((x) => (x.id === id ? { ...x, info: true } : x))
    setTimeout(() => (items = items.filter((x) => x.id !== id)), ms)
  }
</script>

<script lang="ts">
  import { t } from './i18n/index.svelte'
  import { openMain, restoreConversation } from './ipc'
  import Icon from './Icon.svelte'

  function dismiss(id: number) {
    items = items.filter((x) => x.id !== id)
  }

  function act(item: ToastItem) {
    const fix = item.action === 'undo' ? restoreConversation() : openMain('models')
    fix.catch((e) => pushToast(String(e)))
    dismiss(item.id)
  }
</script>

{#if items.length}
  <div class="toasts" role="status">
    {#each items as item (item.id)}
      <div class="toast" class:info={item.info}>
        <span class="text">{item.text}{#if item.count > 1}<span class="count">&nbsp;×{item.count}</span>{/if}</span>
        {#if item.action}
          <button class="act" onclick={() => act(item)}>{item.action === 'undo' ? t('clear.undo') : t('ready.add_key')}</button>
        {/if}
        <button class="close" title={t('common.close')} aria-label={t('common.close')} onclick={() => dismiss(item.id)}>
          <Icon name="close" size={12} />
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .toasts {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 10px 0;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 4px 5px 10px;
    border: 1px solid var(--warn-bg);
    border-radius: var(--radius);
    background: var(--warn-bg);
    color: var(--warn);
    font-size: 12px;
  }
  .toast.info {
    border-color: var(--border);
    background: var(--field);
    color: var(--text);
  }
  .toast.info .act {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .toast.info .close {
    color: var(--muted);
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .count {
    font-family: var(--font-mono);
    opacity: 0.8;
  }
  .act {
    flex: none;
    padding: 3px 8px;
    border: none;
    border-radius: var(--radius);
    background: var(--warn);
    color: var(--panel);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  .close {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--warn);
    cursor: pointer;
  }
  .close:hover {
    background: var(--hover);
  }
</style>
