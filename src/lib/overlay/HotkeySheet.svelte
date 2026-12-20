<script lang="ts">
  // Every global hotkey with its current combo, plus how to bring back a hidden overlay
  // (the app is invisible on the taskbar, Alt+Tab and tray, so this matters).
  import { t, type MsgKey } from '../i18n/index.svelte'
  import { hk, type HotkeyAction } from '../hotkeyStore.svelte'
  import { openMain } from '../ipc'
  import Icon from '../Icon.svelte'

  let { onClose, onError }: { onClose: () => void; onError: (msg: string) => void } = $props()

  const actions: HotkeyAction[] = [
    'toggle_visibility',
    'open_main',
    'toggle_pause',
    'finish_call',
    'answer_now',
    'stop_generation',
    'prev_answer',
    'next_answer',
    'scroll_down',
    'scroll_up',
    'camera_line',
    'toggle_sheet',
    'screenshot',
    'screenshot_region',
    'next_preset',
    'prev_preset',
    'clear_session',
    'toggle_click_through',
    'opacity_up',
    'opacity_down',
    'text_bigger',
    'text_smaller',
    'move_left',
    'move_right',
    'move_up',
    'move_down',
    'snap_corner',
  ]

  function edit() {
    openMain('hotkeys').catch((e) => onError(String(e)))
    onClose()
  }
</script>

<div class="sheet" role="dialog" aria-label={t('sheet.title')}>
  <div class="head">
    <h3>{t('sheet.title')}</h3>
    <button class="icon" title={t('common.close')} aria-label={t('common.close')} onclick={onClose}>
      <Icon name="close" size={14} />
    </button>
  </div>
  <dl>
    {#each actions as a (a)}
      <dt>{t(`action.${a}` as MsgKey)}</dt>
      <dd class:unbound={!hk(a)}>{hk(a) || t('sheet.unbound')}</dd>
    {/each}
  </dl>
  <div class="recover">
    <strong>{t('sheet.recover_title')}</strong>
    <p>
      {hk('toggle_visibility')
        ? t('sheet.recover', { key: hk('toggle_visibility') })
        : t('sheet.recover_relaunch')}
    </p>
  </div>
  <button class="link" onclick={edit}>{t('sheet.edit')}</button>
</div>

<style>
  .sheet {
    position: absolute;
    top: 46px;
    right: 6px;
    left: 6px;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-height: calc(100vh - 80px);
    overflow-y: auto;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
    cursor: default;
    font-size: 12px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  dl {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 5px 12px;
    margin: 0;
  }
  dt {
    color: var(--text);
  }
  dd {
    margin: 0;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--accent);
    text-align: right;
  }
  dd.unbound {
    color: var(--faint);
  }
  .recover {
    padding: 8px 10px;
    border-radius: var(--radius);
    background: var(--accent-soft);
  }
  .recover p {
    margin: 4px 0 0;
    color: var(--muted);
  }
  .icon {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--hover);
    color: var(--text);
  }
  .link {
    align-self: flex-start;
    padding: 0;
    border: none;
    background: none;
    color: var(--muted);
    text-decoration: underline;
    cursor: pointer;
  }
</style>
