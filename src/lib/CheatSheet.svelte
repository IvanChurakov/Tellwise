<script lang="ts">
  // The cheat sheet itself: the same view in the card's preview and in the overlay.
  import { t } from './i18n/index.svelte'
  import type { Interview, Story } from './ipc'
  import { emphasize, isEmptySheet, sheetOf } from './main/sheet'

  export interface PinnedAnswer {
    id: number
    title: string
    text: string
  }

  let {
    card,
    stories,
    empty,
    pinned = [],
    onPinned,
  }: {
    card: Interview | null
    stories: Story[]
    /** Shown when there is nothing yet. */
    empty: string
    /** Answers pinned during this conversation. */
    pinned?: PinnedAnswer[]
    onPinned?: (id: number) => void
  } = $props()

  const sheet = $derived(card ? sheetOf(card, stories) : { facts: [], stories: [], questions: [], ask: [] })
</script>

{#snippet line(text: string)}{#each emphasize(text) as p, i (i)}{#if p.strong}<b>{p.text}</b>{:else}{p.text}{/if}{/each}{/snippet}

<div class="sheet">
  {#if pinned.length}
    <section>
      <h3>{t('cheat.pinned_answers')}</h3>
      <ul>
        {#each pinned as p (p.id)}
          <li><button title={t('answer.tab')} onclick={() => onPinned?.(p.id)}><strong>{p.title}</strong>{#if p.text}<br />{@render line(p.text)}{/if}</button></li>
        {/each}
      </ul>
    </section>
  {:else if isEmptySheet(sheet)}
    <p class="empty">{empty}</p>
  {/if}
  {#if sheet.facts.length}
    <section>
      <h3>{t('cheat.facts')}</h3>
      <ul>{#each sheet.facts as f, i (i)}<li>{@render line(f)}</li>{/each}</ul>
    </section>
  {/if}
  {#if sheet.stories.length}
    <section>
      <h3>{t('settings.stories')}</h3>
      <ul>{#each sheet.stories as s, i (i)}<li><strong>{s.title}.</strong> {@render line(s.short)}</li>{/each}</ul>
    </section>
  {/if}
  {#if sheet.questions.length}
    <section>
      <h3>{t('cheat.questions')}</h3>
      <ul>
        {#each sheet.questions as q, i (i)}
          <li><strong>{q.question}</strong>{#if q.answer}<br />{@render line(q.answer)}{/if}</li>
        {/each}
      </ul>
    </section>
  {/if}
  {#if sheet.ask.length}
    <section>
      <h3>{t('cheat.ask')}</h3>
      <ul>{#each sheet.ask as a, i (i)}<li>{a}</li>{/each}</ul>
    </section>
  {/if}
</div>

<style>
  .sheet {
    display: flex;
    flex-direction: column;
    gap: 0.85em;
    overflow-wrap: anywhere;
  }
  h3 {
    margin: 0 0 2px;
    color: var(--faint);
    font-size: 12px;
    font-weight: 500;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    padding: 2px 0;
    line-height: 1.45;
  }
  button {
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    font-size: inherit;
    line-height: inherit;
    text-align: left;
    cursor: pointer;
  }
  button:hover strong {
    color: var(--accent);
  }
  b,
  strong {
    font-weight: 600;
  }
  .empty {
    margin: 0;
    color: var(--muted);
  }
</style>
