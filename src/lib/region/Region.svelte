<script lang="ts">
  import { t } from '../i18n/index.svelte'
  import { onMount } from 'svelte'
  import { finishRegion, regionBackground, type Selection } from '../ipc'

  let background = $state<string | null>(null)
  let error = $state<string | null>(null)
  let start: { x: number; y: number } | null = null
  let rect = $state<Selection | null>(null)
  let done = false

  async function finish(selection: Selection | null) {
    if (done) return
    done = true
    try {
      await finishRegion(selection)
    } catch (e) {
      error = String(e)
    }
  }

  function down(e: MouseEvent) {
    if (e.button === 2) {
      finish(null)
      return
    }
    if (e.button !== 0) return
    start = { x: e.clientX, y: e.clientY }
    rect = { x: e.clientX, y: e.clientY, w: 0, h: 0 }
  }

  function move(e: MouseEvent) {
    if (!start) return
    rect = { x: start.x, y: start.y, w: e.clientX - start.x, h: e.clientY - start.y }
  }

  function up() {
    if (!start || !rect) return
    start = null
    finish(rect)
  }

  // Normalised box for drawing (the Rust side normalises too).
  const box = $derived(
    rect
      ? {
          left: Math.min(rect.x, rect.x + rect.w),
          top: Math.min(rect.y, rect.y + rect.h),
          width: Math.abs(rect.w),
          height: Math.abs(rect.h),
        }
      : null,
  )

  onMount(() => {
    document.documentElement.classList.add('region-view')
    regionBackground()
      .then((url) => (background = url))
      .catch((e) => (error = String(e)))
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') finish(null)
    }
    window.addEventListener('keydown', onKey)
    window.focus()
    return () => window.removeEventListener('keydown', onKey)
  })
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="region"
  style:background-image={background ? `url(${background})` : 'none'}
  onmousedown={down}
  onmousemove={move}
  onmouseup={up}
  oncontextmenu={(e) => e.preventDefault()}>
  <div class="shade" class:has-box={box}></div>
  {#if box}
    <div
      class="box"
      style:left="{box.left}px"
      style:top="{box.top}px"
      style:width="{box.width}px"
      style:height="{box.height}px">
    </div>
  {/if}
  <div class="hint">
    {#if error}{error}{:else}{t('region.hint')}{/if}
  </div>
</div>

<style>
  :global(html.region-view),
  :global(html.region-view body) {
    background: #000;
    cursor: crosshair;
  }
  .region {
    position: fixed;
    inset: 0;
    background-size: 100% 100%;
    background-repeat: no-repeat;
    user-select: none;
  }
  .shade {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.35);
  }
  .shade.has-box {
    background: transparent;
  }
  .box {
    position: absolute;
    outline: 1px solid var(--accent);
    /* Darkens everything outside the selection. */
    box-shadow: 0 0 0 100vmax rgba(0, 0, 0, 0.45);
  }
  .hint {
    position: absolute;
    top: 16px;
    left: 50%;
    transform: translateX(-50%);
    padding: 6px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel);
    color: var(--text);
    font-size: 13px;
    pointer-events: none;
  }
</style>
