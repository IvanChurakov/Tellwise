<script lang="ts">
  // ⚙ in the overlay: only what you touch during a call. Everything else lives in the
  // main window (same sections, see SettingsSections.svelte).
  import { t } from '../i18n/index.svelte'
  import { hk } from '../hotkeyStore.svelte'
  import { openMain, type OverlayState } from '../ipc'
  import SettingsSections from '../settings/SettingsSections.svelte'

  let {
    overlay,
    onError,
    onHotkeys,
    onClear,
  }: { overlay: OverlayState; onError: (msg: string) => void; onHotkeys: () => void; onClear: () => void } = $props()

  function all() {
    openMain('general').catch((e) => onError(String(e)))
  }
</script>

<div class="menu" role="dialog" aria-label={t('menu.aria')}>
  <SettingsSections {overlay} {onError} sections={['window', 'answers', 'text', 'devices', 'languages']} />
  <div class="menu-foot">
    <!-- Off the top bar so a slip near "Finish" cannot wipe the call; it can still be undone. -->
    <button class="clear" onclick={onClear}>
      <span>{t('topbar.clear')}</span>{#if hk('clear_session')}<kbd>{hk('clear_session')}</kbd>{/if}
    </button>
    <div class="row">
      <button onclick={all}>{t('menu.all_settings')}</button>
      <button class="link" onclick={onHotkeys}>{t('menu.hotkeys_sheet')}</button>
    </div>
  </div>
</div>

<style>
  .menu {
    position: absolute;
    top: 46px;
    right: 6px;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 320px;
    max-height: calc(100vh - 80px);
    overflow-y: auto;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
    cursor: default;
  }
  .menu-foot {
    position: sticky;
    bottom: -12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0 -12px -12px;
    padding: 10px 12px;
    border-top: 1px solid var(--border);
    background: var(--raised);
    font-size: 12px;
  }
  button {
    padding: 4px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    cursor: pointer;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .clear {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    border-color: transparent;
    background: none;
    color: var(--danger-text);
    text-align: left;
  }
  .clear:hover {
    background: color-mix(in srgb, var(--danger) 14%, transparent);
  }
  .clear span {
    flex: none;
    white-space: nowrap;
  }
  .clear kbd {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--faint);
    font-family: var(--font-mono);
    font-size: 11px;
  }
  .link {
    border: none;
    background: none;
    color: var(--muted);
    text-decoration: underline;
  }
</style>
