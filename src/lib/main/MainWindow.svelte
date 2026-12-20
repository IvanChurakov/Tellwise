<script lang="ts">
  // The main window: interviews first, then what Claude knows and every setting.
  import { t } from '../i18n/index.svelte'
  import { onMount } from 'svelte'
  import {
    getAppFlags,
    getOverlayState,
    getPresets,
    onOverlayState,
    onPresets,
    onNotice,
    onWarning,
    setSaveHistory,
    setShowTray,
    setAutostart,
    deleteAllData,
    openOnboarding,
    onMainSection,
    onAskQuit,
    setRemindMins,
    type AppFlags,
    type OverlayState,
    type PresetsSnapshot,
  } from '../ipc'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import SettingsSections from '../settings/SettingsSections.svelte'
  import ProfileEditor from '../settings/ProfileEditor.svelte'
  import Interviews from './Interviews.svelte'
  import Home from './Home.svelte'
  import Stories from './Stories.svelte'
  import History from './History.svelte'
  import ModelBoard from './ModelBoard.svelte'
  import PageHead from './PageHead.svelte'
  import Transfer from './Transfer.svelte'
  import Updates from './Updates.svelte'
  import Licenses from './Licenses.svelte'
  import QuestionBank from './QuestionBank.svelte'
  import Practice from './Practice.svelte'
  import type { PracticePlan } from './PracticeSetup.svelte'
  import { getVersion } from '@tauri-apps/api/app'
  import PresetEditor from '../overlay/PresetEditor.svelte'
  import HotkeyEditor from '../settings/HotkeyEditor.svelte'
  import WindowTitleBar from '../WindowTitleBar.svelte'
  import ResizeHandles from '../overlay/ResizeHandles.svelte'
  import QuitDialog, { requestQuit, showQuit } from '../QuitDialog.svelte'
  import Toasts, { pushInfo, pushToast } from '../Toasts.svelte'
  import { hk } from '../hotkeyStore.svelte'

  const work = ['home', 'interviews', 'history', 'bank', 'profile', 'stories', 'presets'] as const
  const settings = ['general', 'models', 'audio', 'answers', 'screenshots', 'hotkeys', 'privacy', 'about'] as const
  type Tab = (typeof work)[number] | (typeof settings)[number]
  const isTab = (s: string | null): s is Tab => [...work, ...settings].includes(s as Tab)
  const params = new URLSearchParams(window.location.search)
  /** Keys moved to the models board; old links to them land there. */
  const tabFor = (s: string | null) => (s === 'keys' ? 'models' : s)
  const asked = tabFor(params.get('section'))
  let tab = $state<Tab>(isTab(asked) ? asked : 'home')
  /** About → the list of bundled components. */
  let licensesOpen = $state(false)
  let mainEl = $state<HTMLElement>()
  $effect(() => {
    if (tab !== 'about') licensesOpen = false
  })
  // The list and the page it replaces each start at the top.
  $effect(() => {
    void licensesOpen
    mainEl?.scrollTo(0, 0)
  })
  /** False while "minimise" keeps the window hidden. */
  let visible = $state(true)
  let openStory = $state<string | null>(null)
  let openSession = $state<string | null>(params.get('session'))
  /** For interviews, `session` names a card to open on its pre-call check (a reminder). */
  let openCard = $state<{ id: string; tab: 'start' | 'questions' | 'practice' } | null>(
    asked === 'interviews' && params.get('session') ? { id: params.get('session')!, tab: 'start' } : null,
  )
  /** Practice takes the whole window while it runs. */
  let practice = $state<PracticePlan | null>(null)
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
    const unlisten = [
      onOverlayState((s) => (overlay = s)),
      onPresets((p) => (presets = p)),
      onWarning(toast),
      onNotice(pushInfo),
      // Quitting from here with a conversation that would be lost asks here.
      onAskQuit(showQuit),
      onMainSection((asked, session) => {
        const s = tabFor(asked)
        if (!isTab(s)) return
        practice = null
        if (s === 'interviews' && session) openCard = { id: session, tab: 'start' }
        else openSession = session
        tab = s
      }),
      getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (focused) visible = true
      }),
    ]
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
<WindowTitleBar title={t('window.main_title')} onHide={() => (visible = false)} />
{#if practice}
  <Toasts />
  <Practice
    plan={practice}
    {visible}
    saving={flags?.save_history ?? false}
    onError={toast}
    onClose={() => {
      openCard = { id: practice!.interview.id, tab: 'practice' }
      tab = 'interviews'
      practice = null
    }} />
{:else}
<div class="settings">
  <nav>
    {#each work as id (id)}
      <button
        class:active={tab === id}
        aria-current={tab === id ? 'page' : undefined}
        onclick={() => {
          tab = id
          openStory = null
          openSession = null
          openCard = null
        }}>{t(`settings.${id}`)}</button>
    {/each}
    <div class="group">{t('settings.group')}</div>
    {#each settings as id (id)}
      <button class:active={tab === id} aria-current={tab === id ? 'page' : undefined} onclick={() => (tab = id)}>{t(`settings.${id}`)}</button>
    {/each}
    <span class="spacer"></span>
    <button class="quit" onclick={() => run(requestQuit)}>{t('menu.quit')}</button>
  </nav>

  <main bind:this={mainEl} class:roomy={tab === 'models'} class:wide={tab === 'interviews' || tab === 'stories' || tab === 'history' || tab === 'bank'}>
    <Toasts />

    {#if tab === 'home'}
      <Home
        onCard={(id) => {
          openCard = { id, tab: 'start' }
          tab = 'interviews'
        }}
        onSession={(id) => {
          openSession = id
          tab = 'history'
        }}
        onSection={(s) => (tab = s)}
        onError={toast}
        onInfo={pushInfo} />
    {:else if tab === 'interviews'}
      <Interviews {overlay} {presets} {visible} {openCard} onError={toast} onSection={(s) => (tab = s)}
        onStory={(id) => {
          openStory = id
          tab = 'stories'
        }}
        onSession={(id) => {
          openSession = id
          tab = 'history'
        }}
        onPractice={(plan) => (practice = plan)} />
    {:else if tab === 'history'}
      {#if flags}
        <History
          openId={openSession}
          saving={flags.save_history}
          onEnable={() =>
            run(async () => {
              await setSaveHistory(true)
              flags!.save_history = true
            })}
          onError={toast}
          onKeys={() => (tab = 'models')}
          onCard={(id) => {
            openCard = { id, tab: 'questions' }
            tab = 'interviews'
          }} />
      {/if}
    {:else if tab === 'bank'}
      <QuestionBank onError={toast} onPractice={(plan) => (practice = plan)} />
    {:else if tab === 'stories'}
      <Stories openId={openStory} onError={toast} onKeys={() => (tab = 'models')} />
    {:else if tab === 'general'}
      <PageHead title={t('settings.general')} lede={t('page.general')} />
      {#if overlay}
        <SettingsSections {overlay} onError={toast} sections={['appearance', 'text', 'window']} />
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
          <label class="row">
            <span>{t('settings.remind')}</span>
            <select
              value={flags.remind_mins}
              onchange={(e) => {
                const n = Number(e.currentTarget.value)
                run(async () => {
                  await setRemindMins(n)
                  flags!.remind_mins = n
                })
              }}>
              {#each [0, 5, 10, 15, 30] as n (n)}<option value={n}>{n ? t('settings.remind_mins', { n }) : t('settings.remind_never')}</option>{/each}
            </select>
          </label>
          <button class="rerun" onclick={() => run(openOnboarding)}>{t('wiz.rerun')}</button>
        </section>
      {/if}
    {:else if tab === 'models'}
      <ModelBoard onError={toast} />
    {:else if tab === 'audio' && overlay}
      <PageHead title={t('settings.audio')} lede={t('page.audio')} />
      <SettingsSections {overlay} onError={toast} sections={['stt', 'devices', 'languages']} onModels={() => (tab = 'models')} />
    {:else if tab === 'answers' && overlay}
      <PageHead title={t('settings.answers')} lede={t('page.answers')} />
      <SettingsSections {overlay} onError={toast} sections={['answers', 'reading', 'speed', 'budget']} />
    {:else if tab === 'profile'}
      <ProfileEditor onError={toast} />
    {:else if tab === 'presets'}
      {#if presets}
        <PresetEditor snapshot={presets} onClose={() => (tab = 'interviews')} onError={toast} page />
      {/if}
    {:else if tab === 'screenshots' && overlay}
      <PageHead title={t('settings.screenshots')} lede={t('page.screenshots')} />
      <SettingsSections {overlay} onError={toast} sections={['shots']} />
    {:else if tab === 'hotkeys'}
      <PageHead title={t('settings.hotkeys')} lede={t('hotkeys.hint')} />
      <HotkeyEditor onError={toast} page />
    {:else if tab === 'privacy'}
      <PageHead title={t('settings.privacy')} lede={t('page.privacy')} />
      {#if flags}
        <section>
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
            <span>{t('settings.save_history')}</span>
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
      <Transfer onError={toast} />
    {:else if tab === 'about'}
      {#if !licensesOpen}
        <PageHead title={t('settings.about')} lede={version ? `Tellwise · ${t('about.version', { version })}` : 'Tellwise'} />
        <Updates version={version || '…'} onError={toast} />
        <section class="about">
          <h3>{t('about.privacy_title')}</h3>
          <p>{t('about.privacy')}</p>
          <p>{t('about.invisible')}</p>
        </section>
      {/if}
      <Licenses version={version || '0.0.0'} bind:open={licensesOpen} />
    {/if}
  </main>
</div>
{/if}
</div>
<QuitDialog onError={toast} />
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
    grid-template-columns: 190px 1fr;
    min-height: 0;
  }
  main {
    min-width: 0;
    overflow-y: auto;
  }
  nav {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 14px 10px;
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
  nav .group {
    margin: 14px 10px 4px;
    color: var(--faint);
    font-size: 12px;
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
  /* The column (596 px of text, as before) stands in the middle of a wide window; the main
     element itself spans the area, so its scrollbar stays at the window's edge. */
  main {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 18px max(22px, calc((100% - 596px) / 2)) 28px;
  }
  main.roomy {
    padding-inline: max(22px, calc((100% - 956px) / 2));
  }
  /* The interview list and card fill the window and scroll on their own. */
  main.wide {
    max-width: none;
    gap: 0;
    padding: 0;
    overflow: hidden;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }
  h3 {
    margin: 0;
    font-size: 12px;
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
    font-size: 12px;
    word-break: break-all;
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
