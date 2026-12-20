<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { currentLang, t, type MsgKey } from '../i18n/index.svelte'
  import { onMount, tick } from 'svelte'
  import Icon from '../Icon.svelte'
  import CheatSheet from '../CheatSheet.svelte'
  import { stillReading } from './pace'
  import { fitCount } from './fit'
  import { bodyOf, parseTheses, said, sentences, stem, thesisAt, words, wordify } from './reading'
  import PendingShots from './PendingShots.svelte'
  import {
    answerNow,
    setActivePreset,
    type PresetsSnapshot,
    onAnswerDelta,
    onAnswerSwitched,
    onAnswerDone,
    onAnswerError,
    onAnswerStart,
    onHotkey,
    onTranscriptCleared,
    onTranscriptRestored,
    sendScreenshot,
    stopAnswer,
    getAnswerSettings,
    setAnswerSettings,
    onAnswerSettings,
    onAnswerPending,
    cancelPendingAnswer,
    ask,
    takeScreenshot,
    onPendingScreenshots,
    getPendingScreenshots,
    type PendingShot,
    getInterviews,
    getStories,
    onAnswerSource,
    regenerateAnswer,
    onInterviews,
    onStories,
    type AnswerSettings,
    type Segment,
    toggleCameraLine,
    onAnswerOpener,
    onAnswerAhead,
    answerPrepared,
    type PreparedAnswer,
    type Interview,
    type Interviews,
    type Story,
    type Trigger,
  } from '../ipc'
  import { codeOf, renderBlock, splitBlocks } from '../markdown'
  import { firstSentence, plain } from '../main/sheet'

  let {
    presets,
    onEditPresets,
    onError,
    segments = [],
    compact = false,
    onNeed,
  }: {
    presets: PresetsSnapshot | null
    onEditPresets: () => void
    onError: (msg: string) => void
    /** The conversation, for following the user's voice. */
    segments?: Segment[]
    /** The overlay is the strip under the webcam: only the sentence being said. */
    compact?: boolean
    /** The height this panel needs to show all it has now, so the transcript can take the rest. */
    onNeed?: (px: number | null) => void
  } = $props()

  let startedAt = 0
  let elapsedSecs = $state(0)
  const elapsed = $derived(
    new Intl.NumberFormat(currentLang(), { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(elapsedSecs),
  )
  $effect(() => {
    if (!live) return
    const id = setInterval(() => (elapsedSecs = (performance.now() - startedAt) / 1000), 100)
    return () => clearInterval(id)
  })

  type Status = 'streaming' | 'done' | 'stopped' | 'error'
  interface Current {
    id: number
    trigger: Trigger
    preset: string
    model: string
    question: string | null
    text: string
    status: Status
    note: string | null
    /** Says that another model took over, and why. */
    switched: string | null
    /** Title of the user's story it relies on. */
    source: string | null
    /** Kept on the cheat sheet until the session is cleared. */
    pinned: boolean
    /** Unix ms when it started: what the user says after it is read from it. */
    at_ms: number
    /** A fast model's first sentence while the answer was coming. */
    opener: { model: string; text: string } | null
    /** Prepared ahead and shown at once. */
    prepared: boolean
    /** Answers prepared for its likely follow-ups. */
    ahead: PreparedAnswer[]
  }

  /** The cheat sheet of the active interview takes the answer's place on demand. */
  let tab = $state<'answer' | 'sheet'>('answer')
  /** An auto answer came while the cheat sheet was open. */
  let unseen = $state(false)
  let card = $state<Interview | null>(null)
  let stories = $state<Story[]>([])

  function show(next: 'answer' | 'sheet') {
    tab = next === 'sheet' && hasSheet ? 'sheet' : 'answer'
    if (tab === 'answer') unseen = false
    seenAt = performance.now()
  }

  function acceptInterviews(s: Interviews) {
    card = s.interviews.find((i) => i.id === s.active_id) ?? null
    if (!hasSheet) show('answer')
  }

  /** Answers of this session (cleared with the transcript); the newest is last. */
  const MAX_ANSWERS = 50
  let answers = $state<Current[]>([])
  /** Those of a conversation that was just cleared, for "Undo". */
  let cleared: Current[] = []

  /** Finished answers of this session, for "Export". */
  export function exportable() {
    return answers
      .filter((a) => a.text.trim())
      .map((a) => ({ preset: a.preset, question: a.question, text: bodyOf(a.text) }))
  }
  /** Index of the answer on screen; a new answer always jumps to the newest. */
  let view = $state(-1)
  const answer = $derived(view >= 0 ? (answers[view] ?? null) : null)
  const live = $derived(answers.find((a) => a.status === 'streaming') ?? null)
  const byId = (id: number) => answers.find((a) => a.id === id)
  /** What the cheat sheet shows of pinned answers. */
  const pinned = $derived(
    answers
      .filter((a) => a.pinned)
      .map((a) => {
        const gist = firstSentence(plain(bodyOf(a.text)))
        return a.question ? { id: a.id, title: a.question, text: gist } : { id: a.id, title: gist, text: '' }
      }),
  )
  const hasSheet = $derived(!!card || pinned.length > 0)

  function togglePin() {
    if (!answer) return
    answer.pinned = !answer.pinned
  }

  function showPinned(id: number) {
    view = answers.findIndex((a) => a.id === id)
    show('answer')
    toTop()
  }
  let container: HTMLElement | undefined = $state()
  let settings = $state<AnswerSettings | null>(null)
  /** A detected question waiting out the debounce before the auto answer starts. */
  let pendingQuestion = $state<string | null>(null)

  let question = $state('')
  let askInput: HTMLInputElement | undefined = $state()
  /** A screenshot is waiting: the next question is sent with it. */
  let shots = $state<PendingShot[]>([])
  const shotPending = $derived(shots.length > 0)
  /** They were sent with what is typed; it goes when they do. */
  let sent = false
  /** Index of the block whose code was just copied. */
  let copiedCode = $state<number | null>(null)

  /** Ctrl+Alt+Enter while the ask field has focus and text sends the question. */
  export function submitFocusedAsk(): boolean {
    if (document.activeElement !== askInput || !question.trim()) return false
    submit()
    return true
  }
  const quick: { label: MsgKey; q: MsgKey }[] = [
    { label: 'followup.shorter', q: 'followup.shorter_q' },
    { label: 'followup.more', q: 'followup.more_q' },
    { label: 'followup.example', q: 'followup.example_q' },
    { label: 'followup.other', q: 'followup.other_q' },
    { label: 'followup.translate', q: 'followup.translate_q' },
  ]
  // ---- quick chips that do not fit go under "More" ----
  let quickRoom = $state(0)
  let measureRow: HTMLElement | undefined = $state()
  let chipWidths = $state<number[]>([])
  let moreWidth = $state(0)
  let moreOpen = $state(false)
  let moreRoot: HTMLElement | undefined = $state()
  let moreList: HTMLElement | undefined = $state()
  const shown = $derived(chipWidths.length ? fitCount(chipWidths, 3, quickRoom, moreWidth) : quick.length)
  $effect(() => {
    const row = measureRow
    if (!row) return
    const read = () => {
      const els = [...row.children] as HTMLElement[]
      chipWidths = els.slice(0, -1).map((e) => e.offsetWidth)
      moreWidth = els.at(-1)?.offsetWidth ?? 0
    }
    read()
    const ro = new ResizeObserver(read)
    ro.observe(row)
    return () => ro.disconnect()
  })
  $effect(() => {
    if (!moreOpen) return
    const away = (e: PointerEvent) => {
      const at = e.target as Node
      if (!moreRoot?.contains(at) && !moreList?.contains(at)) moreOpen = false
    }
    const esc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') moreOpen = false
    }
    window.addEventListener('pointerdown', away)
    window.addEventListener('keydown', esc)
    return () => {
      window.removeEventListener('pointerdown', away)
      window.removeEventListener('keydown', esc)
    }
  })

  /** Sends a typed question or quick action, with the answer on screen as context. */
  function send(text: string) {
    const q = text.trim()
    if (!q) return
    const previous = answer?.text.trim() ? bodyOf(answer.text) : null
    run(() => ask(q, previous))
  }

  async function submit() {
    if (shots.length) {
      sent = true
      try {
        await sendScreenshot(question.trim() || null)
      } catch (e) {
        sent = false
        onError(String(e))
      }
      return
    }
    send(question)
    question = ''
  }

  /** Ctrl+Alt+Enter with screenshots waiting sends them with the comment. */
  export function submitShots(): boolean {
    if (!shots.length) return false
    submit()
    return true
  }

  function toggleMode() {
    if (!settings) return
    const next = { ...settings, auto: !settings.auto }
    settings = next
    run(() => setAnswerSettings(next))
  }
  let copied = $state(false)
  /** When the answer on screen appeared or was last scrolled. */
  let seenAt = 0
  /** A new auto answer waits because this one is still being read. */
  let held = $state(false)
  const newer = $derived(held && view < answers.length - 1 ? answers[answers.length - 1] : null)
  /** There is text under the visible part. */
  let below = $state(false)
  let height = $state(0)
  /** The panel and what the body holds, for onNeed. */
  let rootHeight = $state(0)
  let fillHeight = $state(0)
  $effect(() => {
    // The body's bottom padding is 8 px.
    onNeed?.(compact || !rootHeight || !height ? null : rootHeight - height + fillHeight + 8)
  })

  const parsed = $derived(answer ? parseTheses(answer.text) : null)
  const blocks = $derived(parsed ? splitBlocks(parsed.body) : [])
  /** The opener's words come first: the user starts with them. */
  const openerWords = $derived(answer?.opener ? words(firstSentence(answer.opener.text)) : [])
  /** Each block's HTML with its words numbered (code stays as it is). */
  const rendered = $derived.by(() => {
    let n = openerWords.length
    return blocks.map((block) => {
      const code = codeOf(block)
      const html = renderBlock(block)
      if (code !== null || block.open) return { html, code, words: [] as string[] }
      const r = wordify(html, n)
      n += r.words.length
      return { html: r.html, code, words: r.words }
    })
  })
  const answerWords = $derived([...openerWords, ...rendered.flatMap((r) => r.words)])
  const answerStems = $derived(answerWords.map(stem))

  // ---- following the voice ----
  /** Only the newest answer is being read aloud. */
  const following = $derived(!!settings?.follow_voice && !!answer && view === answers.length - 1 && tab === 'answer')
  const spoken = $derived.by(() => {
    if (!answer || !(following || compact)) return [] as string[]
    const since = answer.at_ms
    return segments
      .filter((s) => s.speaker === 'me' && s.at_ms >= since)
      .flatMap((s) => words(`${s.final_text} ${s.interim_text}`))
      .map(stem)
  })
  /** How many words of the answer have been said. */
  const pos = $derived(said(answerStems, spoken))
  /** The list of follow-ups prepared ahead is open. */
  let aheadOpen = $state(false)
  /** The user scrolled themself: following waits until they say more. */
  let paused = $state(false)
  let pausedAt = 0
  /** The camera line: the sentence being said and the next one. */
  const parts = $derived(sentences(answerWords))
  const readOut = $derived(answerStems.length > 0 && pos >= answerStems.length * 0.9)
  const thesis = $derived(parsed && (following || compact) ? thesisAt(parsed.theses, answerStems, pos, parts.map((p) => p[0])) : -1)

  function pauseFollowing() {
    if (!following) return
    paused = true
    pausedAt = pos
  }

  // Said words dim and the text keeps the place at a third of its height.
  $effect(() => {
    const at = pos
    void rendered
    if (!container || compact) return
    const on = following
    tick().then(() => {
      if (!container) return
      for (const el of container.querySelectorAll<HTMLElement>('span.w')) {
        const i = Number(el.dataset.w)
        el.classList.toggle('sp', on && i < at)
        el.classList.toggle('cur', on && at > 0 && i === at)
      }
      if (!on || at === 0) return
      if (paused && at > pausedAt) paused = false
      if (paused) return
      const el = container.querySelector<HTMLElement>(`span.w[data-w="${Math.min(at, answerWords.length - 1)}"]`)
      if (!el) return
      const top = el.getBoundingClientRect().top - container.getBoundingClientRect().top + container.scrollTop
      const target = Math.max(0, top - container.clientHeight / 3)
      if (Math.abs(target - container.scrollTop) > 8) container.scrollTo({ top: target, behavior: 'smooth' })
    })
  })

  const current = $derived(Math.max(0, parts.findIndex((p) => p.at(-1)! >= pos)))

  function measure() {
    if (container) below = container.scrollHeight - container.scrollTop - container.clientHeight > 12
  }

  $effect(() => {
    void [answer?.text.length, answer?.status, height, tab]
    tick().then(measure)
  })

  /** An answer is read aloud from its first line, so that is where it opens and stays. */
  function toTop() {
    seenAt = performance.now()
    paused = false
    tick().then(() => {
      if (container) container.scrollTop = 0
      measure()
    })
  }

  /** Most of a screen down (1) or up (-1); one line stays for orientation. */
  function page(dir: number) {
    seenAt = performance.now()
    pauseFollowing()
    container?.scrollBy({ top: dir * Math.max(40, container.clientHeight - 30), behavior: 'smooth' })
  }

  // Deltas are batched per animation frame: at most one re-render per frame.
  let pending = ''
  let pendingId = -1
  let frame = 0
  function flush() {
    frame = 0
    const target = byId(pendingId)
    if (target && pending) target.text += pending
    pending = ''
  }

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  /** Shows an older (-1) or newer (+1) answer of the session. */
  function go(delta: number) {
    if (!answers.length) return
    show('answer')
    const next = Math.min(answers.length - 1, Math.max(0, (view < 0 ? answers.length - 1 : view) + delta))
    if (next === view) return
    view = next
    if (view === answers.length - 1) held = false
    toTop()
  }

  async function copy() {
    if (!answer?.text) return
    await run(async () => {
      await navigator.clipboard.writeText(bodyOf(answer!.text))
      copied = true
      setTimeout(() => (copied = false), 1500)
    })
  }

  async function copyCode(code: string, block: number) {
    await run(async () => {
      await navigator.clipboard.writeText(code)
      copiedCode = block
      setTimeout(() => (copiedCode = null), 1500)
    })
  }

  onMount(() => {
    const unlisten = [
      onAnswerStart((e) => {
        flush()
        startedAt = performance.now()
        elapsedSecs = 0
        answers.push({ ...e, text: '', status: 'streaming', note: null, switched: null, source: null, pinned: false, at_ms: Date.now(), opener: null, ahead: [] })
        // An auto answer must not pull the cheat sheet away mid-sentence; an asked one is awaited.
        const reading = answer
        const hold =
          e.trigger === 'auto' && tab === 'answer' && !!settings?.hold_reading && !!reading && stillReading(bodyOf(reading.text), performance.now() - seenAt) && !(following && readOut)
        if (e.trigger === 'auto' && tab === 'sheet') unseen = true
        else show('answer')
        // The oldest goes, unless the user pinned it.
        if (answers.length > MAX_ANSWERS) answers.splice(Math.max(0, answers.findIndex((a) => !a.pinned && a !== reading)), 1)
        held = hold
        if (hold) {
          view = answers.findIndex((a) => a.id === reading.id)
        } else {
          view = answers.length - 1
          toTop()
        }
      }),
      onAnswerDelta((e) => {
        if (!byId(e.id)) return // an answer that is no longer kept
        if (pendingId !== e.id) flush()
        pendingId = e.id
        pending += e.text
        if (!frame) frame = requestAnimationFrame(flush)
      }),
      onAnswerSwitched((e) => {
        const a = byId(e.id)
        if (!a) return
        // What the first model wrote goes, also what has not reached the screen yet.
        if (pendingId === e.id) pending = ''
        Object.assign(a, { text: '', source: null, model: e.model, switched: e.note })
        if (a === answer) toTop()
      }),
      onAnswerOpener((e) => {
        const a = byId(e.id)
        if (a && !a.text) a.opener = { model: e.model, text: e.text }
      }),
      onAnswerAhead((e) => {
        const a = byId(e.id)
        if (a) a.ahead = e.items
      }),
      onAnswerSource((e) => {
        const a = byId(e.id)
        if (a) a.source = e.title
      }),
      onInterviews(acceptInterviews),
      onStories((s) => (stories = s)),
      onAnswerDone((e) => {
        const a = byId(e.id)
        if (!a) return
        flush()
        a.status = e.stopped ? 'stopped' : 'done'
        if (e.stop_reason === 'refusal') a.note = t('answer.refusal')
        else if (e.stop_reason === 'max_tokens') a.note = t('answer.max_tokens')
      }),
      onAnswerError((e) => {
        const a = byId(e.id)
        if (!a) return
        flush()
        a.status = 'error'
        a.note = e.message
      }),
      onAnswerSettings((s) => (settings = s)),
      onAnswerPending((p) => (pendingQuestion = p?.question ?? null)),
      onPendingScreenshots((s) => {
        shots = s
        if (!s.length && sent) question = ''
        if (!s.length) sent = false
      }),
      onTranscriptCleared((canUndo) => {
        flush()
        if (canUndo) cleared = answers.map((a) => (a.status === 'streaming' ? { ...a, status: 'stopped' } : a))
        answers = []
        view = -1
        held = false
        show('answer')
      }),
      onTranscriptRestored(() => {
        answers = [...cleared, ...answers]
        cleared = []
        view = answers.length - 1
        held = false
        toTop()
      }),
      onHotkey((action) => {
        if (action === 'prev_answer') go(-1)
        else if (action === 'next_answer') go(1)
        else if (action === 'toggle_sheet') show(tab === 'sheet' ? 'answer' : 'sheet')
        else if (action === 'scroll_down') page(1)
        else if (action === 'scroll_up') page(-1)
      }),
    ]
    getInterviews()
      .then(acceptInterviews)
      .catch(() => {})
    getStories()
      .then((s) => (stories = s))
      .catch(() => {})
    getAnswerSettings()
      .then((s) => (settings = s))
      .catch(() => {})
    getPendingScreenshots()
      .then((s) => (shots = s))
      .catch(() => {})
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      if (pendingQuestion) run(cancelPendingAnswer)
      else if (live) run(stopAnswer)
    }
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('keydown', onKey)
      unlisten.forEach((p) => p.then((f) => f()))
    }
  })
