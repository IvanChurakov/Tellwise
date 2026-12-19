<script lang="ts">
  // "In 10 min: Acme, Technical", with the call link and the way to the pre-call check.
  import { onMount } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { onReminder, openCheck, type ReminderDue } from '../ipc'

  let { onError }: { onError: (msg: string) => void } = $props()

  let due = $state<ReminderDue | null>(null)
  let copied = $state(false)

  onMount(() => {
    const off = onReminder((d) => (due = d))
    return () => off.then((f) => f())
  })

  async function copy() {
    if (!due?.link) return
    try {
      await navigator.clipboard.writeText(due.link)
      copied = true
      setTimeout(() => (copied = false), 1500)
    } catch (e) {
      onError(String(e))
    }
  }
</script>

{#if due}
  <div class="reminder" role="status">
    <Icon name="cal" size={14} />
    <div class="text">
      <b>{due.minutes > 0 ? t('reminder.in', { n: due.minutes, title: due.title }) : t('reminder.now', { title: due.title })}</b>
      <span>
        {due.time}{#if due.link} · <button class="link" title={t('reminder.copy')} onclick={copy}>{copied ? t('reminder.copied') : due.link}</button>{/if}
      </span>
    </div>
    <button class="go" onclick={() => openCheck(due!.id).catch((e) => onError(String(e)))}>{t('reminder.check')}</button>
    <button class="x" title={t('common.close')} aria-label={t('common.close')} onclick={() => (due = null)}><Icon name="close" size={12} /></button>
  </div>
{/if}

<style>
  .reminder {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 8px 10px 0;
    padding: 7px 6px 7px 12px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    color: var(--text);
    font-size: 12.5px;
  }
  .reminder > :global(svg) {
    flex: none;
    color: var(--accent);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .text span {
    overflow: hidden;
    color: var(--muted);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
  .go {
    flex: none;
    padding: 4px 10px;
    border: none;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--on-accent);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  .x {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
</style>
