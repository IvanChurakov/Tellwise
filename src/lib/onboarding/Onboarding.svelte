<script lang="ts">
  // First-run setup: language/theme → speech recognition → audio check → Claude key → done.
  // Every step saves as it goes, so closing the window midway keeps what was set.
  import { onMount } from 'svelte'
  import { t, type MsgKey } from '../i18n/index.svelte'
  import { hk, type HotkeyAction } from '../hotkeyStore.svelte'
  import {
    apiKeyStatus,
    downloadWhisperModel,
    finishOnboarding,
    getAudioConfig,
    getLanguage,
    getOverlayState,
    getReadiness,
    getTheme,
    listAudioDevices,
    onAudioDevices,
    listWhisperModels,
    onLevel,
    onModelDownload,
    onReadiness,
    playTestTone,
    setApiKey,
    setAudioConfig,
    setCaptureProtection,
    setLanguage,
    setTheme,
    startAudioTest,
    stopAudioTest,
    type AudioConfig,
    type AudioDevices,
    type DownloadProgress,
    type KeyStatus,
    type LanguageInfo,
    type Readiness,
    type SecretName,
    type SttProviderKind,
    type ThemeMode,
    type WhisperModelInfo,
  } from '../ipc'
  import WindowTitleBar from '../WindowTitleBar.svelte'
  import ResizeHandles from '../overlay/ResizeHandles.svelte'

  const STEPS = 5
  let step = $state(1)
  let error = $state<string | null>(null)

  let language = $state<LanguageInfo | null>(null)
  let theme = $state<ThemeMode>('system')
  let config = $state<AudioConfig | null>(null)
  let devices = $state<AudioDevices>({ inputs: [], outputs: [] })
  let models = $state<WhisperModelInfo[]>([])
  let progress = $state<DownloadProgress | null>(null)
  let keys = $state<KeyStatus>({ anthropic: false, deepgram: false })
  let keyDraft = $state<Record<SecretName, string>>({ anthropic: '', deepgram: '' })
  let readiness = $state<Readiness | null>(null)
  let protect = $state(true)
  let levels = $state({ me: 0, them: 0 })
  let peak = $state({ me: 0, them: 0 })

  const selectedModel = $derived(models.find((m) => m.id === config?.whisper_model))
  const formatMb = (bytes: number) => t('units.mb', { n: Math.round(bytes / 1_000_000) })
  const SEGMENTS = 24
  const lit = (level: number) => Math.round(Math.min(1, level) * SEGMENTS)

  async function run(action: () => Promise<unknown>) {
    error = null
    try {
      await action()
    } catch (e) {
      error = String(e)
    }
  }

  function updateConfig(patch: Partial<AudioConfig>) {
    if (!config) return
    config = { ...config, ...patch }
    const next = config
    run(() => setAudioConfig(next))
  }

  async function saveKey(name: SecretName) {
    const value = keyDraft[name].trim()
    if (!value) return
    await run(async () => {
      await setApiKey(name, value)
      keyDraft[name] = ''
      keys = await apiKeyStatus()
    })
  }

  async function download(id: string) {
    progress = { id, received: 0, total: models.find((m) => m.id === id)?.size_bytes ?? 0 }
    await run(async () => {
      await downloadWhisperModel(id)
      models = await listWhisperModels()
    })
    progress = null
  }

  // The audio check runs only on its step, with the devices chosen there.
  $effect(() => {
    if (step !== 3 || !config) return
    const mic = config.mic_device
    const output = config.output_device
    // Plugging a device in or out may change which one is heard.
    void devices
    peak = { me: 0, them: 0 }
    run(() => startAudioTest(mic, output))
    return () => {
      stopAudioTest().catch(() => {})
    }
  })

  async function finish() {
    await run(async () => {
      await setCaptureProtection(protect)
      await finishOnboarding()
    })
  }

  onMount(() => {
    run(async () => {
      ;[language, theme, config, devices, models, keys, readiness] = await Promise.all([
        getLanguage(),
        getTheme(),
        getAudioConfig(),
        listAudioDevices(),
        listWhisperModels(),
        apiKeyStatus(),
        getReadiness(),
      ])
      protect = (await getOverlayState()).capture_protection
    })
    const un = [
      onLevel((speaker, level) => {
        levels[speaker] = level
        peak[speaker] = Math.max(peak[speaker], level)
      }),
      onModelDownload((p) => (progress = p)),
      onAudioDevices((d) => (devices = d)),
      onReadiness((r) => (readiness = r)),
    ]
    return () => un.forEach((p) => p.then((f) => f()))
  })

  const mainKeys: HotkeyAction[] = ['toggle_visibility', 'toggle_pause', 'answer_now', 'screenshot_region', 'stop_generation']
  const engines: { value: SttProviderKind; desc: MsgKey }[] = [
    { value: 'deepgram', desc: 'wiz.deepgram_desc' },
    { value: 'whisper', desc: 'wiz.whisper_desc' },
  ]
