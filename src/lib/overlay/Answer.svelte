<script lang="ts">
  import { onMount, tick } from 'svelte'
  import 'highlight.js/styles/github-dark.css'
  import {
    answerNow,
    onAnswerDelta,
    onAnswerDone,
    onAnswerError,
    onAnswerStart,
    stopAnswer,
    type Trigger,
  } from '../ipc'
  import { renderBlock, splitBlocks } from '../markdown'

  let { onError }: { onError: (msg: string) => void } = $props()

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
  const triggerLabel: Record<Trigger, string> = {
    auto: 'Авто',
    manual: 'Вручну',
    selection: 'Виділене',
    screenshot: 'Скріншот',
  }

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
        if (e.stop_reason === 'refusal') answer.note = 'Модель відмовилась відповідати на це.'
        else if (e.stop_reason === 'max_tokens') answer.note = 'Відповідь обрізано лімітом токенів пресету.'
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
  <div class="bar">
    {#if answer}
      <span class="meta" title={answer.question ?? ''}>
        {triggerLabel[answer.trigger]} · {answer.preset}
      </span>
      <span class="state" class:live={answer.status === 'streaming'}>
        {#if answer.status === 'streaming'}генерую…{:else if answer.status === 'stopped'}зупинено{:else if answer.status === 'error'}помилка{/if}
      </span>
    {:else}
      <span class="meta">Відповідь Claude</span>
    {/if}
    <span class="spacer"></span>
    {#if answer?.status === 'streaming'}
      <button class="btn" title="Зупинити (Esc, Ctrl+Alt+Backspace)" onclick={() => run(stopAnswer)}>⏹</button>
    {/if}
    {#if answer?.text}
      <button class="btn" title="Копіювати відповідь" onclick={copy}>{copied ? '✓' : '⧉'}</button>
    {/if}
    <button class="btn primary" title="Відповісти зараз (Ctrl+Alt+Enter)" onclick={() => run(() => answerNow(null))}>
      Відповісти
    </button>
  </div>

  <div class="body" bind:this={container} onscroll={onScroll}>
    {#if !answer}
      <p class="placeholder">
        Відповідь з'явиться, коли співрозмовник поставить питання, або натисніть «Відповісти» (Ctrl+Alt+Enter).
      </p>
    {:else}
      {#if answer.question && answer.trigger !== 'manual'}
        <p class="question">«{answer.question}»</p>
      {/if}
      <div class="md">
        {#each blocks as block, i (i)}
          {@html renderBlock(block)}
        {/each}
        {#if answer.status === 'streaming'}<span class="caret"></span>{/if}
      </div>
      {#if answer.note}
        <p class="note" class:error={answer.status === 'error'}>{answer.note}</p>
      {/if}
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
  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 8px 0 12px;
    font-size: 11px;
    color: var(--muted);
  }
  .meta {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .state.live {
    color: var(--accent);
  }
  .spacer {
    flex: 1;
  }
  .btn {
    height: 22px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: transparent;
    color: var(--muted);
    font: inherit;
    cursor: pointer;
  }
  .btn:hover {
    background: var(--hover);
    color: var(--text);
  }
  .btn.primary {
    color: var(--text);
    border-color: rgba(110, 168, 254, 0.5);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 12px 12px;
    user-select: text;
  }
  .placeholder {
    margin: 4px 0 0;
    color: var(--muted);
    font-size: 13px;
  }
  .question {
    margin: 0 0 6px;
    color: var(--muted);
    font-size: 12px;
    font-style: italic;
  }
  .note {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--muted);
  }
  .note.error {
    color: var(--warn);
  }
  .caret {
    display: inline-block;
    width: 7px;
    height: 14px;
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
    font-size: 13.5px;
    line-height: 1.5;
  }
  .md :global(p) {
    margin: 0 0 8px;
  }
  .md :global(ul),
  .md :global(ol) {
    margin: 0 0 8px;
    padding-left: 20px;
  }
  .md :global(li) {
    margin: 2px 0;
  }
  .md :global(h1),
  .md :global(h2),
  .md :global(h3) {
    margin: 10px 0 6px;
    font-size: 14px;
  }
  .md :global(code) {
    padding: 1px 4px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.08);
    font-family: 'Cascadia Code', Consolas, monospace;
    font-size: 12.5px;
  }
  .md :global(pre.code) {
    position: relative;
    margin: 0 0 8px;
    padding: 8px 10px;
    border-radius: 6px;
    background: #0d1117;
    overflow-x: auto;
  }
  .md :global(pre.code code) {
    padding: 0;
    background: none;
  }
  .md :global(.code-lang) {
    position: absolute;
    top: 3px;
    right: 8px;
    font-size: 10px;
    color: var(--muted);
  }
  .md :global(.md-link) {
    color: var(--accent);
    text-decoration: underline dotted;
  }
  .md :global(table) {
    border-collapse: collapse;
    margin: 0 0 8px;
    font-size: 12.5px;
  }
  .md :global(th),
  .md :global(td) {
    padding: 3px 6px;
    border: 1px solid var(--border);
  }
  .md :global(blockquote) {
    margin: 0 0 8px;
    padding-left: 10px;
    border-left: 3px solid var(--border);
    color: var(--muted);
  }
</style>
