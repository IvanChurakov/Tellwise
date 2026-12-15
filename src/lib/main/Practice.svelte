<script lang="ts">
  // Practice itself: a question, the spoken answer, the feedback, and the summary at the end.
  // The microphone is on only in the "listen" phase, after the question has been read out.
  import { onMount, untrack } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import {
    getInterviews,
    getStories,
    onInterviews,
    onLevel,
    onPracticeHeard,
    practiceCancel,
    practiceClose,
    practiceFinish,
    practiceListen,
    practiceOpen,
    practiceQuestions,
    practiceReview,
    practiceSummary,
    savePracticeDraft,
    type Heard,
    type Interview,
    type PracticeItem,
    type PracticeReview,
    type Story,
  } from '../ipc'
  import CheatSheet from '../CheatSheet.svelte'
  import Icon from '../Icon.svelte'
  import { cardQuestion, clock, gaps, languageOf, localVoice, MAX_LISTEN_MS } from './practice'
  import type { PracticePlan } from './PracticeSetup.svelte'
  import { span } from './sessionText'
  import { isEmptySheet, sheetOf } from './sheet'

  let {
    plan,
    visible,
    saving,
    onError,
    onClose,
  }: {
    plan: PracticePlan
    /** False while the window is hidden: the microphone must not stay on then. */
    visible: boolean
    /** Whether history is on. */
    saving: boolean
    onError: (msg: string) => void
    onClose: () => void
  } = $props()

  interface Result {
    item: PracticeItem
    heard: Heard
    review: PracticeReview | null
    reviewing: boolean
    error: string
    /** The better answer is on the card now. */
    drafted: boolean
  }

  const SEGMENTS = 14
  type Phase = 'ask' | 'load' | 'listen' | 'wait' | 'idle' | 'back' | 'summary'
  let phase = $state<Phase>('load')
  let card = $state<Interview>(untrack(() => plan.interview))
  let items = $state<PracticeItem[]>(untrack(() => plan.items))
  let index = $state(0)
  let results = $state<Result[]>([])
  let text = $state('')
  let startedMs = $state<number | null>(null)
  let level = $state(0)
  let now = $state(Date.now())
  /** Why the microphone is off. */
  let note = $state('')
  let stories = $state<Story[]>([])
  let peek = $state(false)
  let summary = $state('')
  let summing = $state(false)
  let preparing = $state(false)
  let spentMs = $state(0)

  const begun = Date.now()
  let listenSince = 0
  /** Every step takes a number; an older step that finishes late finds it changed and stops. */
  let turn = 0
  let reviews: Promise<void>[] = []
  // Kept here because a collected utterance never reports its end.
  let utterance: SpeechSynthesisUtterance | null = null

  const item = $derived(items[index])
  const result = $derived(results.find((r) => same(r.item, item)) ?? null)
  const elapsed = $derived(startedMs ? now - startedMs : 0)
  const hasSheet = $derived(!isEmptySheet(sheetOf(card, stories)))
  const voiceFor = (q: string) => localVoice(window.speechSynthesis?.getVoices() ?? [], languageOf(q))
  const weak = $derived(results.filter((r) => r.review && !r.review.strong))
  const ranked = $derived([...weak, ...results.filter((r) => !r.review), ...results.filter((r) => r.review?.strong)])
  const averageMs = $derived(results.reduce((sum, r) => sum + r.heard.duration_ms, 0) / (results.length || 1))
  const fillerTotal = $derived(results.reduce((sum, r) => sum + fillerCount(r.heard), 0))

  const same = (a: PracticeItem, b: PracticeItem | undefined) => a.question.trim().toLowerCase() === b?.question.trim().toLowerCase()
  const fillerCount = (h: Heard) => h.fillers.reduce((sum, f) => sum + f.count, 0)

  function fillerText(h: Heard) {
    if (!h.fillers.length) return t('practice.fillers_none')
    const words = h.fillers.map((f) => `${t('practice.quoted', { word: f.word })}${h.fillers.length > 1 && f.count > 1 ? ` ×${f.count}` : ''}`).join(', ')
    return t('practice.fillers_some', { n: fillerCount(h), words })
  }

  /** Moves the keyboard to the main button of each step. */
  const focus = (node: HTMLElement) => node.focus({ preventScroll: true })

  function speak(question: string): Promise<void> {
    const voice = voiceFor(question)
    if (!voice) return Promise.resolve()
    return new Promise((done) => {
      const u = new SpeechSynthesisUtterance(question)
      u.voice = voice
      u.lang = voice.lang
      u.onend = u.onerror = () => done()
      utterance = u
      // A voice that never reports its end must not block the practice.
      setTimeout(done, 30_000)
      window.speechSynthesis.cancel()
      window.speechSynthesis.speak(u)
    })
  }

  const hush = () => window.speechSynthesis?.cancel()

  function stopWith(reason: string) {
    turn++
    hush()
    note = reason
    phase = 'idle'
  }

  async function listen() {
    const mine = ++turn
    hush()
    note = ''
    text = ''
    startedMs = null
    phase = 'load'
    try {
      await practiceListen()
      if (mine !== turn) return
      now = listenSince = Date.now()
      phase = 'listen'
    } catch (e) {
      if (mine === turn) stopWith(String(e))
    }
  }

  async function ask(aloud: boolean) {
    const mine = ++turn
    peek = false
    note = ''
    text = ''
    startedMs = null
    if (aloud && voiceFor(item.question)) {
      phase = 'ask'
      await practiceCancel().catch(() => {})
      if (mine !== turn) return
      await speak(item.question)
      if (mine !== turn) return
    }
    await listen()
  }

  async function finish() {
    if (phase !== 'listen') return
    const mine = ++turn
    const asked = $state.snapshot(item)
    phase = 'wait'
    try {
      const heard = await practiceFinish(asked)
      if (mine !== turn) return
      if (!heard.text) return stopWith(t('practice.nothing_heard'))
      results = [...results.filter((r) => !same(r.item, asked)), { item: asked, heard, review: null, reviewing: false, error: '', drafted: false }]
      phase = 'back'
      review(results[results.length - 1])
    } catch (e) {
      if (mine === turn) stopWith(String(e))
    }
  }

  function review(r: Result) {
    if (!plan.hasKey) return
    r.reviewing = true
    r.error = ''
    reviews.push(
      practiceReview(r.item.question)
        .then((got) => void (r.review = got))
        .catch((e) => void (r.error = String(e)))
        .finally(() => (r.reviewing = false)),
    )
  }

  function go(next: PracticeItem[]) {
    items = next
    index = 0
    ask(plan.voice)
  }

  function next() {
    if (index + 1 >= items.length) return conclude()
    index++
    ask(plan.voice)
  }

  async function conclude() {
    const mine = ++turn
    hush()
    practiceCancel().catch(() => {})
    spentMs = Date.now() - begun
    summary = ''
    phase = 'summary'
    if (!plan.hasKey || results.length < 2) return
    summing = true
    await Promise.allSettled(reviews)
    reviews = []
    try {
      const got = mine === turn ? await practiceSummary() : ''
      if (mine === turn) summary = got
    } catch (e) {
      if (mine === turn) onError(String(e))
    }
    summing = false
  }

  async function more() {
    const mine = turn
    preparing = true
    try {
      const fresh = await practiceQuestions(card.id, 5, results.map((r) => r.item.question))
      if (mine === turn && visible) go(fresh)
    } catch (e) {
      onError(String(e))
    }
    preparing = false
  }

  async function keepDraft(r: Result) {
    try {
      await savePracticeDraft(card.id, $state.snapshot(r.item), r.review!.better)
      r.drafted = true
    } catch (e) {
      onError(String(e))
    }
  }

  // A hidden window shows no microphone sign, so the microphone goes off with it.
  $effect(() => {
    if (visible) return
    untrack(() => {
      if (phase !== 'ask' && phase !== 'load' && phase !== 'listen') return
      practiceCancel().catch(() => {})
      stopWith(t('practice.mic_off'))
    })
  })

  onMount(() => {
    const begin = ++turn
    practiceOpen(plan.interview.id)
      .then(() => {
        if (begin === turn) ask(plan.voice)
      })
      .catch((e) => stopWith(String(e)))
    Promise.all([getInterviews(), getStories()])
      .then(([i, s]) => {
        card = i.interviews.find((c) => c.id === card.id) ?? card
        stories = s
      })
      .catch((e) => onError(String(e)))
    const unlisten = [
      onInterviews((i) => (card = i.interviews.find((c) => c.id === card.id) ?? card)),
      onLevel((speaker, value) => {
        if (speaker === 'me') level = value
      }),
      onPracticeHeard((h) => {
        if (h.error) {
          practiceCancel().catch(() => {})
          stopWith(h.error)
        } else if (phase === 'listen' || phase === 'wait') {
          text = h.text
          startedMs = h.started_ms
        }
      }),
    ]
    const tick = setInterval(() => {
      if (phase !== 'listen') return
      now = Date.now()
      if (now - listenSince > MAX_LISTEN_MS) finish()
    }, 250)
    return () => {
      turn++
      hush()
      utterance = null
      clearInterval(tick)
      practiceClose().catch(() => {})
      unlisten.forEach((p) => p.then((f) => f()))
    }
  })
