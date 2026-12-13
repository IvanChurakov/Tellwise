<script lang="ts">
  import { setCaptureProtection, setOpacity, hideOverlay, type OverlayState } from '../ipc'

  let { overlay, onError }: { overlay: OverlayState; onError: (msg: string) => void } = $props()
  let menuOpen = $state(false)

  const percent = $derived(Math.round(overlay.opacity * 100))

  async function run(action: () => Promise<void>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }
</script>

<header class="topbar" data-tauri-drag-region>
  <span class="title" data-tauri-drag-region>Interview Helper</span>
  <div class="actions">
    <button
      class="icon"
      title="Прозорість і захист"
      aria-expanded={menuOpen}
      onclick={() => (menuOpen = !menuOpen)}>⚙</button>
    <button class="icon" title="Сховати (Ctrl+Alt+H)" onclick={() => run(hideOverlay)}>—</button>
  </div>

  {#if menuOpen}
    <div class="menu" role="dialog" aria-label="Швидкі налаштування">
      <label class="row">
        <span>Прозорість</span>
        <input
          type="range"
          min="10"
          max="100"
          step="1"
          value={percent}
          oninput={(e) => run(() => setOpacity(Number(e.currentTarget.value) / 100))} />
        <span class="value">{percent}%</span>
      </label>
      <label class="row">
        <input
          type="checkbox"
          checked={overlay.capture_protection}
          onchange={(e) => run(() => setCaptureProtection(e.currentTarget.checked))} />
        <span>Приховати від захоплення екрана</span>
      </label>
    </div>
  {/if}
</header>

<style>
  .topbar {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 32px;
    padding: 0 6px 0 12px;
    border-bottom: 1px solid var(--border);
    cursor: grab;
    user-select: none;
  }
  .title {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--muted);
  }
  .actions {
    display: flex;
    gap: 2px;
  }
  .icon {
    width: 26px;
    height: 24px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--hover);
    color: var(--text);
  }
  .menu {
    position: absolute;
    top: 34px;
    right: 6px;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 260px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--panel-solid);
    cursor: default;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .row input[type='range'] {
    flex: 1;
  }
  .value {
    width: 36px;
    text-align: right;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
</style>
