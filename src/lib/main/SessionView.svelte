<script lang="ts" module>
  // A debrief outlives the view: coming back must not offer a second run.
  const running = $state<Record<string, boolean>>({})
</script>

<script lang="ts">
  // One saved conversation: the debrief first, the transcript a click away, the letter beside.
  import { onMount, tick, untrack } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import {
    addWeakQuestion,
    debriefSession,
    deleteSession,
    exportSavedSession,
    getInterviews,
    getReadiness,
    getSession,
    onInterviews,
    onReadiness,
    onSessions,
    type SavedSession,
    type SessionSummary,
  } from '../ipc'
  import { pushInfo } from '../Toasts.svelte'
  import Icon from '../Icon.svelte'
  import MeetingSummary from './MeetingSummary.svelte'
  import LetterEditor from './LetterEditor.svelte'
  import { highlight } from './history'
  import { span } from './sessionText'

  let {
    summary,
    when,
    query,
    onError,
    onKeys,
    onCard,
  }: {
    summary: SessionSummary
    when: string
    /** Active search: the transcript opens on its matches. */
    query: string
    onError: (msg: string) => void
    onKeys: () => void
    onCard: (id: string) => void
  } = $props()

  // Nobody to thank after a practice.
  const meeting = $derived(summary.card?.kind === 'meeting')
  const TABS = $derived(
    meeting ? (['summary', 'transcript'] as const) : summary.practice ? (['debrief', 'transcript'] as const) : (['debrief', 'transcript', 'letter'] as const),
  )
  let tab = $state<'debrief' | 'summary' | 'transcript' | 'letter'>(untrack(() => (query ? 'transcript' : summary.card?.kind === 'meeting' ? 'summary' : 'debrief')))
  let session = $state<SavedSession | null>(null)
  let find = $state(untrack(() => query))
  /** Line the debrief pointed at. */
  let target = $state<number | null>(null)
  let confirming = $state(false)
  let hasKey = $state(true)
  let cardIds = $state<string[]>([])

  const busy = $derived(running[summary.id] ?? false)
  const debrief = $derived(session?.debrief ?? null)
  const stale = $derived(!!debrief && !!session && session.lines.length > debrief.lines)
  /** The card may have been deleted since. */
  const cardId = $derived(session?.card && cardIds.includes(session.card.id) ? session.card.id : null)
  const lines = $derived.by(() => {
    const q = find.trim().toLowerCase()
    const all = (session?.lines ?? []).map((line, n) => ({ ...line, n }))
    return q ? all.filter((l) => l.text.toLowerCase().includes(q)) : all
  })

  const clock = (ms: number, seconds = true) =>
    new Date(ms).toLocaleTimeString('uk-UA', { hour: '2-digit', minute: '2-digit', second: seconds ? '2-digit' : undefined })

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  const load = () => run(async () => (session = await getSession(summary.id)))

  async function analyse() {
    const id = summary.id
    running[id] = true
    await run(async () => {
      const usd = await debriefSession(id)
      pushInfo(t('hist.debrief_cost', { usd: usd.toFixed(2) }))
      await load()
    })
    running[id] = false
  }

  async function show(line: number) {
    find = ''
    target = line
    tab = 'transcript'
    await tick()
    document.getElementById(`line-${line}`)?.scrollIntoView({ block: 'center' })
  }

  async function add(index: number) {
    await run(async () => {
      await addWeakQuestion(summary.id, index)
      await load()
    })
  }

  onMount(() => {
    load()
    run(async () => {
      const [i, r] = await Promise.all([getInterviews(), getReadiness()])
      cardIds = i.interviews.map((c) => c.id)
      hasKey = r.prep_ready
    })
    const unlisten = [
      onSessions(load),
      onInterviews((i) => (cardIds = i.interviews.map((c) => c.id))),
      onReadiness((r) => (hasKey = r.prep_ready)),
    ]
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

<header>
  <div>
    <h1>{summary.card ? summary.card.company.trim() || t('interview.untitled') : t('interview.no_card')}</h1>
    <p class="meta">
      {summary.card ? [summary.practice ? t('hist.practice') : meeting ? t('interview.meeting') : t(`stage.${summary.card.stage}`), summary.card.role.trim()].filter(Boolean).join(', ') : t('hist.no_card')}
      <span class="when">{when}, {span(summary.ended_ms - summary.started_ms)}</span>
    </p>
  </div>
  {#if confirming}
    <button class="btn danger" onclick={() => run(() => deleteSession(summary.id))}>{t('interview.delete_now')}</button>
    <button class="btn" onclick={() => (confirming = false)}>{t('common.cancel')}</button>
  {:else}
    <button class="btn" title={t('after.export_tip')} onclick={() => run(async () => pushInfo(t('export.saved', { path: await exportSavedSession(summary.id) })))}>{t('after.export')}</button>
    <button class="btn quiet" onclick={() => (confirming = true)}>{t('interview.delete')}</button>
  {/if}
</header>
{#if confirming}<p class="sure" role="alert">{t('hist.delete_confirm')}</p>{/if}

<div class="tabs" role="tablist">
  {#each TABS as id (id)}
    <button role="tab" aria-selected={tab === id} class:on={tab === id} onclick={() => (tab = id)}>{t(`hist.tab_${id}`)}</button>
  {/each}
</div>

{#if session && tab === 'summary'}
  <MeetingSummary id={summary.id} summary={session.meeting} lines={session.lines.length} {hasKey} {onKeys} {onError} onChanged={load} />
{:else if session && tab === 'debrief'}
  {#if !debrief}
    <div class="todo">
      <h2 class="big">{t('hist.debrief_title')}</h2>
      <p>{t('hist.debrief_text')}</p>
      {#if hasKey}
        <button class="primary" disabled={busy} onclick={analyse}><Icon name="spark" size={16} />{busy ? t('hist.debriefing') : t('hist.debrief_now')}</button>
        <span class="note">{busy ? t('prep.generating_hint') : t('hist.debrief_hint')}</span>
      {:else}
        <button class="btn" onclick={onKeys}>{t('preflight.fix_key')}</button>
        <span class="note">{t('prep.no_key')}</span>
      {/if}
    </div>
  {:else}
    <p class="lead">{debrief.summary}</p>
  {/if}
  {#if !summary.practice}<p class="facts">
    {t('hist.share')} <b>{session.stats.my_share}%</b>{#if session.stats.questions}. {t('hist.questions')} <b>{session.stats.questions}</b>{/if}{#if session.stats.longest_answer_ms >= 1000}. {t('hist.longest')} <b>{span(session.stats.longest_answer_ms, true)}</b>{/if}.
  </p>{/if}
  {#if debrief}
    {#if debrief.weak.length}
      <section>
        <h2>{t('hist.weak')}</h2>
        {#each debrief.weak as w, i (i)}
          <div class="weak">
            <div class="q">
              <b>{w.question}</b>
              {#if w.line !== null && session.lines[w.line]}
                <button class="link" title={t('hist.show_line')} onclick={() => show(w.line!)}>{clock(session.lines[w.line].at_ms, false)}</button>
              {/if}
            </div>
            {#if w.quote}<p class="said">{t('hist.you_said', { quote: w.quote })}</p>{/if}
            <p>{#if w.issue}<span class="issue">{w.issue}.</span>{/if} {w.advice}</p>
            {#if cardId}
              {#if w.added}
                <button class="btn" onclick={() => onCard(cardId!)}><Icon name="check" size={13} />{t('hist.added')}</button>
              {:else}
                <button class="btn" onclick={() => add(i)}><Icon name="plus" size={13} />{t('hist.add')}</button>
              {/if}
            {/if}
          </div>
        {/each}
      </section>
    {/if}
    {#if debrief.strong.length}
      <section>
        <h2>{t('hist.strong')}</h2>
        <ul>{#each debrief.strong as s, i (i)}<li>{s}</li>{/each}</ul>
      </section>
    {/if}
    {#if debrief.agreed.length}
      <section>
        <h2>{t('hist.agreed')}</h2>
        <ul>{#each debrief.agreed as a, i (i)}<li>{a}</li>{/each}</ul>
      </section>
    {/if}
    <div class="again">
      <span class="note">{stale ? t('hist.stale') : ''}</span>
      <button class="btn" class:quiet={!stale} disabled={busy || !hasKey} title={hasKey ? undefined : t('prep.no_key')} onclick={analyse}>{busy ? t('hist.debriefing') : t('hist.debrief_again')}</button>
    </div>
  {/if}
{:else if session && tab === 'transcript'}
  <label class="find">
    <Icon name="search" size={13} />
    <input type="search" placeholder={t('hist.find')} aria-label={t('hist.find')} bind:value={find} oninput={() => (target = null)} />
  </label>
  <div class="lines">
    {#each lines as l (l.n)}
      <div id="line-{l.n}" class="line" class:target={l.n === target}>
        <span class="who">{clock(l.at_ms)}<b class={l.speaker}>{l.speaker === 'me' ? t('speaker.me') : t('transcript.them')}</b></span>
        <span>{#each highlight(l.text, find) as p, i (i)}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
      </div>
    {:else}
      <p class="note">{t('hist.nothing_found')}</p>
    {/each}
  </div>
{:else if session}
  <LetterEditor {session} {hasKey} {onError} {onKeys} onSaved={(letter) => session && (session.letter = letter)} />
{/if}

<style>
  header {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  header > div {
    flex: 1;
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  h2.big {
    font-size: 19px;
  }
  .meta {
    margin: 4px 0 0;
    color: var(--muted);
  }
  .when {
    display: inline-block;
    margin-left: 8px;
    white-space: nowrap;
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .sure {
    margin: 0;
    color: var(--danger-text);
    font-size: 12.5px;
  }
  .tabs {
    display: flex;
    flex: none;
    gap: 18px;
    border-bottom: 1px solid var(--divider);
  }
  .tabs button {
    margin-bottom: -1px;
    padding: 6px 0 8px;
    border: none;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button.on {
    border-color: var(--accent);
    color: var(--text);
    font-weight: 500;
  }
  .todo {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    max-width: 430px;
    padding: 14px 0;
  }
  .todo p {
    margin: 0;
    color: var(--muted);
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  .lead {
    max-width: 62ch;
    margin: 0;
    font-size: 14.5px;
  }
  .facts {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  .facts b {
    color: var(--text);
    font-weight: 600;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  ul {
    margin: 0;
    padding-left: 17px;
  }
  li {
    margin: 3px 0;
  }
  .weak {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 10px 0 12px;
    border-top: 1px solid var(--divider);
  }
  .weak p {
    margin: 0;
  }
  .q {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    width: 100%;
  }
  .q b {
    font-weight: 600;
  }
  .said {
    color: var(--muted);
  }
  .issue {
    color: var(--warn);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font-family: var(--font-mono);
    font-size: 12px;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .again {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .again .note {
    flex: 1;
  }
  .find {
    display: flex;
    flex: none;
    align-items: center;
    gap: 7px;
    height: 30px;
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
  .lines {
    display: flex;
    flex-direction: column;
    gap: 2px;
    user-select: text;
  }
  .line {
    display: grid;
    grid-template-columns: 84px 1fr;
    gap: 14px;
    margin: 0 -8px;
    padding: 7px 8px;
    border-radius: var(--radius);
  }
  .line.target {
    background: var(--accent-soft);
  }
  .who {
    color: var(--faint);
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .who b {
    display: block;
    font-weight: 400;
    text-transform: uppercase;
  }
  .who b.me {
    color: var(--me);
  }
  .who b.them {
    color: var(--them);
  }
  mark {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .btn,
  .primary {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    cursor: pointer;
  }
  .btn {
    padding: 5px 11px;
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
  }
  .btn:hover:not(:disabled) {
    border-color: var(--accent);
  }
  .btn.quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  .btn.danger {
    border-color: var(--danger);
    background: var(--danger);
    color: #fff;
  }
  .primary {
    padding: 10px 20px;
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 14px;
    font-weight: 600;
  }
  .primary:hover:not(:disabled) {
    filter: brightness(1.08);
  }
  :disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
