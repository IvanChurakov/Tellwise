<script lang="ts">
  // "History": saved conversations with search on the left, the chosen one on the right.
  import { onMount } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import {
    listSessions,
    onSessions,
    searchSessions,
    startInterview,
    type SessionHit,
    type SessionSummary,
  } from '../ipc'
  import Icon from '../Icon.svelte'
  import SessionView from './SessionView.svelte'
  import { formatWhen } from './interviews'
  import { groupSessions, highlight, localStamp } from './history'
  import { span, title } from './sessionText'

  let {
    openId = null,
    saving,
    onEnable,
    onError,
    onKeys,
    onCard,
  }: {
    /** Conversation to open first. */
    openId?: string | null
    /** Whether every conversation is saved. */
    saving: boolean
    onEnable: () => void
    onError: (msg: string) => void
    onKeys: () => void
    /** Opens the questions of this card. */
    onCard: (id: string) => void
  } = $props()

  let sessions = $state<SessionSummary[] | null>(null)
  let chosen = $state<string | null>(null)
  let query = $state('')
  let hits = $state<SessionHit[] | null>(null)
  let timer: ReturnType<typeof setTimeout> | undefined

  const now = new Date()
  const words = $derived({ yesterday: t('interview.yesterday'), today: t('interview.today'), tomorrow: t('interview.tomorrow') })
  const when = (s: SessionSummary) => formatWhen(localStamp(s.started_ms), now, currentLang(), words)
  const shown = $derived(hits && sessions ? sessions.filter((s) => hits!.some((h) => h.id === s.id)) : (sessions ?? []))
  const groups = $derived(groupSessions(shown, now))
  const selected = $derived(
    shown.find((s) => s.id === chosen) ?? shown.find((s) => s.id === openId) ?? shown[0] ?? null,
  )

  async function refresh() {
    try {
      sessions = await listSessions()
    } catch (e) {
      onError(String(e))
    }
  }

  // A conversation opened from elsewhere must not stay hidden behind an old search.
  $effect(() => {
    if (!openId) return
    chosen = openId
    query = ''
    hits = null
  })

  function search() {
    clearTimeout(timer)
    const q = query.trim()
    if (!q) {
      hits = null
      return
    }
    timer = setTimeout(async () => {
      try {
        const found = await searchSessions(q)
        if (q === query.trim()) hits = found
      } catch (e) {
        onError(String(e))
      }
    }, 200)
  }

  onMount(() => {
    refresh()
    const unlisten = onSessions(refresh)
    return () => {
      clearTimeout(timer)
      unlisten.then((f) => f())
    }
  })
</script>

{#if sessions && sessions.length === 0}
  <div class="empty">
    {#if saving}
      <h1>{t('hist.empty_title')}</h1>
      <p>{t('hist.empty_text')}</p>
      <!-- The same quick start as on Home: this window hides and the overlay listens. -->
      <button class="start" onclick={() => startInterview(null, true).catch((e) => onError(String(e)))}
        ><Icon name="play" size={12} />{t('home.start_call')}</button>
    {:else}
      <h1>{t('hist.off_title')}</h1>
      <p>{t('hist.off_text')}</p>
      <button class="primary" onclick={onEnable}>{t('hist.enable')}</button>
      <span class="note">{t('hist.off_hint')}</span>
    {/if}
  </div>
{:else if sessions}
  <div class="split">
    <div class="list">
      <div class="top"><h2>{t('settings.history')}</h2></div>
      <label class="find">
        <Icon name="search" size={13} />
        <input type="search" placeholder={t('hist.search')} aria-label={t('hist.search')} bind:value={query} oninput={search} />
      </label>
      <div class="scroll">
        {#each groups as g (g.group)}
          <div class="group">{t(`hist.group_${g.group}`)}</div>
          {#each g.items as s (s.id)}
            {@const hit = hits?.find((h) => h.id === s.id)}
            <button class="item" class:on={s.id === selected?.id} aria-current={s.id === selected?.id} onclick={() => (chosen = s.id)}>
              <b>{title(s)}</b>
              <span>{[when(s), span(s.ended_ms - s.started_ms)].join(', ')}</span>
              {#if hit?.snippet}
                <span class="snippet">{#each highlight(hit.snippet, query) as p, i (i)}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
              {:else if !s.conclusion}
                <span class="todo">{t('hist.not_debriefed')}</span>
              {/if}
            </button>
          {/each}
        {:else}
          <p class="none">{t('hist.nothing_found')}</p>
        {/each}
      </div>
      {#if !saving}
        <div class="off">{t('hist.off_short')} <button onclick={onEnable}>{t('hist.enable_short')}</button></div>
      {/if}
    </div>
    <div class="detail">
      {#if selected}
        {#key selected.id}
          <SessionView summary={selected} when={when(selected)} query={hits ? query : ''} {onError} {onKeys} {onCard} />
        {/key}
      {/if}
    </div>
  </div>
{/if}

<style>
  .split {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .list {
    display: flex;
    flex: none;
    flex-direction: column;
    width: 236px;
    min-height: 0;
    border-right: 1px solid var(--divider);
  }
  .top {
    padding: 16px 16px 10px;
  }
  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: -0.01em;
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .find {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 30px;
    margin: 0 12px 2px 16px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--faint);
  }
  .find:focus-within {
    border-color: var(--accent);
  }
  .find input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: none;
    color: var(--text);
    font-size: 12.5px;
  }
  ::placeholder {
    color: var(--faint);
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding-bottom: 12px;
  }
  .group {
    padding: 12px 16px 4px;
    color: var(--faint);
    font-size: 12px;
  }
  .item {
    display: block;
    width: 100%;
    padding: 8px 14px;
    border: none;
    border-left: 2px solid transparent;
    background: none;
    color: var(--text);
    line-height: 1.4;
    text-align: left;
    cursor: pointer;
  }
  .item b,
  .item span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item b {
    font-weight: 600;
  }
  .item span {
    color: var(--muted);
    font-size: 12px;
  }
  .item .todo {
    color: var(--faint);
  }
  .item .snippet {
    margin-top: 2px;
    white-space: normal;
  }
  mark {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .item:hover {
    background: var(--hover);
  }
  .item.on {
    border-left-color: var(--accent);
    background: var(--accent-soft);
  }
  .item:focus-visible {
    outline-offset: -2px;
  }
  .none {
    margin: 12px 16px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .off {
    padding: 10px 16px;
    border-top: 1px solid var(--divider);
    color: var(--muted);
    font-size: 12px;
  }
  .off button {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    cursor: pointer;
  }
  .off button:hover {
    text-decoration: underline;
  }
  .detail {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
    overflow-y: auto;
    padding: 22px 26px 26px;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    max-width: 430px;
    margin: auto;
    padding: 24px;
  }
  .empty p {
    margin: 0;
    color: var(--muted);
  }
  .note {
    color: var(--muted);
    font-size: 12px;
  }
  .primary {
    padding: 11px 20px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 14px;
    font-weight: 600;
    cursor: pointer;
  }
  .primary:hover {
    filter: brightness(1.08);
  }
  .start {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .start:hover {
    border-color: var(--accent);
  }
</style>
