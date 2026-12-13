<script lang="ts">
  let {
    micLevel = 0,
    systemLevel = 0,
    preset = '—',
    model = '—',
    status = 'пауза',
    clickThrough = false,
  }: {
    micLevel?: number
    systemLevel?: number
    preset?: string
    model?: string
    status?: string
    clickThrough?: boolean
  } = $props()
</script>

<footer class="status">
  <span class="meter" title="Мікрофон («Я»)">
    🎙<span class="bar"><span style:width="{Math.round(micLevel * 100)}%"></span></span>
  </span>
  <span class="meter" title="Системний звук («Співрозмовник»)">
    🔊<span class="bar"><span style:width="{Math.round(systemLevel * 100)}%"></span></span>
  </span>
  <span class="sep"></span>
  <span class="item" title="Активний пресет">{preset}</span>
  <span class="item muted" title="Модель">{model}</span>
  <span class="spacer"></span>
  {#if clickThrough}
    <span class="badge" title="Клацання проходять крізь вікно. Вимкнути: Ctrl+Alt+T">click-through</span>
  {/if}
  <span class="item muted">{status}</span>
</footer>

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 24px;
    padding: 0 10px;
    border-top: 1px solid var(--border);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
  }
  .meter {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .bar {
    display: inline-block;
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: var(--hover);
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 60ms linear;
  }
  .sep {
    width: 1px;
    height: 12px;
    background: var(--border);
  }
  .spacer {
    flex: 1;
  }
  .item {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .muted {
    color: var(--muted);
  }
  .badge {
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--warn-bg);
    color: var(--warn);
  }
</style>