</script>

<div class="window">
  <WindowTitleBar title={t('window.onboarding_title')} />
  <div class="wizard">
    <div class="progress-row">
      <span class="step-label">{t('wiz.step', { n: step, total: STEPS })}</span>
      <span class="dots">
        {#each { length: STEPS } as _, i (i)}<i class:done={i < step}></i>{/each}
      </span>
    </div>

    <main>
      {#if step === 1}
        <h1>{t('wiz.welcome_title')}</h1>
        <p class="lead">{t('wiz.welcome_text')}</p>
        {#if language}
          <label class="field">
            <span class="label">{t('menu.language')}</span>
            <select
              value={language.choice}
              onchange={(e) => {
                const choice = e.currentTarget.value
                run(async () => (language = await setLanguage(choice)))
              }}>
              <option value="system">{t('language.system')}</option>
              {#each language.available as l (l.code)}<option value={l.code}>{l.name}</option>{/each}
            </select>
          </label>
        {/if}
        <div class="field">
          <span class="label">{t('menu.theme')}</span>
          <div class="seg3" role="radiogroup" aria-label={t('menu.theme')}>
            {#each ['system', 'light', 'dark'] as const as id (id)}
              <button
                role="radio"
                aria-checked={theme === id}
                class:selected={theme === id}
                onclick={() => run(async () => {
                  await setTheme(id)
                  theme = id
                })}>{t(`theme.${id}`)}</button>
            {/each}
          </div>
        </div>
      {:else if step === 2}
        <h1>{t('wiz.stt_title')}</h1>
        <p class="lead">{t('wiz.stt_text')}</p>
        {#if config}
          <div class="cards" role="radiogroup" aria-label={t('menu.engine_aria')}>
            {#each engines as e (e.value)}
              <button
                role="radio"
                aria-checked={config.provider === e.value}
                class="card"
                class:selected={config.provider === e.value}
                onclick={() => updateConfig({ provider: e.value })}>
                <strong>{e.value === 'deepgram' ? 'Deepgram' : 'Whisper'}</strong>
                <span>{t(e.desc)}</span>
              </button>
            {/each}
          </div>
          {#if config.provider === 'deepgram'}
            <div class="key">
              <span class="label">{t('wiz.deepgram_key')}</span>
              {#if keys.deepgram}
                <span class="ok">{t('common.saved')}</span>
              {:else}
                <div class="key-row">
                  <input
                    type="password"
                    autocomplete="off"
                    spellcheck="false"
                    placeholder={t('menu.key_placeholder')}
                    bind:value={keyDraft.deepgram}
                    onkeydown={(e) => e.key === 'Enter' && saveKey('deepgram')} />
                  <button onclick={() => saveKey('deepgram')} disabled={!keyDraft.deepgram.trim()}>{t('common.save')}</button>
                </div>
                <p class="hint">{t('wiz.key_where', { site: 'console.deepgram.com' })}</p>
              {/if}
            </div>
          {:else}
            <label class="field">
              <span class="label">{t('menu.whisper_model')}</span>
              <select value={config.whisper_model} onchange={(e) => updateConfig({ whisper_model: e.currentTarget.value })}>
                {#each models as m (m.id)}
                  <option value={m.id}>{m.label} · {formatMb(m.size_bytes)}{m.downloaded ? ' ✓' : ''}</option>
                {/each}
              </select>
            </label>
            {#if selectedModel && !selectedModel.downloaded}
              {#if progress && progress.id === selectedModel.id}
                <div class="bar"><span style:width="{progress.total ? (progress.received / progress.total) * 100 : 0}%"></span></div>
                <p class="hint">{t('menu.downloading', { got: formatMb(progress.received), total: formatMb(progress.total) })}</p>
              {:else}
                <button class="primary-outline" onclick={() => download(selectedModel.id)} disabled={progress !== null}>
                  {t('menu.download', { size: formatMb(selectedModel.size_bytes) })}
                </button>
                <p class="hint">{t('menu.download_hint')}</p>
              {/if}
            {:else if selectedModel}
              <p class="hint ok">{t('menu.model_ready')}</p>
            {/if}
          {/if}
        {/if}
      {:else if step === 3}
        <h1>{t('wiz.audio_title')}</h1>
        <p class="lead">{t('wiz.audio_text')}</p>
        {#if config}
          <label class="field">
            <span class="label">{t('menu.mic')}</span>
            <select value={config.mic_device ?? ''} onchange={(e) => updateConfig({ mic_device: e.currentTarget.value || null })}>
              <option value="">{t('menu.system_default')}</option>
              {#each devices.inputs as d (d.id)}<option value={d.id}>{d.name}{d.is_default ? ' •' : ''}</option>{/each}
            </select>
          </label>
          <div class="meter me" aria-label={t('transcript.me')}>
            {#each { length: SEGMENTS } as _, i (i)}<i class:on={i < lit(levels.me)}></i>{/each}
          </div>
          <p class="hint" class:ok={peak.me > 0.15}>{t('wiz.say_something')}</p>

          <label class="field">
            <span class="label">{t('menu.call_audio')}</span>
            <select value={config.output_device ?? ''} onchange={(e) => updateConfig({ output_device: e.currentTarget.value || null })}>
              <option value="">{t('menu.system_default')}</option>
              {#each devices.outputs as d (d.id)}<option value={d.id}>{d.name}{d.is_default ? ' •' : ''}</option>{/each}
            </select>
          </label>
          <div class="meter them" aria-label={t('transcript.them')}>
            {#each { length: SEGMENTS } as _, i (i)}<i class:on={i < lit(levels.them)}></i>{/each}
          </div>
          <div class="tone-row">
            <button class="primary-outline" onclick={() => run(() => playTestTone(config?.output_device ?? null))}>{t('wiz.play_tone')}</button>
            <p class="hint" class:ok={peak.them > 0.15}>{t('wiz.tone_hint')}</p>
          </div>
          <p class="tip">{t('wiz.headphones')}</p>
        {/if}
      {:else if step === 4}
        <h1>{t('wiz.claude_title')}</h1>
        <p class="lead">{t('wiz.claude_text')}</p>
        <div class="key">
          <span class="label">{t('wiz.anthropic_key')}</span>
          {#if keys.anthropic}
            <span class="ok">{t('common.saved')}</span>
          {:else}
            <div class="key-row">
              <input
                type="password"
                autocomplete="off"
                spellcheck="false"
                placeholder={t('menu.key_placeholder')}
                bind:value={keyDraft.anthropic}
                onkeydown={(e) => e.key === 'Enter' && saveKey('anthropic')} />
              <button onclick={() => saveKey('anthropic')} disabled={!keyDraft.anthropic.trim()}>{t('common.save')}</button>
            </div>
            <p class="hint">{t('wiz.key_where', { site: 'console.anthropic.com' })}</p>
          {/if}
        </div>
      {:else}
        <h1>{t('wiz.done_title')}</h1>
        <ul class="checks">
          <li class:good={readiness?.listen_ready}>
            <span>{t('wiz.check_stt')}</span><span>{readiness?.listen_ready ? t('wiz.ok') : t('wiz.missing')}</span>
          </li>
          <li class:good={readiness?.anthropic_key}>
            <span>{t('wiz.check_claude')}</span><span>{readiness?.anthropic_key ? t('wiz.ok') : t('wiz.missing')}</span>
          </li>
        </ul>
        <h2>{t('wiz.hotkeys_title')}</h2>
        <dl class="keys">
          {#each mainKeys as a (a)}
            <dt>{t(`action.${a}` as MsgKey)}</dt>
            <dd>{hk(a) || t('sheet.unbound')}</dd>
          {/each}
        </dl>
        <div class="recover">
          <strong>{t('sheet.recover_title')}</strong>
          <p>{hk('toggle_visibility') ? t('sheet.recover', { key: hk('toggle_visibility') }) : t('sheet.recover_relaunch')}</p>
        </div>
        <label class="row">
          <input type="checkbox" bind:checked={protect} />
          <span>{t('wiz.protect')}</span>
        </label>
      {/if}

      {#if error}<p class="error">{error}</p>{/if}
    </main>

    <footer>
      {#if step < STEPS}<button class="link" onclick={finish}>{t('wiz.skip')}</button>{/if}
      <span class="spacer"></span>
      {#if step > 1}<button onclick={() => (step -= 1)}>{t('wiz.back')}</button>{/if}
      {#if step < STEPS}
        <button class="primary" onclick={() => (step += 1)}>{t('wiz.next')}</button>
      {:else}
        <button class="primary" onclick={finish}>{t('wiz.finish')}</button>
      {/if}
    </footer>
  </div>
</div>
<ResizeHandles />

<style>
  :global(html.onboarding-view),
  :global(html.onboarding-view body) {
    background: var(--panel);
  }
  .window {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: var(--panel);
  }
  .wizard {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .progress-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 28px 0;
  }
  .step-label {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--faint);
  }
  .dots {
    display: flex;
    gap: 4px;
  }
  .dots i {
    width: 22px;
    height: 3px;
    border-radius: 2px;
    background: var(--border);
  }
  .dots i.done {
    background: var(--accent);
  }
  main {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    overflow-y: auto;
    padding: 18px 28px;
  }
  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }
  h2 {
    margin: 6px 0 0;
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .lead {
    margin: 0 0 4px;
    color: var(--muted);
  }
  .field,
  .key {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .label {
    font-size: 12px;
    color: var(--muted);
  }
  select,
  input[type='password'] {
    width: 100%;
    padding: 6px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--text);
  }
  select option {
    background: var(--raised);
  }
  .key-row {
    display: flex;
    gap: 6px;
  }
  button {
    padding: 6px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .primary {
    border-color: transparent;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 500;
  }
  .primary-outline {
    align-self: flex-start;
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--muted);
    text-decoration: underline;
  }
  .seg3 {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
  }
  .seg3 button.selected,
  .card.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .cards {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 12px;
    text-align: left;
  }
  .card span {
    font-size: 12px;
    color: var(--muted);
  }
  .meter {
    display: flex;
    gap: 3px;
    height: 14px;
  }
  .meter i {
    flex: 1;
    border-radius: 1px;
    background: var(--faint);
    opacity: 0.25;
  }
  .meter.me i.on {
    background: var(--me);
    opacity: 1;
  }
  .meter.them i.on {
    background: var(--them);
    opacity: 1;
  }
  .tone-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--faint);
  }
  .hint.ok,
  .ok {
    color: var(--them);
  }
  .tip {
    margin: 4px 0 0;
    padding: 8px 10px;
    border-radius: var(--radius);
    background: var(--hover);
    font-size: 12px;
    color: var(--muted);
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--hover);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .checks {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .checks li {
    display: flex;
    justify-content: space-between;
    padding: 6px 10px;
    border-radius: var(--radius);
    background: var(--warn-bg);
    color: var(--warn);
  }
  .checks li.good {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .keys {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 4px 12px;
    margin: 0;
  }
  .keys dd {
    margin: 0;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--accent);
  }
  .recover {
    padding: 8px 10px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    font-size: 12px;
  }
  .recover p {
    margin: 4px 0 0;
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .error {
    margin: 0;
    color: var(--danger-text);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 28px 18px;
    border-top: 1px solid var(--divider);
  }
  .spacer {
    flex: 1;
  }
</style>
