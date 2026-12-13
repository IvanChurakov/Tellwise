<script lang="ts">
  import { tick } from 'svelte'
  import { answerNow, type Segment } from '../ipc'

  let {
    segments,
    listening = false,
    onError,
  }: { segments: Segment[]; listening?: boolean; onError: (msg: string) => void } = $props()

  let container: HTMLElement | undefined = $state()
  let pinnedToBottom = true
  let selection = $state<{ text: string; x: number; y: number } | null>(null)

  function onScroll() {
    if (!container) return
    const gap = container.scrollHeight - container.scrollTop - container.clientHeight
    pinnedToBottom = gap < 24
    selection = null
  }

  // Follow new text only while the user is already at the bottom.
  $effect(() => {
    void segments.length
    void segments.at(-1)?.interim_text
    void segments.at(-1)?.final_text
    if (pinnedToBottom && container) {
      tick().then(() => container && (container.scrollTop = container.scrollHeight))
    }
  })

  /** Text selected inside the transcript, if any (used by the Ctrl+Alt+Enter hotkey too). */
  export function selectedText(): string | null {
    const sel = window.getSelection()
    if (!sel || sel.isCollapsed || !container || !sel.anchorNode || !container.contains(sel.anchorNode)) {
      return null
    }
    return sel.toString().trim() || null
  }

  function onMouseUp() {
    const text = selectedText()
    if (!text || !container) {
      selection = null
      return
    }
    const rect = window.getSelection()!.getRangeAt(0).getBoundingClientRect()
    const box = container.getBoundingClientRect()
    selection = {
      text,
      x: Math.min(rect.left - box.left, box.width - 170),
      y: rect.bottom - box.top + container.scrollTop + 4,
    }
  }

  async function answerSelection() {
    const text = selection?.text
    selection = null
    window.getSelection()?.removeAllRanges()
    if (!text) return
    try {
      await answerNow(text)
    } catch (e) {
      onError(String(e))
    }
  }
</script>

<!-- Mouse selection is a pointer convenience; keyboard users answer a selection with Ctrl+Alt+Enter. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="transcript" bind:this={container} onscroll={onScroll} onmouseup={onMouseUp} role="log">
  {#if segments.length === 0}
    <p class="placeholder">
      {listening ? 'Слухаю… Текст з’явиться, щойно хтось заговорить.' : 'Натисніть ▶ (Ctrl+Alt+P), щоб почати слухати.'}
    </p>
  {/if}
  {#each segments as s (s.id)}
    <p class="line {s.speaker}">
      <span class="who">{s.speaker === 'me' ? 'Я' : 'Співрозмовник'}</span>
      <span class="text"
        >{s.final_text}{#if s.interim_text}{s.final_text ? ' ' : ''}<span class="interim"
            >{s.interim_text}</span
          >{/if}</span>
    </p>
  {/each}
  {#if selection}
    <button
      class="ask"
      style:left="{Math.max(0, selection.x)}px"
      style:top="{selection.y}px"
      onmousedown={(e) => e.preventDefault()}
      onclick={answerSelection}>Відповісти на виділене</button>
  {/if}
</div>

<style>
  .transcript {
    position: relative;
    height: 100%;
    overflow-y: auto;
    padding: 8px 12px;
    font-size: 13px;
    user-select: text;
  }
  .line {
    margin: 0 0 6px;
  }
  .who {
    margin-right: 6px;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    user-select: none;
  }
  .me .who {
    color: var(--me);
  }
  .them .who {
    color: var(--them);
  }
  .interim {
    color: var(--muted);
    font-style: italic;
  }
  .placeholder {
    margin: 0;
    color: var(--muted);
  }
  .ask {
    position: absolute;
    z-index: 5;
    padding: 3px 8px;
    border: 1px solid rgba(110, 168, 254, 0.6);
    border-radius: 5px;
    background: var(--panel-solid);
    color: var(--text);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
  }
</style>
