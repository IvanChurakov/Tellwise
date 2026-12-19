<script lang="ts">
  // Every question met in preparation, practice and real conversations, and when to repeat it.
  import { onMount, untrack } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { getBank, getInterviews, getReadiness, markKnown, onBank, onInterviews, type BankItem, type Interview, type Topic } from '../ipc'
  import type { PracticePlan } from './PracticeSetup.svelte'

  let { onError, onPractice }: { onError: (msg: string) => void; onPractice: (plan: PracticePlan) => void } = $props()

  type Filter = 'all' | 'due' | 'weak'
  let items = $state<BankItem[]>([])
  let cards = $state<Interview[]>([])
  let hasKey = $state(false)
  let filter = $state<Filter>('all')
  let topic = $state<Topic | ''>('')
  let query = $state('')
  let selectedKey = $state<string | null>(null)

  const due = $derived(items.filter((i) => i.due))
  const weak = $derived(items.filter((i) => i.state === 'weak'))
  const shown = $derived(
    items.filter((i) => {
      if (filter === 'due' && !i.due) return false
      if (filter === 'weak' && i.state !== 'weak') return false
      if (topic && i.topic !== topic) return false
      const q = query.trim().toLowerCase()
      return !q || i.question.toLowerCase().includes(q) || i.card.toLowerCase().includes(q)
    }),
  )
  const selected = $derived(items.find((i) => i.key === selectedKey) ?? shown[0] ?? null)
  const topics = $derived([...new Set(items.map((i) => i.topic))])

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  const load = () =>
    run(async () => {
      const [b, i, r] = await Promise.all([getBank(), getInterviews(), getReadiness()])
      items = b
      cards = i.interviews
      hasKey = r.prep_ready
    })

  const date = (ms: number) => new Date(ms).toLocaleDateString(currentLang(), { day: 'numeric', month: 'short' })

  function when(i: BankItem): string {
    if (i.due) return t('bank.today')
    if (i.due_ms === null) return '—'
    const days = Math.max(1, Math.round((i.due_ms - Date.now()) / 86_400_000))
    return t('bank.in_days', { n: days })
  }

  /** The due questions grouped under the card of the newest one; practice needs a card. */
  const repeatCard = $derived.by(() => {
    for (const i of due) {
      const card = cards.find((c) => c.id === i.card_id)
      if (card) return card
    }
    return cards.find((c) => c.kind === 'interview') ?? null
  })

  function practise(list: BankItem[]) {
    const card = list.map((i) => cards.find((c) => c.id === i.card_id)).find(Boolean) ?? repeatCard
    if (!card || !list.length) return
    onPractice({
      interview: card,
      items: list.slice(0, 10).map((i) => ({ question_id: null, topic: i.topic, question: i.question })),
      voice: true,
      hasKey,
    })
  }

  onMount(() => {
    load()
    const off = [onBank(load), onInterviews(() => load())]
    return () => off.forEach((p) => p.then((f) => f()))
  })

  $effect(() => {
    void filter
    void topic
    untrack(() => {
      if (selectedKey && !shown.some((i) => i.key === selectedKey)) selectedKey = null
    })
  })
</script>

