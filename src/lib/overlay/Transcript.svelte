<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { t } from '../i18n/index.svelte'
  import { tick } from 'svelte'
  import { answerNow, type Segment } from '../ipc'

  let {
    segments,
    listening = false,
    paused = false,
    onError,
  }: { segments: Segment[]; listening?: boolean; paused?: boolean; onError: (msg: string) => void } = $props()

  let container: HTMLElement | undefined = $state()
  /** The zone grows and shrinks with the answer: the bottom stays in view. */
  let boxHeight = $state(0)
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
    void boxHeight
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
    return ms ? new Date(ms).toLocaleTimeString('uk-UA', { hour12: false, hour: '2-digit', minute: '2-digit' }) : ''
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
<div class="transcript" class:paused bind:this={container} bind:clientHeight={boxHeight} onscroll={onScroll} onmouseup={onMouseUp} role="log">
  {#if segments.length === 0}
    <p class="placeholder">
      {listening ? t('transcript.placeholder_listening') : t('transcript.placeholder_idle', { key: hk('toggle_pause') ? ` (${hk('toggle_pause')})` : '' })}
    </p>
  {/if}
  {#each segments as s, i (s.id)}
    <!-- The speaker's bar runs down the side; their name only opens a turn; the time is on hover. -->
    <p class="line {s.speaker}" class:turn={i === 0 || segments[i - 1].speaker !== s.speaker} title={clock(s.at_ms)}
      >{#if i === 0 || segments[i - 1].speaker !== s.speaker}<span class="who">{s.speaker === 'me' ? t('transcript.me') : t('transcript.them')}</span
        >{/if}{s.final_text}{#if s.interim_text}{s.final_text ? ' ' : ''}<span class="interim"
          >{s.interim_text}</span
        >{/if}</p>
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
    position: relative;
    margin: 0 0 3px;
    padding: 0 0 0 12px;
    overflow-wrap: anywhere;
  }
  .line.turn {
    margin-top: 9px;
  }
  .line:first-child {
    margin-top: 0;
  }
  /* Solid for them, dashed for me: the two differ without colour too. */
  .line::before {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 0;
    width: 3px;
    border-radius: 2px;
    content: '';
  }
  .them::before {
    background: var(--them);
  }
  .me::before {
    background: repeating-linear-gradient(var(--me) 0 4px, transparent 4px 6px);
  }
  .who {
    margin-right: 6px;
    font-size: 11px;
    font-weight: 600;
    user-select: none;
  }
  .me .who {
    color: var(--me);
  }
  .them .who {
    color: var(--them);
  }
  /* Paused: what is there is old; it does not look live. */
  .paused .line {
    color: var(--muted);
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