</script>

<div class="answer" bind:clientHeight={rootHeight}>
  {#if compact}
    <div class="camera">
      <div class="chead">
        {#if settings?.follow_voice}<span class="follow" class:paused title={t('reading.following_tip')}><Icon name="follow" size={12} />{t('reading.following')}</span>{/if}
        <span class="spacer"></span>
        {#if parts.length}<span class="count">{current + 1}/{parts.length}</span>{/if}
        <button class="icon" title={withKey(t('reading.back'), 'camera_line')} aria-label={t('reading.back')} onclick={() => run(toggleCameraLine)}>
          <Icon name="restore" size={13} />
        </button>
      </div>
      {#if !answer}
        <p class="next">{t('reading.camera_empty')}</p>
      {:else if !parts.length}
        <p class="now">{parsed?.theses.join(' · ') || ''}{#if answer.status === 'streaming'}<span class="caret"></span>{/if}</p>
      {:else}
        <p class="now">
          {#each parts[current] as i (i)}<span class:sp={i < pos} class:cur={pos > 0 && i === pos}>{answerWords[i]}</span>{' '}{/each}
        </p>
        {#if parts[current + 1]}<p class="next">{parts[current + 1].map((i) => answerWords[i]).join(' ')}</p>{/if}
      {/if}
    </div>
  {:else}
  <div class="head" class:tabbed={hasSheet}>
    {#if hasSheet}
      <div class="tabs" role="tablist">
        <button role="tab" aria-selected={tab === 'answer'} class:on={tab === 'answer'} onclick={() => show('answer')}>
          {t('answer.tab')}{#if unseen}<i class="unseen" role="img" title={t('answer.unseen')} aria-label={t('answer.unseen')}></i>{/if}
        </button>
        <button role="tab" aria-selected={tab === 'sheet'} class:on={tab === 'sheet'} title={withKey(t('action.toggle_sheet'), 'toggle_sheet')} onclick={() => show('sheet')}>{t('interview.tab_sheet')}</button>
      </div>
    {:else}
      <span class="spark"><Icon name="spark" size={14} /></span>
      <span class="label-caps">{t('answer.title')}</span>
    {/if}
    {#if answers.length > 1 && tab === 'answer'}
      <span class="nav">
        <button
          class="icon"
          title={withKey(t('action.prev_answer'), 'prev_answer')}
          aria-label={t('action.prev_answer')}
          disabled={view <= 0}
          onclick={() => go(-1)}><Icon name="chevronLeft" size={13} /></button>
        <span class="count">{view + 1}/{answers.length}</span>
        <button
          class="icon"
          title={withKey(t('action.next_answer'), 'next_answer')}
          aria-label={t('action.next_answer')}
          disabled={view >= answers.length - 1}
          onclick={() => go(1)}><Icon name="chevronRight" size={13} /></button>
      </span>
    {/if}
    <span class="spacer"></span>
    {#if following}
      <span class="follow" class:paused title={paused ? t('reading.following_paused') : t('reading.following_tip')}
        ><Icon name="follow" size={12} /><span class="word">{t('reading.following')}</span></span>
    {/if}
    {#if settings}
      <button
        class="mode"
        class:auto={settings.auto}
        title={settings.auto ? t('answer.mode_tip_auto') : t('answer.mode_tip_manual')}
        aria-label={settings.auto ? t('answer.mode_auto') : t('answer.mode_manual')}
        aria-pressed={settings.auto}
        onclick={toggleMode}
        ><Icon name={settings.auto ? 'flash' : 'hand'} size={12} /><span class="word">{settings.auto ? t('answer.mode_auto') : t('answer.mode_manual')}</span></button>
    {/if}
    {#if presets}
      <label class="preset" title={[hk('next_preset'), hk('prev_preset')].some(Boolean) ? `${t('answer.preset')} (${[hk('next_preset'), hk('prev_preset')].filter(Boolean).join(' / ')})` : t('answer.preset')}>
        <select
          value={presets.active_id}
          onchange={(e) => run(() => setActivePreset(e.currentTarget.value))}
          aria-label={t('answer.preset')}>
          {#each presets.presets as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
        </select>
        <Icon name="chevron" size={12} />
      </label>
      <button class="icon" title={t('answer.edit_presets')} aria-label={t('answer.edit_presets')} onclick={onEditPresets}>
        <Icon name="pencil" size={13} />
      </button>
    {/if}
  </div>

  {#if pendingQuestion}
    <div class="pending" role="status">
      <span class="dots"><i></i><i></i><i></i></span>
      <span class="ptext" title={pendingQuestion}>{t('answer.pending')}</span>
      <button class="icon" title={t('answer.pending_cancel')} aria-label={t('answer.pending_cancel')} onclick={() => run(cancelPendingAnswer)}>
        <Icon name="close" size={12} />
      </button>
    </div>
  {/if}

  {#if newer && tab === 'answer'}
    <div class="newer" role="status">
      <span class="ptext" title={newer.question}>{t('answer.newer')}{newer.question ? `: «${newer.question}»` : ''}</span>
      <button title={withKey(t('action.next_answer'), 'next_answer')} onclick={() => go(answers.length)}>{t('answer.show_newer')}</button>
    </div>
  {/if}

  <div class="view">
  <!-- Wheel and touch say the user scrolls themself; the region itself is not a control. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" bind:this={container} bind:clientHeight={height} onscroll={measure} onwheel={pauseFollowing} ontouchmove={pauseFollowing}>
    <div class="fill" bind:clientHeight={fillHeight}>
    {#if tab === 'sheet'}
      <CheatSheet {card} {stories} {pinned} onPinned={showPinned} empty={t('cheat.empty_overlay')} />
    {:else if !answer}
      <p class="placeholder">
        {t('answer.placeholder', { key: hk('answer_now') ? ` (${hk('answer_now')})` : '' })}
      </p>
    {:else}
      {#if answer.question && answer.trigger !== 'manual'}
        <p class="question">«{answer.question}»</p>
      {/if}
      {#if answer.switched}<p class="switched" role="status">{answer.switched}</p>{/if}
      {#if answer.source}<p class="source">{t('answer.source', { title: answer.source })}</p>{/if}
      {#if answer.opener}
        <div class="opener" title={t('answer.opener_tip', { model: answer.opener.model })}>
          <span class="olab"><Icon name="flash" size={11} />{t('answer.opener')} · {answer.opener.model}</span>
          <span class="otext">{#each openerWords as w, i (i)}<span class="w" data-w={i}>{w}</span>{' '}{/each}</span>
        </div>
      {/if}
      {#if answer.prepared}
        <p class="prepared">
          <Icon name="box" size={12} /><span>{t('answer.prepared')}</span>
          <button class="link" title={t('answer.fresh_tip')} disabled={!!live} onclick={() => run(() => regenerateAnswer(answer!.id))}><Icon name="again" size={12} />{t('answer.fresh')}</button>
        </p>
      {/if}
      {#if parsed?.theses.length}
        <div class="theses" role="list" aria-label={t('reading.theses_label')}>
          {#each parsed.theses as th, i (i)}<span role="listitem" class:done={i < thesis} class:on={i === thesis}>{th}</span>{/each}
        </div>
      {/if}
      <div class="md" class:streaming={answer.status === 'streaming'}>
        {#each rendered as block, i (i)}
          {@const code = block.code}
          {#if code === null}
            {@html block.html}
          {:else}
            <div class="codeblock">
              {@html block.html}
              <button class="icon" title={t('answer.copy_code')} aria-label={t('answer.copy_code')} onclick={() => copyCode(code, i)}>
                <Icon name={copiedCode === i ? 'check' : 'copy'} size={13} />
              </button>
            </div>
          {/if}
        {/each}
        {#if answer.status === 'streaming' && !answer.text}<span class="caret"></span>{/if}
      </div>
      {#if answer.note}
        <p class="note" class:error={answer.status === 'error'}>{answer.note}</p>
      {/if}
    {/if}
    </div>
  </div>
  {#if below && height > 40}
    <button class="below" title={withKey(t('action.scroll_down'), 'scroll_down')} aria-label={t('action.scroll_down')} onclick={() => page(1)}><Icon name="chevron" size={14} /></button>
  {/if}
  </div>

  {#if tab === 'answer' && answer && answer.ahead.length && view === answers.length - 1 && !live}
    <div class="ahead" class:open={aheadOpen}>
      <button class="ahh" aria-expanded={aheadOpen} title={t('answer.ahead_tip')} onclick={() => (aheadOpen = !aheadOpen)}>
        <Icon name="box" size={13} /><span>{t('answer.ahead', { n: answer.ahead.length })}</span><span class="spacer"></span><span class="tw"><Icon name="chevron" size={12} /></span>
      </button>
      {#if aheadOpen}
        <ul>
          {#each answer.ahead as p, i (i)}<li><button class="link q" title={p.answer} onclick={() => run(() => answerPrepared(i))}>{p.question}</button></li>{/each}
        </ul>
      {/if}
    </div>
  {/if}

  {#if tab === 'answer' && answer}
    <div class="tools">
      {#if answer.status === 'done' && answer.text && !shots.length}
        <div class="quick" role="group" bind:clientWidth={quickRoom}>
          {#each quick.slice(0, shown) as a (a.label)}
            <button class="chip" onclick={() => send(t(a.q))}>{t(a.label)}</button>
          {/each}
          {#if shown < quick.length}
            <span class="morewrap" bind:this={moreRoot}>
              <button class="chip more" aria-haspopup="menu" aria-expanded={moreOpen} onclick={() => (moreOpen = !moreOpen)}
                >{t('quick.more')}<Icon name="chevron" size={10} /></button>
            </span>
          {/if}
        </div>
        {#if moreOpen && shown < quick.length}
          <div class="morelist" role="menu" bind:this={moreList}>
            {#each quick.slice(shown) as a (a.label)}
              <button
                role="menuitem"
                onclick={() => {
                  moreOpen = false
                  send(t(a.q))
                }}>{t(a.label)}</button>
            {/each}
          </div>
        {/if}
        <!-- Widths of every chip, read off screen so the row knows what fits. -->
        <div class="quick measure" aria-hidden="true" bind:this={measureRow}>
          {#each quick as a (a.label)}<span class="chip">{t(a.label)}</span>{/each}<span class="chip more">{t('quick.more')}<Icon name="chevron" size={10} /></span>
        </div>
      {:else}
        <span class="state" class:live={answer.status === 'streaming'}>
          {#if answer.status === 'streaming'}{t('answer.generating', { secs: elapsed })}{:else if answer.status === 'stopped'}{t('answer.stopped')}{:else if answer.status === 'error'}{t('answer.error')}{/if}
        </span>
        <span class="spacer"></span>
      {/if}
      {#if live && shots.length}
        <button class="icon" title={t('answer.stop')} aria-label={t('answer.stop')} onclick={() => run(stopAnswer)}><Icon name="stop" size={14} /></button>
      {/if}
      {#if answer.status !== 'streaming'}
        <button class="icon" title={t('answer.again')} aria-label={t('answer.again')} disabled={!!live} onclick={() => run(() => regenerateAnswer(answer!.id))}>
          <Icon name="again" size={14} />
        </button>
      {/if}
      {#if answer.text}
        <button
          class="icon"
          class:on={answer.pinned}
          aria-pressed={answer.pinned}
          title={answer.pinned ? t('answer.unpin') : t('answer.pin')}
          aria-label={answer.pinned ? t('answer.unpin') : t('answer.pin')}
          onclick={togglePin}><Icon name="pin" size={14} fill={answer.pinned} /></button>
        <button class="icon" class:on={copied} title={copied ? t('answer.copied') : t('answer.copy_tip')} aria-label={copied ? t('answer.copied') : t('answer.copy_tip')} onclick={copy}>
          <Icon name={copied ? 'check' : 'copy'} size={14} />
        </button>
      {/if}
    </div>
  {/if}

  {#if shots.length}<PendingShots {shots} {onError} />{/if}

  <div class="bottom">
    <form
      class="ask"
      onsubmit={(e) => {
        e.preventDefault()
        submit()
      }}>
      <button
        class="icon"
        type="button"
        class:on={shotPending}
        title={t('ask.shot')}
        aria-label={t('ask.shot')}
        onclick={() => run(() => takeScreenshot())}><Icon name="image" size={13} /></button>
      <input
        type="text"
        bind:this={askInput}
        bind:value={question}
        placeholder={shotPending ? t('shot.note_placeholder') : t('ask.placeholder')}
        aria-label={shotPending ? t('shot.note_placeholder') : t('ask.placeholder')}
        spellcheck="false"
        onkeydown={(e) => {
          if (e.key === 'Escape') {
            question = ''
            e.currentTarget.blur()
            e.stopPropagation()
          }
        }} />
      {#if !shotPending}
        <button class="icon" type="submit" title={t('ask.send')} aria-label={t('ask.send')} disabled={!question.trim()}>
          <Icon name="send" size={13} />
        </button>
      {/if}
    </form>
    {#if shots.length}
      <button class="btn primary" title={t('shot.send_tip', { key: hk('answer_now') ? `, ${hk('answer_now')}` : '' })} onclick={submit}>
        <Icon name="send" size={13} /><span>{shots.length > 1 ? t('shot.send_many', { n: shots.length }) : t('shot.send')}</span>
      </button>
    {:else if live}
      <button class="btn primary" aria-label={t('answer.stop')} title={t('answer.stop_tip', { key: hk('stop_generation') ? `, ${hk('stop_generation')}` : '' })} onclick={() => run(stopAnswer)}>
        <Icon name="stop" size={13} /><span>{t('answer.stop')}</span>
      </button>
    {:else}
      <button class="btn primary" aria-label={t('answer.answer')} title={withKey(t('action.answer_now'), 'answer_now')} onclick={() => run(() => answerNow(null))}>
        <Icon name="spark" size={13} /><span>{t('answer.answer')}</span>
      </button>
    {/if}
  </div>
  {/if}
</div>

<style>
  .answer {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    padding: 0 10px 0 14px;
    flex: none;
  }
  /* With tabs the header is a bar of its own; the text needs air under it. */
  .head.tabbed {
    margin-bottom: 8px;
    border-bottom: 1px solid var(--divider);
  }
  .tabs button {
    margin-bottom: -1px;
  }
  .head :global(.label-caps) {
    white-space: nowrap;
  }
  .mode {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 12px;
    white-space: nowrap;
    cursor: pointer;
  }
  /* A narrow overlay keeps the icons; what they mean is in the tooltip. */
  @media (max-width: 430px) {
    .head .word {
      display: none;
    }
    .mode,
    .head .follow {
      padding: 3px 6px;
    }
  }
  .mode.auto {
    border-color: transparent;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .pending {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 10px 6px 14px;
    padding: 4px 4px 4px 10px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
  }
  .ptext {
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .dots {
    display: inline-flex;
    gap: 3px;
  }
  .dots i {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: currentColor;
    animation: bounce 1s ease-in-out infinite;
  }
  .dots i:nth-child(2) {
    animation-delay: 0.15s;
  }
  .dots i:nth-child(3) {
    animation-delay: 0.3s;
  }
  @keyframes bounce {
    50% {
      opacity: 0.25;
    }
  }
  .tabs {
    display: flex;
    align-self: stretch;
    gap: 12px;
  }
  .tabs button {
    position: relative;
    padding: 0;
    border: none;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--muted);
    font-size: 12.5px;
    white-space: nowrap;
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
  .unseen {
    position: absolute;
    top: 9px;
    right: -8px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }
  .source {
    margin: 0 0 4px;
    color: var(--accent);
    font-size: 12px;
  }
  .spark {
    color: var(--accent);
  }
  .spacer {
    flex: 1;
  }
  .nav {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }
  .nav .icon {
    width: 20px;
    height: 20px;
  }
  .nav .icon:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .count {
    min-width: 30px;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--muted);
    text-align: center;
  }
  .preset {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex: 0 1 auto;
    min-width: 60px;
    max-width: 190px;
    padding: 2px 6px 2px 8px;
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--muted);
  }
  .preset select {
    min-width: 0;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--text);
    font-size: 12px;
    font-weight: 500;
    text-overflow: ellipsis;
    appearance: none;
    cursor: pointer;
  }
  .preset select option {
    background: var(--raised);
    color: var(--text);
  }
  .icon {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--hover);
    color: var(--text);
  }
  .newer {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 10px 6px 14px;
    padding: 4px 4px 4px 10px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    flex: none;
  }
  .newer button {
    flex: none;
    padding: 3px 9px;
    border: none;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  .view {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .below {
    position: absolute;
    right: 14px;
    bottom: 4px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--accent);
    cursor: pointer;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 14px 8px;
    user-select: text;
  }
  .placeholder {
    margin: 0;
    color: var(--muted);
  }
  .question {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 12px;
  }
  .note {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--muted);
  }
  .note.error {
    color: var(--danger-text);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: 26px;
    padding: 2px 10px 0 14px;
    flex: none;
  }
  .tools {
    position: relative;
  }
  .quick {
    display: flex;
    flex: 1 1 0;
    gap: 3px;
    min-width: 0;
    overflow: hidden;
  }
  .quick.measure {
    position: absolute;
    top: 0;
    left: 0;
    flex: none;
    visibility: hidden;
    pointer-events: none;
  }
  .chip.more {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .morelist {
    position: absolute;
    bottom: calc(100% + 4px);
    left: 14px;
    z-index: 8;
    display: flex;
    flex-direction: column;
    min-width: 140px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.35);
  }
  .morelist button {
    padding: 5px 8px;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }
  .morelist button:hover,
  .morelist button:focus-visible {
    background: var(--hover);
  }
  .chip {
    flex: none;
    padding: 2px 6px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    white-space: nowrap;
    cursor: pointer;
  }
  .chip:hover {
    border-color: var(--accent);
    color: var(--accent);
  }
  .tools .icon,
  .head > .icon {
    flex: none;
  }
  .bottom {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px 9px 14px;
    flex: none;
  }
  .ask {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
  }
  .ask:focus-within {
    border-color: var(--accent);
  }
  .ask input {
    flex: 1;
    min-width: 0;
    padding: 4px 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: 12.5px;
  }
  .tools .icon.on,
  .ask .icon.on {
    color: var(--accent);
  }
  .ask .icon:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .state {
    overflow: hidden;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--faint);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .btn {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 10px;
    border: none;
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
  }
  .btn:hover {
    background: var(--border);
  }
  .btn.primary {
    background: var(--accent-soft);
    color: var(--accent);
  }
  /* A low window keeps the text; these are also in a taller one. */
  @media (max-height: 400px) {
    .tools {
      display: none;
    }
  }
  @media (max-width: 400px) {
    .head {
      gap: 5px;
      padding: 0 6px 0 10px;
    }
    .head > .icon,
    .count {
      display: none;
    }
    .preset {
      min-width: 34px;
    }
    .btn span {
      display: none;
    }
  }
  .btn.primary:hover {
    background: var(--accent);
    color: var(--on-accent);
  }
  /* The streaming caret sits at the end of the last paragraph or list item. */
  .md.streaming > :global(p:last-child)::after,
  .md.streaming > :global(ul:last-child > li:last-child)::after,
  .md.streaming > :global(ol:last-child > li:last-child)::after,
  .caret {
    content: '';
    display: inline-block;
    width: 7px;
    height: 15px;
    margin-left: 2px;
    vertical-align: text-bottom;
    background: var(--accent);
    animation: blink 1s steps(1) infinite;
  }
  @keyframes blink {
    50% {
      opacity: 0;
    }
  }
  .md {
    overflow-wrap: anywhere;
  }
  .md :global(p) {
    margin: 0 0 9px;
  }
  .md :global(strong) {
    font-weight: 600;
  }
  .md :global(ul),
  .md :global(ol) {
    margin: 0 0 9px;
    padding-left: 18px;
  }
  .md :global(ul) {
    list-style: none;
    padding-left: 16px;
  }
  .md :global(ul > li)::before {
    content: '–';
    display: inline-block;
    width: 16px;
    margin-left: -16px;
    color: var(--accent);
    font-weight: 600;
  }
  .md :global(ol > li)::marker {
    color: var(--accent);
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .md :global(li) {
    margin: 3px 0;
  }
  .md :global(h1),
  .md :global(h2),
  .md :global(h3) {
    margin: 12px 0 6px;
    font-size: 1.04em;
    font-weight: 600;
  }
  .md :global(code) {
    padding: 1px 4px;
    border-radius: var(--radius);
    background: var(--inline-code-bg);
    font-family: var(--font-mono);
    font-size: 0.93em;
  }
  .md :global(pre.code) {
    position: relative;
    margin: 0 0 9px;
    padding: 10px 12px;
    border: 1px solid var(--code-border);
    border-radius: var(--radius);
    background: var(--code-bg);
    line-height: 1.55;
    /* Wrapped, not scrolled sideways: nobody scrolls code mid-call. Copy takes the original.
       The right padding keeps the copy button off the text. */
    padding-right: 34px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .switched {
    margin: 0 0 9px;
    color: var(--warn);
    font-size: 12px;
  }
  .codeblock {
    position: relative;
  }
  .codeblock .icon {
    position: absolute;
    top: 3px;
    right: 3px;
    background: var(--code-bg);
  }
  .md :global(pre.code code) {
    padding: 0;
    background: none;
    font-size: 0.93em;
  }
  /* The text under it matters more, and the highlighting shows the language anyway. */
  .md :global(.code-lang) {
    display: none;
  }
  .md :global(.md-link) {
    color: var(--accent);
    text-decoration: underline dotted;
  }
  .md :global(table) {
    border-collapse: collapse;
    margin: 0 0 9px;
    font-size: 12px;
  }
  .md :global(th),
  .md :global(td) {
    padding: 3px 6px;
    border: 1px solid var(--border);
  }
  .md :global(blockquote) {
    margin: 0 0 9px;
    padding-left: 10px;
    border-left: 2px solid var(--accent);
    color: var(--muted);
  }
  /* ---- reading aloud ---- */
  .follow {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
    padding: 2px 8px;
    border-radius: 99px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 11.5px;
    white-space: nowrap;
  }
  .follow.paused {
    background: var(--hover);
    color: var(--muted);
  }
  .body :global(span.w.sp) {
    color: var(--faint);
  }
  .body :global(span.w.cur),
  .camera .cur {
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .theses {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0 0 8px;
    padding: 4px 0 6px;
    background: var(--panel-solid);
  }
  .theses span {
    padding: 3px 9px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
    font-size: 1.05em;
    font-weight: 600;
    line-height: 1.35;
  }
  .theses span.done {
    color: var(--faint);
    font-weight: 500;
  }
  .theses span.on {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }
  .camera {
    display: flex;
    flex-direction: column;
    gap: 2px;
    height: 100%;
    min-height: 0;
    padding: 4px 12px 8px;
    overflow: hidden;
  }
  .chead {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    min-height: 24px;
  }
  .camera .now {
    margin: 2px 0 0;
    font-size: 1.45em;
    font-weight: 500;
    line-height: 1.35;
    overflow: hidden;
  }
  .camera .now .sp {
    color: var(--faint);
  }
  .camera .next {
    margin: 0;
    color: var(--muted);
    line-height: 1.4;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .camera .count {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--faint);
  }
  /* ---- speed ---- */
  .link {
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }
  .link:hover:not(:disabled) {
    text-decoration: underline;
  }
  .link:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .opener {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 0 8px;
    padding: 6px 10px;
    border-left: 3px solid var(--accent);
    border-radius: 0 var(--radius) var(--radius) 0;
    background: var(--accent-soft);
  }
  .olab {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font: 11px var(--font-mono);
    color: var(--accent);
  }
  .otext {
    font-size: 1.1em;
    font-weight: 500;
    line-height: 1.5;
  }
  .prepared {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 8px;
    color: var(--accent);
    font-size: 12px;
  }
  .prepared .link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: auto;
    white-space: nowrap;
  }
  .ahead {
    flex: none;
    margin: 0 14px 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .ahh {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    min-height: 28px;
    padding: 0 10px;
    border: 0;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .ahead.open .tw {
    transform: rotate(180deg);
  }
  .tw {
    display: grid;
  }
  .ahead ul {
    margin: 0;
    padding: 0 10px 8px 30px;
  }
  .ahead li {
    margin: 3px 0;
  }
  .ahead .q {
    padding: 0;
    color: var(--text);
    text-align: left;
    font-size: 12.5px;
  }
</style>
