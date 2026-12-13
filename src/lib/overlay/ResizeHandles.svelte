<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'

  type Dir = Parameters<ReturnType<typeof getCurrentWindow>['startResizeDragging']>[0]

  const handles: { dir: Dir; cls: string }[] = [
    { dir: 'North', cls: 'n' },
    { dir: 'South', cls: 's' },
    { dir: 'East', cls: 'e' },
    { dir: 'West', cls: 'w' },
    { dir: 'NorthEast', cls: 'ne' },
    { dir: 'NorthWest', cls: 'nw' },
    { dir: 'SouthEast', cls: 'se' },
    { dir: 'SouthWest', cls: 'sw' },
  ]

  function start(e: MouseEvent, dir: Dir) {
    if (e.button !== 0) return
    e.preventDefault()
    getCurrentWindow()
      .startResizeDragging(dir)
      .catch((err) => console.error('resize failed', err))
  }
</script>

{#each handles as h (h.cls)}
  <div class="handle {h.cls}" role="presentation" onmousedown={(e) => start(e, h.dir)}></div>
{/each}

<style>
  .handle {
    position: fixed;
    z-index: 100;
  }
  .n,
  .s {
    left: 8px;
    right: 8px;
    height: 5px;
    cursor: ns-resize;
  }
  .n {
    top: 0;
  }
  .s {
    bottom: 0;
  }
  .e,
  .w {
    top: 8px;
    bottom: 8px;
    width: 5px;
    cursor: ew-resize;
  }
  .e {
    right: 0;
  }
  .w {
    left: 0;
  }
  .ne,
  .nw,
  .se,
  .sw {
    width: 10px;
    height: 10px;
  }
  .ne {
    top: 0;
    right: 0;
    cursor: nesw-resize;
  }
  .sw {
    bottom: 0;
    left: 0;
    cursor: nesw-resize;
  }
  .nw {
    top: 0;
    left: 0;
    cursor: nwse-resize;
  }
  .se {
    bottom: 0;
    right: 0;
    cursor: nwse-resize;
  }
</style>
