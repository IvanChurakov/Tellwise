<script lang="ts">
  // "Conversations" tab of a card: one row each, and the way to the next stage.
  import { onMount } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import { listSessions, nextStageCard, onSessions, type Interview, type SessionSummary } from '../ipc'
  import Icon from '../Icon.svelte'
  import { formatWhen } from './interviews'
  import { localStamp } from './history'
  import { span } from './sessionText'

  let {
    interview,
    onError,
    onSession,
    onNext,
  }: {
    interview: Interview
    onError: (msg: string) => void
    onSession: (id: string) => void
    /** The card for the next stage was created. */
    onNext: (id: string) => void
  } = $props()

  let all = $state<SessionSummary[] | null>(null)
  const mine = $derived(all?.filter((s) => s.card?.id === interview.id) ?? [])
  const words = $derived({ yesterday: t('interview.yesterday'), today: t('interview.today'), tomorrow: t('interview.tomorrow') })

  async function refresh() {
    try {
      all = await listSessions()
    } catch (e) {
      onError(String(e))
    }
  }

  async function next() {
    try {
      onNext((await nextStageCard(interview.id)).id)
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    refresh()
    const unlisten = onSessions(refresh)
    return () => {
      unlisten.then((f) => f())
    }
  })
</script>

{#if all}
  <div>
    {#each mine as s (s.id)}
      <button class="row" onclick={() => onSession(s.id)}>
        <span class="when">{formatWhen(localStamp(s.started_ms), new Date(), currentLang(), words)}</span>
        <span class="what">
          <b>{s.practice ? `${t('hist.practice')}, ` : ''}{span(s.ended_ms - s.started_ms)}{s.conclusion ? '' : `, ${t('hist.not_debriefed')}`}</b>
          {#if s.conclusion}<small>{s.conclusion}</small>{/if}
        </span>
        <span class="go"><Icon name="chevronRight" size={14} /></span>
      </button>
    {:else}
      <p>{t('conv.empty')}</p>
    {/each}
  </div>
  <div class="next">
    <p>{t('conv.next_text')}</p>
    <button class="btn" onclick={next}>{t('conv.next')}</button>
  </div>
{/if}

<style>
  .row {
    display: grid;
    grid-template-columns: 124px 1fr 16px;
    gap: 12px;
    width: 100%;
    padding: 10px 0;
    border: none;
    border-bottom: 1px solid var(--divider);
    background: none;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .row:hover b {
    color: var(--accent);
  }
  .when {
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 1.7;
  }
  b {
    font-weight: 600;
  }
  small {
    display: block;
    margin-top: 2px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .go {
    margin-top: 3px;
    color: var(--faint);
  }
  p {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  .next {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 16px;
  }
  .next p {
    flex: 1;
    min-width: 200px;
  }
  .btn {
    padding: 5px 11px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
    cursor: pointer;
  }
  .btn:hover {
    border-color: var(--accent);
  }
</style>