</script>

{#snippet mark(ok: boolean, title: string, detail: string)}
  <li class:warn={!ok}><Icon name={ok ? 'check' : 'warn'} size={15} /><span><b>{title}.</b> {detail}</span></li>
{/snippet}

{#if phase === 'summary'}
  <div class="scroll">
    <div class="column">
      <h1>{results.length ? t('practice.total', { n: results.length, time: span(spentMs, true) }) : t('practice.none_answered')}</h1>
      {#if summary}<p class="lead">{summary}</p>{:else if summing}<p class="muted" role="status">{t('practice.summing')}</p>{/if}
      {#if results.length}
        <p class="facts">{t('practice.average')} <b>{span(averageMs, true)}</b>. {t('practice.fillers_total')} <b>{fillerTotal}</b>.</p>
        <ul class="rows">
          {#each ranked as r (r.item.question)}
            <li class:warn={r.review && !r.review.strong} class:plain={!r.review}>
              <Icon name={!r.review ? 'minus' : r.review.strong ? 'check' : 'warn'} size={15} />
              <span><b>{r.item.question}</b><small>{r.review?.gist || (r.reviewing ? t('practice.reviewing') : t('practice.not_reviewed'))}</small></span>
              <button class="btn quiet" onclick={() => go([r.item])}>{t('practice.again')}</button>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="actions">
        {#if weak.length}
          <button class="primary" use:focus onclick={() => go(weak.map((r) => r.item))}><Icon name="again" size={15} />{t('practice.repeat_weak', { n: weak.length })}</button>
        {/if}
        {#if plan.hasKey}
          <button class="btn" disabled={preparing} onclick={more}>{preparing ? t('practice.preparing') : t('practice.new_set', { n: 5 })}</button>
        {/if}
        <span class="grow"></span>
        <button class="btn" class:quiet={weak.length > 0} onclick={onClose}>{t('practice.to_card')}</button>
      </div>
      {#if results.length}<p class="small">{saving ? t('practice.saved') : t('practice.not_saved')}</p>{/if}
    </div>
  </div>
{:else if item}
  <div class="top">
    <b>{t('practice.title', { company: card.company.trim() || t('interview.untitled') })}</b>
    <span class="steps" aria-hidden="true">
      {#each items as _, n (n)}<i class:done={n < index} class:current={n === index}></i>{/each}
    </span>
    <span class="small">{t('practice.step', { n: index + 1, total: items.length })}</span>
    <span class="grow"></span>
    <button class="btn quiet" onclick={conclude}>{t('practice.finish')}</button>
  </div>
  <div class="scroll">
    <div class="column">
      <div class="question">
        <h1>{item.question}</h1>
        {#if voiceFor(item.question) && phase !== 'back' && phase !== 'wait'}
          <button
            class="icon"
            disabled={phase === 'load' || !!startedMs}
            title={t('practice.say_again')}
            aria-label={t('practice.say_again')}
            onclick={() => ask(true)}><Icon name="speaker" size={17} /></button>
        {/if}
      </div>

      {#if phase === 'back' && result}
        {@const r = result}
        {#if r.review}
          <p class="lead">{r.review.lead}</p>
        {:else if r.reviewing}
          <p class="muted" role="status">{t('practice.reviewing')}</p>
        {:else if r.error}
          <p class="error" role="alert">{r.error} <button class="btn" onclick={() => review(r)}>{t('practice.retry_review')}</button></p>
        {:else}
          <p class="muted">{t('practice.no_review')}</p>
        {/if}
        <ul class="marks">
          {#if r.review}
            {@render mark(r.review.point.ok, t('practice.point'), r.review.point.note)}
            {@render mark(r.review.structure.ok, t('practice.structure'), r.review.structure.note)}
            {@render mark(r.review.specifics.ok, t('practice.specifics'), r.review.specifics.note)}
          {/if}
          {@render mark(r.heard.length === 'ok', t('practice.length'), t(`practice.length_${r.heard.length}`, { time: span(r.heard.duration_ms, true) }))}
          {@render mark(!r.heard.many_fillers, t('practice.fillers'), fillerText(r.heard))}
        </ul>
        <details open={!r.review && !r.reviewing}>
          <summary>{t('practice.your_answer')}</summary>
          <p>{r.heard.text}</p>
        </details>
        {#if r.review?.better}
          <div class="better">
            <span>{t('practice.better')}</span>
            <p>{#each gaps(r.review.better) as g, n (n)}{#if g.gap}<mark>{g.text}</mark>{:else}{g.text}{/if}{/each}</p>
            {#if r.drafted}
              <span class="kept" role="status"><Icon name="check" size={13} />{t('practice.draft_saved')}</span>
            {:else}
              <button class="btn" onclick={() => keepDraft(r)}>
                <Icon name="plus" size={13} />{cardQuestion(card, r.item)?.answer.trim() ? t('practice.replace_draft') : t('practice.save_draft')}
              </button>
            {/if}
          </div>
        {/if}
      {:else}
        <div class="answer" class:live={phase === 'listen'}>
          <div class="line">
            <span class="mic"><Icon name={phase === 'ask' ? 'speaker' : 'mic'} size={16} /></span>
            <span class="clock">{clock(elapsed)}</span>
            <span class="meter" aria-hidden="true">
              {#each { length: SEGMENTS } as _, n (n)}<i class:on={phase === 'listen' && n < Math.round(Math.min(1, level) * SEGMENTS)}></i>{/each}
            </span>
            <span class="grow"></span>
            <span class="small" role="status">
              {#if phase === 'ask'}{t('practice.asking')}
              {:else if phase === 'load'}{t('practice.loading')}
              {:else if phase === 'wait'}{t('practice.finishing')}
              {:else if phase === 'idle'}{t('practice.mic_off')}
              {:else if startedMs}{t('practice.aim')}
              {:else}{t('practice.ready')}{/if}
            </span>
          </div>
          {#if phase === 'idle' && note !== t('practice.mic_off')}<p class="error" role="alert">{note}</p>{/if}
          {#if text}<p class="text">{text}</p>{/if}
        </div>
        {#if peek}<div class="sheet"><CheatSheet {card} {stories} empty="" /></div>{/if}
      {/if}
    </div>
  </div>
  <div class="bottom">
    <div class="actions">
      {#key phase}
        {#if phase === 'back'}
          <button class="primary" use:focus onclick={next}>{index + 1 < items.length ? t('practice.next') : t('practice.to_summary')}</button>
          <button class="btn" onclick={() => ask(false)}><Icon name="again" size={13} />{t('practice.again')}</button>
        {:else if phase === 'idle'}
          <button class="primary" use:focus onclick={listen}>{t('practice.answer')}</button>
        {:else if phase === 'ask'}
          <button class="primary" use:focus onclick={listen}>{t('practice.answer_now')}</button>
        {:else}
          <button class="primary" use:focus disabled={phase !== 'listen'} onclick={finish}>{t('practice.done')}</button>
        {/if}
      {/key}
      {#if phase !== 'back'}
        <button class="btn quiet" disabled={phase === 'wait'} onclick={next}>{t('practice.skip')}</button>
        <span class="grow"></span>
        {#if hasSheet}<button class="btn quiet" aria-pressed={peek} onclick={() => (peek = !peek)}>{t('practice.sheet')}</button>{/if}
      {:else if result?.review}
        <span class="grow"></span>
        <span class="small">{t('practice.cost', { usd: result.review.usd.toFixed(2) })}</span>
      {/if}
    </div>
  </div>
{/if}

<style>
  .top {
    display: flex;
    flex: none;
    align-items: center;
    gap: 14px;
    height: 46px;
    padding: 0 18px 0 22px;
    border-bottom: 1px solid var(--divider);
    white-space: nowrap;
  }
  .top b {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
  }
  .steps {
    display: flex;
    gap: 4px;
  }
  .steps i {
    width: 18px;
    height: 4px;
    background: var(--scroll);
  }
  .steps i.done {
    background: var(--accent);
  }
  .steps i.current {
    background: var(--text);
  }
  .grow {
    flex: 1;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 30px 26px;
  }
  .column,
  .bottom .actions {
    max-width: 620px;
    margin: 0 auto;
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: 17px;
  }
  h1 {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: 26px;
    font-weight: 600;
    line-height: 1.25;
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  p {
    margin: 0;
  }
  .question {
    display: flex;
    align-items: flex-start;
    gap: 14px;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .icon:hover:not(:disabled) {
    background: var(--hover);
    color: var(--text);
  }
  .answer,
  .sheet {
    padding: 14px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .answer {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 170px;
    background: var(--raised);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .mic {
    color: var(--faint);
  }
  .live .mic {
    color: var(--me);
  }
  .clock {
    font-family: var(--font-mono);
    font-size: 17px;
  }
  .meter {
    display: flex;
    gap: 2px;
  }
  .meter i {
    width: 4px;
    height: 13px;
    background: var(--scroll);
  }
  .meter i.on {
    background: var(--me);
  }
  .text {
    font-size: 14.5px;
    line-height: 1.6;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .lead {
    font-size: 14.5px;
  }
  .muted,
  .facts {
    color: var(--muted);
  }
  .facts b {
    color: var(--text);
    font-weight: 600;
  }
  .small {
    color: var(--muted);
    font-size: 12px;
  }
  .error {
    color: var(--danger-text);
  }
  ul {
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--divider);
    list-style: none;
  }
  li {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 7px 0;
    border-bottom: 1px solid var(--divider);
  }
  li > :global(.icon) {
    margin-top: 3px;
    color: var(--accent);
  }
  li.warn > :global(.icon) {
    color: var(--warn);
  }
  li.plain > :global(.icon) {
    color: var(--faint);
  }
  li > span {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  li b {
    font-weight: 600;
  }
  .rows small {
    display: block;
    color: var(--muted);
    font-size: 12.5px;
  }
  summary {
    color: var(--muted);
    cursor: pointer;
  }
  details p {
    margin-top: 8px;
    color: var(--muted);
    user-select: text;
  }
  .better {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 12px 16px;
    border-radius: var(--radius);
    background: var(--accent-soft);
  }
  .better > span {
    color: var(--muted);
    font-size: 12px;
  }
  .better p {
    font-size: 14px;
    line-height: 1.6;
    user-select: text;
  }
  .better .kept {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--accent);
  }
  mark {
    background: var(--warn-bg);
    color: var(--warn);
  }
  .bottom {
    flex: none;
    padding: 11px 26px;
    border-top: 1px solid var(--divider);
    background: var(--raised);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .btn,
  .primary {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 7px;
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
  .btn.quiet:hover:not(:disabled) {
    color: var(--text);
  }
  .primary {
    padding: 10px 22px;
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
