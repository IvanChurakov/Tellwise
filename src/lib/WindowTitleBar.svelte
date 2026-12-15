<script lang="ts">
  import { t } from './i18n/index.svelte'
  // Custom title bar for every app window: native Windows chrome is never shown. Windows are
  // off the taskbar, so "minimise" hides; reopening the window (e.g. from ⚙) shows it again.
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount } from 'svelte'
  import Icon from './Icon.svelte'

  let { title, onHide }: { title: string; /** Called when "minimise" hides the window. */ onHide?: () => void } = $props()

  const win = getCurrentWindow()
  let maximized = $state(false)

  onMount(() => {
    win.isMaximized().then((m) => (maximized = m)).catch(() => {})
    const un = win.onResized(() => {
      win.isMaximized().then((m) => (maximized = m)).catch(() => {})
    })
    return () => {
      un.then((f) => f())
    }
  })

  const act = (f: () => Promise<void>) => f().catch((e) => console.error('window action failed', e))
</script>

<header class="titlebar" data-tauri-drag-region>
  <span class="brand" data-tauri-drag-region></span>
  <span class="title" data-tauri-drag-region>{title}</span>
  <span class="drag" data-tauri-drag-region></span>
  <button class="ctl" title={t('window.minimize')} aria-label={t('window.minimize')} onclick={() => act(() => win.hide().then(() => onHide?.()))}>
    <Icon name="minus" size={14} />
  </button>
  <button
    class="ctl"
    title={maximized ? t('window.restore') : t('window.maximize')}
    aria-label={maximized ? t('window.restore') : t('window.maximize')}
    onclick={() => act(() => win.toggleMaximize())}>
    <Icon name={maximized ? 'restore' : 'maximize'} size={13} />
  </button>
  <button class="ctl close" title={t('common.close')} aria-label={t('common.close')} onclick={() => act(() => win.close())}>
    <Icon name="close" size={14} />
  </button>
</header>

<style>
  .titlebar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding-left: 14px;
    border-bottom: 1px solid var(--divider);
    flex: none;
    user-select: none;
  }
  .brand {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
  }
  .title {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted);
    white-space: nowrap;
  }
  .drag {
    flex: 1;
    align-self: stretch;
  }
  .ctl {
    display: grid;
    place-items: center;
    width: 44px;
    height: 36px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .ctl:hover {
    background: var(--hover);
    color: var(--text);
  }
  .ctl.close:hover {
    background: var(--danger);
    color: #fff;
  }
</style>
