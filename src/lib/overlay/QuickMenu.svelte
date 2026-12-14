<script lang="ts">
  // ⚙ in the overlay: only what you touch during a call. Everything else lives in the
  // settings window (same sections, see SettingsSections.svelte).
  import { t } from '../i18n/index.svelte'
  import { openSettings, type OverlayState } from '../ipc'
  import SettingsSections from '../settings/SettingsSections.svelte'

  let {
    overlay,
    onError,
    onHotkeys,
  }: { overlay: OverlayState; onError: (msg: string) => void; onHotkeys: () => void } = $props()

  function all() {
    openSettings().catch((e) => onError(String(e)))
  }
</script>

<div class="menu" role="dialog" aria-label={t('menu.aria')}>
  <SettingsSections {overlay} {onError} sections={['window', 'answers', 'text', 'devices', 'languages']} />
  <div class="menu-foot">
    <button onclick={all}>{t('menu.all_settings')}</button>
    <button class="link" onclick={onHotkeys}>{t('menu.hotkeys_sheet')}</button>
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
    align-items: center;
    justify-content: space-between;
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
  .link {
    border: none;
    background: none;
    color: var(--muted);
    text-decoration: underline;
  }
</style>
