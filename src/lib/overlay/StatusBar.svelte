<script lang="ts">
  import { setActivePreset, type ChannelStatus, type PresetsSnapshot, type SessionState } from '../ipc'

  let {
    micLevel = 0,
    systemLevel = 0,
    session,
    presets,
    clickThrough = false,
    onEditPresets,
    onError,
  }: {
    micLevel?: number
    systemLevel?: number
    session: SessionState
    presets: PresetsSnapshot | null
    clickThrough?: boolean
    onEditPresets: () => void
    onError: (msg: string) => void
  } = $props()

  const active = $derived(presets?.presets.find((p) => p.id === presets?.active_id))
  const modelLabel = $derived(
    presets?.models.find((m) => m.id === active?.model)?.label.replace(/ \(.*\)$/, '') ?? '—',
  )

  async function choose(id: string) {
    try {
      await setActivePreset(id)
    } catch (e) {
      onError(String(e))
    }
  }

  const channelText: Record<ChannelStatus, string> = {
    off: 'вимкнено',
    connecting: 'підключення…',
    live: 'слухаю',
    reconnecting: 'перепідключення…',
    error: 'помилка',
  }

  const status = $derived.by(() => {
    if (!session.listening) return 'пауза'
    if (session.me === session.them) return channelText[session.me]
    return `я: ${channelText[session.me]} · співр.: ${channelText[session.them]}`
  })
  const problem = $derived(
    session.listening && [session.me, session.them].some((s) => s === 'error' || s === 'reconnecting'),
  )
</script>

<footer class="status">
  <span class="meter" title="Мікрофон («Я»): {channelText[session.me]}">
    🎙<span class="bar me"><span style:width="{Math.round(micLevel * 100)}%"></span></span>
  </span>
  <span class="meter" title="Звук дзвінка («Співрозмовник»): {channelText[session.them]}">
    🔊<span class="bar them"><span style:width="{Math.round(systemLevel * 100)}%"></span></span>
  </span>
  <span class="sep"></span>
  {#if presets}
    <select
      class="preset"
      title="Пресет (Ctrl+Alt+] / Ctrl+Alt+[)"
      value={presets.active_id}
      onchange={(e) => choose(e.currentTarget.value)}>
      {#each presets.presets as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
    </select>
    <button class="edit" title="Редагувати пресети" onclick={onEditPresets}>✎</button>
  {/if}
  <span class="item muted" title="Модель">{modelLabel}</span>
  <span class="spacer"></span>
  {#if clickThrough}
    <span class="badge" title="Клацання проходять крізь вікно. Вимкнути: Ctrl+Alt+T">click-through</span>
  {/if}
  <span class="item" class:muted={!problem} class:warn={problem}>{status}</span>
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
    transition: width 80ms linear;
  }
  .bar.me > span {
    background: var(--me);
  }
  .bar.them > span {
    background: var(--them);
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
  .preset {
    max-width: 140px;
    padding: 0 2px;
    border: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
  }
  .preset option {
    background: var(--panel-solid);
  }
  .edit {
    padding: 0 2px;
    border: none;
    background: none;
    color: var(--muted);
    font: inherit;
    cursor: pointer;
  }
  .edit:hover {
    color: var(--text);
  }
  .warn {
    color: var(--warn);
  }
  .badge {
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--warn-bg);
    color: var(--warn);
  }
</style>