<div class="split">
  <div class="list">
    <div class="top">
      <h2>{t('settings.bank')}</h2>
      <span class="count">{items.length}</span>
    </div>
    <label class="find">
      <Icon name="search" size={13} />
      <input type="search" placeholder={t('bank.find')} aria-label={t('bank.find')} bind:value={query} />
    </label>
    <div class="filters" role="group" aria-label={t('bank.filters')}>
      <button class:on={filter === 'all'} aria-pressed={filter === 'all'} onclick={() => (filter = 'all')}>{t('bank.all')}</button>
      <button class:on={filter === 'due'} aria-pressed={filter === 'due'} onclick={() => (filter = 'due')}>{t('bank.due', { n: due.length })}</button>
      <button class:on={filter === 'weak'} aria-pressed={filter === 'weak'} onclick={() => (filter = 'weak')}>{t('bank.weak', { n: weak.length })}</button>
      {#if topics.length > 1}
        <select aria-label={t('bank.topic')} bind:value={topic}>
          <option value="">{t('bank.topic')}</option>
          {#each topics as tp (tp)}<option value={tp}>{t(`prep.topic_${tp}`)}</option>{/each}
        </select>
      {/if}
    </div>
    <div class="scroll">
      {#each shown as i (i.key)}
        <button class="row" class:on={selected?.key === i.key} aria-current={selected?.key === i.key} onclick={() => (selectedKey = i.key)}>
          <i class="dot {i.state}" title={t(`bank.state_${i.state}`)}></i>
          <span><b>{i.question}</b><small>{[t(`prep.topic_${i.topic}`), i.card].filter(Boolean).join(' · ')}</small></span>
          <em>{when(i)}</em>
        </button>
      {:else}
        <p class="empty">{items.length ? t('bank.none_here') : t('bank.empty')}</p>
      {/each}
    </div>
  </div>

  <div class="detail">
    {#if due.length}
      <div class="repeat">
        <span>{t('bank.repeat_text', { n: due.length })}</span>
        <button class="primary" disabled={!repeatCard} title={repeatCard ? undefined : t('bank.repeat_no_card')} onclick={() => practise(due)}>
          <Icon name="play" size={12} />{t('bank.repeat', { n: due.length })}
        </button>
      </div>
    {/if}
    {#if selected}
      <h1>{selected.question}</h1>
      <p class="meta">
        {[t(`prep.topic_${selected.topic}`), selected.card, t('bank.tries', { n: selected.attempts.length })].filter(Boolean).join(' · ')}
      </p>
      <section>
        <h3>{selected.best_is_mine ? t('bank.best_mine') : t('bank.best_suggested')}</h3>
        {#if selected.best.trim()}<p class="answer">{selected.best}</p>{:else}<p class="note">{t('bank.no_answer')}</p>{/if}
      </section>
      {#if selected.attempts.length}
        <section>
          <h3>{t('bank.attempts')}</h3>
          <ul class="tries">
            {#each [...selected.attempts].reverse() as a, n (n)}
              <li><b>{date(a.at_ms)}</b> {t(`bank.source_${a.source}`)} · <span class:weak={!a.strong}>{a.strong ? t('bank.strong') : t('bank.weak_one')}</span>{#if a.gist} · {a.gist}{/if}</li>
            {/each}
          </ul>
        </section>
      {/if}
      <section>
        <h3>{t('bank.repetition')}</h3>
        <p class="note">{selected.due_ms === null ? t('bank.not_yet') : t('bank.next', { when: when(selected) })} {t('bank.how')}</p>
        <div class="actions">
          <button disabled={!cards.some((c) => c.id === selected!.card_id) && !repeatCard} onclick={() => practise([selected!])}>{t('bank.practise_one')}</button>
          <button class="quiet" disabled={selected.state === 'known'} onclick={() => run(() => markKnown(selected!.key, selected!.question, selected!.topic))}>{t('bank.mark_known')}</button>
        </div>
      </section>
    {:else}
      <div class="empty big">
        <h1>{t('settings.bank')}</h1>
        <p>{t('bank.empty')}</p>
      </div>
    {/if}
  </div>
</div>

<style>
  .split {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  .list {
    display: flex;
    flex-direction: column;
    flex: none;
    width: 330px;
    min-height: 0;
    border-right: 1px solid var(--divider);
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 14px 8px 16px;
  }
  h2 {
    margin: 0;
    font-size: 14px;
  }
  .count {
    color: var(--faint);
    font-size: 12px;
  }
  .find {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 0 12px 8px 16px;
    padding: 0 8px;
    height: 30px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--faint);
  }
  .find input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    outline: none;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    padding: 0 12px 8px 16px;
  }
  .filters button,
  .filters select {
    padding: 2px 9px;
    border: 1px solid var(--border);
    border-radius: 99px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .filters button.on {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding-bottom: 12px;
  }
  .row {
    display: grid;
    grid-template-columns: 10px 1fr auto;
    gap: 9px;
    align-items: start;
    width: 100%;
    padding: 8px 14px 8px 16px;
    border: 0;
    border-left: 2px solid transparent;
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row:hover {
    background: var(--hover);
  }
  .row.on {
    border-left-color: var(--accent);
    background: var(--accent-soft);
  }
  .row b {
    display: block;
    font-weight: 500;
    line-height: 1.35;
  }
  .row small {
    display: block;
    color: var(--muted);
    font-size: 11.5px;
  }
  .row em {
    color: var(--faint);
    font-size: 11.5px;
    font-style: normal;
    white-space: nowrap;
  }
  .dot {
    width: 8px;
    height: 8px;
    margin-top: 6px;
    border-radius: 50%;
    background: var(--border);
  }
  .dot.learning {
    background: var(--accent);
  }
  .dot.weak {
    background: var(--warn);
  }
  .dot.known {
    background: var(--them);
  }
  .detail {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    overflow-y: auto;
    padding: 22px 26px;
  }
  .repeat {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 10px;
    padding: 10px 12px;
    border-radius: var(--radius);
    background: var(--accent-soft);
  }
  .repeat span {
    flex: 1;
  }
  h1 {
    margin: 0;
    font-size: 19px;
    font-weight: 600;
    line-height: 1.3;
  }
  .meta,
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 14px;
  }
  h3 {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
  }
  .answer {
    margin: 0;
    padding: 10px 12px;
    border-left: 3px solid var(--accent);
    border-radius: 0 var(--radius) var(--radius) 0;
    background: var(--raised);
    line-height: 1.55;
    white-space: pre-wrap;
  }
  .tries {
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--muted);
    font-size: 12.5px;
  }
  .tries li {
    margin: 3px 0;
  }
  .tries b {
    margin-right: 6px;
    color: var(--text);
    font-weight: 500;
  }
  .tries .weak {
    color: var(--warn);
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  button.quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .empty {
    margin: 12px 16px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .empty.big {
    margin: auto;
    max-width: 420px;
  }
</style>
