<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { t } from '../i18n/index.svelte'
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

  function clock(ms: number) {
    return ms ? new Date(ms).toLocaleTimeString('uk-UA', { hour12: false }) : ''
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
      {listening ? t('transcript.placeholder_listening') : t('transcript.placeholder_idle', { key: hk('toggle_pause') ? ` (${hk('toggle_pause')})` : '' })}
    </p>
  {/if}
  {#each segments as s (s.id)}
    <div class="line {s.speaker}">
      <div class="meta">
        <span class="time">{clock(s.at_ms)}</span>
        <span class="who">{s.speaker === 'me' ? t('transcript.me') : t('transcript.them')}</span>
      </div>
      <p class="text"
        >{s.final_text}{#if s.interim_text}{s.final_text ? ' ' : ''}<span class="interim"
            >{s.interim_text}</span
          >{/if}</p>
    </div>
  {/each}
  {#if selection}
    <button
      class="ask"
      style:left="{Math.max(0, selection.x)}px"
      style:top="{selection.y}px"
      onmousedown={(e) => e.preventDefault()}
      onclick={answerSelection}>{t('transcript.answer_selection')}</button>
  {/if}
</div>

<style>
  .transcript {
    position: relative;
    height: 100%;
    overflow-y: auto;
    padding: 4px 14px 12px;
    user-select: text;
  }
  .line {
    display: grid;
    grid-template-columns: 92px 1fr;
    gap: 12px;
    margin-bottom: 12px;
  }
  .meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: 2px;
    user-select: none;
  }
  .time {
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 1.3;
    color: var(--faint);
  }
  .who {
    font-size: 12px;
    font-weight: 500;
    line-height: 1.3;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .me .who {
    color: var(--me);
  }
  .them .who {
    color: var(--them);
  }
  .text {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .interim {
    color: var(--faint);
  }
  .placeholder {
    margin: 0;
    color: var(--muted);
  }
  .ask {
    position: absolute;
    z-index: 5;
    padding: 3px 8px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--accent);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
</style>
