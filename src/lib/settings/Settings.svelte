<script lang="ts">
  import { t } from '../i18n/index.svelte'
  import { onMount } from 'svelte'
  import {
    getAppFlags,
    getOverlayState,
    getPresets,
    onOverlayState,
    onPresets,
    onWarning,
    quitApp,
    setSaveHistory,
    setShowTray,
    setAutostart,
    deleteAllData,
    openOnboarding,
    type AppFlags,
    type OverlayState,
    type PresetsSnapshot,
  } from '../ipc'
  import SettingsSections from './SettingsSections.svelte'
  import ProfileEditor from './ProfileEditor.svelte'
  import { getVersion } from '@tauri-apps/api/app'
  import PresetEditor from '../overlay/PresetEditor.svelte'
  import HotkeyEditor from './HotkeyEditor.svelte'
  import WindowTitleBar from '../WindowTitleBar.svelte'
  import ResizeHandles from '../overlay/ResizeHandles.svelte'
  import Toasts, { pushInfo, pushToast } from '../Toasts.svelte'
  import { hk } from '../hotkeyStore.svelte'

  type Tab = 'general' | 'audio' | 'answers' | 'profile' | 'presets' | 'screenshots' | 'hotkeys' | 'keys' | 'about'
  const tabs: Tab[] = ['general', 'audio', 'answers', 'profile', 'presets', 'screenshots', 'hotkeys', 'keys', 'about']
  let tab = $state<Tab>('general')
  let version = $state('')
  let overlay = $state<OverlayState | null>(null)
  let presets = $state<PresetsSnapshot | null>(null)
  let flags = $state<AppFlags | null>(null)
  let confirmDelete = $state(false)
  $effect(() => {
    void tab
    confirmDelete = false
  })
  const toast = (text: string, action?: string) => pushToast(text, action)

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      toast(String(e))
    }
  }

  onMount(() => {
    document.documentElement.classList.add('settings-view')
    const unlisten = [onOverlayState((s) => (overlay = s)), onPresets((p) => (presets = p)), onWarning(toast)]
    getVersion()
      .then((v) => (version = v))
      .catch(() => {})
    Promise.all([getOverlayState(), getPresets(), getAppFlags()])
      .then(([o, p, f]) => {
        overlay = o
        presets = p
        flags = f
      })
      .catch((e) => toast(String(e)))
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

<div class="window">
<WindowTitleBar title={t('window.settings_title')} />
<div class="settings">
  <nav>
    {#each tabs as id (id)}
      <button class:active={tab === id} onclick={() => (tab = id)}>{t(`settings.${id}`)}</button>
    {/each}
    <span class="spacer"></span>
    <button class="quit" onclick={() => run(quitApp)}>{t('menu.quit')}</button>
  </nav>

  <main>
    <Toasts />

    {#if tab === 'general'}
      {#if overlay}
        <SettingsSections {overlay} onError={toast} sections={['appearance', 'window']} />
      {/if}
      {#if flags}
        <section>
          <h3>{t('settings.app')}</h3>
          <label class="row">
            <input
              type="checkbox"
              checked={flags.show_tray}
              onchange={(e) => {
                const on = e.currentTarget.checked
                run(async () => {
                  await setShowTray(on)
                  flags!.show_tray = on
                })
              }} />
            <span>{t('settings.tray')}</span>
          </label>
          <label class="row">
            <input
              type="checkbox"
              checked={flags.autostart}
              onchange={(e) => {
                const on = e.currentTarget.checked
                run(async () => {
                  await setAutostart(on)
                  flags!.autostart = on
                })
              }} />
            <span>{t('settings.autostart')}</span>
          </label>
          {#if flags.autostart}<p class="hint">{t('settings.autostart_hint', { key: hk('toggle_visibility') || '—' })}</p>{/if}
          <button class="rerun" onclick={() => run(openOnboarding)}>{t('wiz.rerun')}</button>
        </section>
      {/if}
    {:else if tab === 'audio' && overlay}
      <SettingsSections {overlay} onError={toast} sections={['stt', 'devices', 'languages']} />
    {:else if tab === 'answers' && overlay}
      <SettingsSections {overlay} onError={toast} sections={['answers', 'budget', 'text']} />
    {:else if tab === 'profile'}
      <ProfileEditor onError={toast} />
    {:else if tab === 'presets'}
      {#if presets}
        <PresetEditor snapshot={presets} onClose={() => (tab = 'general')} onError={toast} page />
      {/if}
    {:else if tab === 'screenshots' && overlay}
      <SettingsSections {overlay} onError={toast} sections={['shots']} />
    {:else if tab === 'hotkeys'}
      <HotkeyEditor onError={toast} />
    {:else if tab === 'keys' && overlay}
      <SettingsSections {overlay} onError={toast} sections={['keys']} />
      {#if flags}
        <section>
          <h3>{t('privacy.title')}</h3>
          <label class="row">
            <input
              type="checkbox"
              checked={flags.save_history}
              onchange={(e) => {
                const on = e.currentTarget.checked
                run(async () => {
                  await setSaveHistory(on)
                  flags!.save_history = on
                })
              }} />
            <span>{t('settings.history')}</span>
          </label>
          {#if flags.save_history}<p class="hint">{t('settings.history_dir', { dir: flags.history_dir })}</p>{/if}
          <p class="hint">{t('privacy.capture_hint')}</p>
          {#if confirmDelete}
            <p class="warn-text">{t('privacy.delete_confirm')}</p>
            <div class="row">
              <button
                class="rerun danger"
                onclick={() =>
                  run(async () => {
                    confirmDelete = false
                    await deleteAllData()
                    pushInfo(t('privacy.deleted'))
                  })}>{t('privacy.delete_now')}</button>
              <button class="rerun" onclick={() => (confirmDelete = false)}>{t('common.cancel')}</button>
            </div>
          {:else}
            <button class="rerun" onclick={() => (confirmDelete = true)}>{t('privacy.delete')}</button>
          {/if}
        </section>
      {/if}
    {:else if tab === 'about'}
      <section class="about">
        <h2>Interview Helper</h2>
        {#if version}<p class="hint">{t('about.version', { version })}</p>{/if}
        <h3>{t('about.privacy_title')}</h3>
        <p>{t('about.privacy')}</p>
        <p>{t('about.invisible')}</p>
      </section>
    {/if}
  </main>
</div>
</div>
<ResizeHandles />

<style>
  :global(html.settings-view),
  :global(html.settings-view body) {
    background: var(--panel);
    overflow: hidden;
  }
  .window {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }
  .settings {
    display: grid;
    flex: 1;
    grid-template-columns: 180px 1fr;
    min-height: 0;
  }
  main {
    overflow-y: auto;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 16px 10px;
    border-right: 1px solid var(--divider);
  }
  nav button {
    padding: 7px 10px;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  nav button:hover {
    background: var(--hover);
  }
  nav button.active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }
  nav .quit {
    color: var(--danger-text);
  }
  nav .quit:hover {
    background: var(--danger);
    color: #fff;
  }
  .spacer {
    flex: 1;
  }
  main {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 640px;
    padding: 18px 22px 28px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }
  h3 {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 11px;
    word-break: break-all;
  }
  .about h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }
  .about p {
    margin: 0;
    color: var(--muted);
    line-height: 1.6;
  }
  .warn-text {
    margin: 0;
    color: var(--danger-text);
    font-size: 12px;
  }
  .rerun.danger {
    border-color: var(--danger);
    background: var(--danger);
    color: #fff;
  }
  .rerun {
    align-self: flex-start;
    margin-top: 4px;
    padding: 5px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12px;
    cursor: pointer;
  }
</style>
