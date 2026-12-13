<script lang="ts">
  import { tick } from 'svelte'
  import type { Segment } from '../ipc'

  let { segments }: { segments: Segment[] } = $props()

  let container: HTMLElement | undefined = $state()
  let pinnedToBottom = true

  function onScroll() {
    if (!container) return
    const gap = container.scrollHeight - container.scrollTop - container.clientHeight
    pinnedToBottom = gap < 24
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
</script>

<div class="transcript" bind:this={container} onscroll={onScroll}>
  {#if segments.length === 0}
    <p class="placeholder">Натисніть ▶ (Ctrl+Alt+P), щоб почати слухати.</p>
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
</div>

<style>
  .transcript {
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
</style>
