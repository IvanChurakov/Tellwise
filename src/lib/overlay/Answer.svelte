<script lang="ts">
  import { currentLang, t } from '../i18n/index.svelte'
  import { onMount, tick } from 'svelte'
  import Icon from '../Icon.svelte'
  import {
    answerNow,
    setActivePreset,
    type PresetsSnapshot,
    onAnswerDelta,
    onAnswerDone,
    onAnswerError,
    onAnswerStart,
    stopAnswer,
    type Trigger,
  } from '../ipc'
  import { renderBlock, splitBlocks } from '../markdown'

  let {
    presets,
    onEditPresets,
    onError,
  }: { presets: PresetsSnapshot | null; onEditPresets: () => void; onError: (msg: string) => void } = $props()

  let startedAt = 0
  let elapsedSecs = $state(0)
  const elapsed = $derived(
    new Intl.NumberFormat(currentLang(), { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(elapsedSecs),
  )
  $effect(() => {
    if (answer?.status !== 'streaming') return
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
  }

  let answer = $state<Current | null>(null)
  let container: HTMLElement | undefined = $state()
  let pinnedToBottom = true
  let copied = $state(false)

  const blocks = $derived(answer ? splitBlocks(answer.text) : [])
  const triggerLabel = (tr: Trigger) => t(`answer.trigger.${tr}`)

  function onScroll() {
    if (!container) return
    pinnedToBottom = container.scrollHeight - container.scrollTop - container.clientHeight < 24
  }

  $effect(() => {
    void answer?.text.length
    if (pinnedToBottom && container) {
      tick().then(() => container && (container.scrollTop = container.scrollHeight))
    }
  })

  // Deltas are batched per animation frame: at most one re-render per frame.
  let pending = ''
  let pendingId = -1
  let frame = 0
  function flush() {
    frame = 0
    if (answer && answer.id === pendingId && pending) answer.text += pending
    pending = ''
  }

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  async function copy() {
    if (!answer?.text) return
    await run(async () => {
      await navigator.clipboard.writeText(answer!.text)
      copied = true
      setTimeout(() => (copied = false), 1500)
    })
  }

  onMount(() => {
    const unlisten = [
      onAnswerStart((e) => {
        flush()
        pinnedToBottom = true
        startedAt = performance.now()
        elapsedSecs = 0
        answer = { ...e, text: '', status: 'streaming', note: null }
      }),
      onAnswerDelta((e) => {
        if (!answer || e.id !== answer.id) return // a stale, replaced answer
        pendingId = e.id
        pending += e.text
        if (!frame) frame = requestAnimationFrame(flush)
      }),
      onAnswerDone((e) => {
        if (!answer || e.id !== answer.id) return
        flush()
        answer.status = e.stopped ? 'stopped' : 'done'
        if (e.stop_reason === 'refusal') answer.note = t('answer.refusal')
        else if (e.stop_reason === 'max_tokens') answer.note = t('answer.max_tokens')
      }),
      onAnswerError((e) => {
        if (!answer || e.id !== answer.id) return
        flush()
        answer.status = 'error'
        answer.note = e.message
      }),
    ]
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && answer?.status === 'streaming') run(stopAnswer)
    }
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('keydown', onKey)
      unlisten.forEach((p) => p.then((f) => f()))
    }
  })
</script>

<div class="answer">
  <div class="head">
    <span class="spark"><Icon name="spark" size={14} /></span>
    <span class="label-caps">{t('answer.title')}</span>
    {#if answer}
      <span class="meta" title={answer.question ?? ''}>{triggerLabel(answer.trigger)}</span>
    {/if}
    <span class="spacer"></span>
    {#if presets}
      <label class="preset" title={t('answer.preset_tip')}>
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

  <div class="body" bind:this={container} onscroll={onScroll}>
    {#if !answer}
      <p class="placeholder">
        {t('answer.placeholder')}
      </p>
    {:else}
      {#if answer.question && answer.trigger !== 'manual'}
        <p class="question">«{answer.question}»</p>
      {/if}
      <div class="md" class:streaming={answer.status === 'streaming'}>
        {#each blocks as block, i (i)}
          {@html renderBlock(block)}
        {/each}
        {#if answer.status === 'streaming' && !answer.text}<span class="caret"></span>{/if}
      </div>
      {#if answer.note}
        <p class="note" class:error={answer.status === 'error'}>{answer.note}</p>
      {/if}
    {/if}
  </div>

  <div class="actions">
    <span class="state" class:live={answer?.status === 'streaming'}>
      {#if answer?.status === 'streaming'}{t('answer.generating', { secs: elapsed })}{:else if answer?.status === 'stopped'}{t('answer.stopped')}{:else if answer?.status === 'error'}{t('answer.error')}{:else if answer}{answer.preset}{/if}
    </span>
    <span class="spacer"></span>
    {#if answer?.text}
      <button class="btn" title={t('answer.copy_tip')} onclick={copy}>
        <Icon name={copied ? 'check' : 'copy'} size={13} />{copied ? t('answer.copied') : t('answer.copy')}
      </button>
    {/if}
    {#if answer?.status === 'streaming'}
      <button class="btn primary" title={t('answer.stop_tip')} onclick={() => run(stopAnswer)}>
        <Icon name="stop" size={13} />{t('answer.stop')}
      </button>
    {:else}
      <button class="btn primary" title={t('answer.answer_tip')} onclick={() => run(() => answerNow(null))}>
        <Icon name="send" size={13} />{t('answer.answer')}
      </button>
    {/if}
  </div>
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
  .spark {
    color: var(--accent);
  }
  .meta {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--faint);
  }
  .spacer {
    flex: 1;
  }
  .preset {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 2px;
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
    font-size: 11px;
    font-weight: 500;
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
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px 10px 14px;
    flex: none;
  }
  .state {
    overflow: hidden;
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--faint);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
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
    font-size: 13.5px;
    font-weight: 600;
  }
  .md :global(code) {
    padding: 1px 4px;
    border-radius: var(--radius);
    background: var(--inline-code-bg);
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .md :global(pre.code) {
    position: relative;
    margin: 0 0 9px;
    padding: 10px 12px;
    border: 1px solid var(--code-border);
    border-radius: var(--radius);
    background: var(--code-bg);
    overflow-x: auto;
    line-height: 1.55;
  }
  .md :global(pre.code code) {
    padding: 0;
    background: none;
    font-size: 11.5px;
  }
  .md :global(.code-lang) {
    position: absolute;
    top: 4px;
    right: 8px;
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--faint);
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
</style>
