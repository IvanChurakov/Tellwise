<script lang="ts" module>
  /** Building blocks shared by the quick menu (⚙) and the settings window tabs. */
  export type SectionId =
    | 'budget'
    | 'window'
    | 'appearance' | 'stt' | 'devices' | 'languages' | 'answers' | 'text' | 'shots' | 'keys'
</script>

<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { t, type MsgKey } from '../i18n/index.svelte'
  import { onMount } from 'svelte'
  import {
    apiKeyStatus,
    deleteApiKey,
    downloadWhisperModel,
    getAnswerSettings,
    getScreenshotMode,
    getAudioConfig,
    listAudioDevices,
    onAudioDevices,
    listWhisperModels,
    onModelDownload,
    setAnswerSettings,
    onAnswerSettings,
    setScreenshotMode,
    setApiKey,
    setAudioConfig,
    setCaptureProtection,
    setOpacity,
    stepTextScale,
    stepAnswerScale,
    checkApiKey,
    openKeyConsole,
    type KeyCheck,
    getTheme,
    onTheme,
    setTheme,
    getLanguage,
    onLanguage,
    setLanguage,
    type LanguageInfo,
    type ThemeMode,
    type AnswerSettings,
    type CaptureMode,
    type AudioConfig,
    type AudioDevices,
    type DownloadProgress,
    type KeyStatus,
    type OverlayState,
    type SecretName,
    type SttLanguage,
    type SttProviderKind,
    type WhisperModelInfo,
  } from '../ipc'

  let {
    overlay,
    onError,
    sections,
  }: {
    overlay: OverlayState
    onError: (msg: string) => void
    sections: SectionId[]
  } = $props()

  const has = (id: SectionId) => sections.includes(id)

  const percent = $derived(Math.round(overlay.opacity * 100))

  const themes: ThemeMode[] = ['system', 'light', 'dark']
  let theme = $state<ThemeMode>('system')
  let language = $state<LanguageInfo | null>(null)
  onMount(() => {
    getTheme().then((m) => (theme = m)).catch(() => {})
    getLanguage().then((l) => (language = l)).catch(() => {})
    const un = [
      onTheme((m) => (theme = m)),
      onAnswerSettings((s) => (answer = s)),
      onLanguage(() => getLanguage().then((l) => (language = l)).catch(() => {})),
    ]
    return () => un.forEach((p) => p.then((f) => f()))
  })
  let devices = $state<AudioDevices>({ inputs: [], outputs: [] })
  let config = $state<AudioConfig | null>(null)
  let keys = $state<KeyStatus>({ anthropic: false, deepgram: false })
  let keyDraft = $state<Record<SecretName, string>>({ anthropic: '', deepgram: '' })
  let answer = $state<AnswerSettings | null>(null)
  let shotMode = $state<CaptureMode | null>(null)
  let models = $state<WhisperModelInfo[]>([])
  let progress = $state<DownloadProgress | null>(null)
  const selectedModel = $derived(models.find((m) => m.id === config?.whisper_model))

  const engines: { value: SttProviderKind; label: string; hint: MsgKey }[] = [
    { value: 'deepgram', label: 'Deepgram', hint: 'engine.deepgram_hint' },
    { value: 'whisper', label: 'Whisper', hint: 'engine.whisper_hint' },
  ]

  const formatMb = (bytes: number) => t('units.mb', { n: Math.round(bytes / 1_000_000) })

  function updateAnswer(patch: Partial<AnswerSettings>) {
    if (!answer) return
    answer = { ...answer, ...patch }
    const next = answer
    run(() => setAnswerSettings(next))
  }

  const languages: SttLanguage[] = ['auto', 'uk', 'en']

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    run(async () => {
      ;[devices, config, keys, answer, models] = await Promise.all([
        listAudioDevices(),
        getAudioConfig(),
        apiKeyStatus(),
        getAnswerSettings(),
        listWhisperModels(),
      ])
      shotMode = await getScreenshotMode()
    })
    const unlisten = [onModelDownload((p) => (progress = p)), onAudioDevices((d) => (devices = d))]
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })

  async function download(id: string) {
    progress = { id, received: 0, total: models.find((m) => m.id === id)?.size_bytes ?? 0 }
    await run(async () => {
      await downloadWhisperModel(id)
      models = await listWhisperModels()
    })
    progress = null
  }

  function updateConfig(patch: Partial<AudioConfig>) {
    if (!config) return
    config = { ...config, ...patch }
    const next = config
    run(() => setAudioConfig(next))
  }

  let checks = $state<Partial<Record<SecretName, KeyCheck | 'checking'>>>({})

  async function check(name: SecretName) {
    checks[name] = 'checking'
    try {
      checks[name] = await checkApiKey(name)
    } catch (e) {
      checks[name] = { status: 'error', message: String(e) }
    }
  }

  async function saveKey(name: SecretName) {
    const value = keyDraft[name].trim()
    if (!value) return
    await run(async () => {
      await setApiKey(name, value)
      keyDraft[name] = ''
      keys = await apiKeyStatus()
    })
    // A fresh key is checked straight away.
    if (keys[name]) check(name)
  }

  async function removeKey(name: SecretName) {
    await run(async () => {
      await deleteApiKey(name)
      keys = await apiKeyStatus()
      checks[name] = undefined
    })
  }
</script>

<div class="sections">
  {#if has('window')}
  <section>
    <h3>{t('menu.window')}</h3>
    <label class="row">
      <span class="label">{t('menu.opacity')}</span>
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
      <span>{t('menu.capture_protection')}</span>
    </label>
  </section>
  {/if}

  {#if has('appearance')}
  <section>
    <h3>{t('menu.appearance')}</h3>
    <div class="themes" role="radiogroup" aria-label={t('menu.theme')}>
      {#each themes as id (id)}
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
  </section>
  {/if}

  {#if config && has('stt')}
    <section>
      <h3>{t('menu.stt')}</h3>
      <div class="segmented" role="radiogroup" aria-label={t('menu.engine_aria')}>
        {#each engines as e (e.value)}
          <button
            role="radio"
            aria-checked={config.provider === e.value}
            class:selected={config.provider === e.value}
            onclick={() => updateConfig({ provider: e.value })}>
            <span>{e.label}</span><small>{t(e.hint)}</small>
          </button>
        {/each}
      </div>
      {#if config.provider === 'whisper'}
        <label class="field">
          <span class="label">{t('menu.whisper_model')}</span>
          <select
            value={config.whisper_model}
            onchange={(e) => updateConfig({ whisper_model: e.currentTarget.value })}>
            {#each models as m (m.id)}
              <option value={m.id}>{m.label} · {formatMb(m.size_bytes)}{m.downloaded ? ' ✓' : ''}</option>
            {/each}
          </select>
        </label>
        {#if selectedModel && !selectedModel.downloaded}
          {#if progress && progress.id === selectedModel.id}
            <div class="progress" aria-label={t('menu.download_aria')}>
              <span style:width="{progress.total ? (progress.received / progress.total) * 100 : 0}%"></span>
            </div>
            <p class="hint">{t('menu.downloading', { got: formatMb(progress.received), total: formatMb(progress.total) })}</p>
          {:else}
            <button onclick={() => download(selectedModel.id)} disabled={progress !== null}>
              {t('menu.download', { size: formatMb(selectedModel.size_bytes) })}
            </button>
            <p class="hint">{t('menu.download_hint')}</p>
          {/if}
        {:else if selectedModel}
          <p class="hint ok">{t('menu.model_ready')}</p>
        {/if}
      {/if}
    </section>
  {/if}

  {#if config && has('devices')}
    <section>
      <h3>{t('menu.audio')}</h3>
      <label class="field">
        <span class="label">{t('menu.mic')}</span>
        <select
          value={config.mic_device ?? ''}
          onchange={(e) => updateConfig({ mic_device: e.currentTarget.value || null })}>
          <option value="">{t('menu.system_default')}</option>
          {#each devices.inputs as d (d.id)}
            <option value={d.id}>{d.name}{d.is_default ? ' •' : ''}</option>
          {/each}
        </select>
      </label>
      <label class="field">
        <span class="label">{t('menu.call_audio')}</span>
        <select
          value={config.output_device ?? ''}
          onchange={(e) => updateConfig({ output_device: e.currentTarget.value || null })}>
          <option value="">{t('menu.system_default')}</option>
          {#each devices.outputs as d (d.id)}
            <option value={d.id}>{d.name}{d.is_default ? ' •' : ''}</option>
          {/each}
        </select>
      </label>
      <label class="row">
        <input type="checkbox" checked={config.drop_echo} onchange={(e) => updateConfig({ drop_echo: e.currentTarget.checked })} />
        <span>{t('menu.drop_echo')}</span>
      </label>
      <p class="hint">{t('menu.drop_echo_hint')}</p>
    </section>
  {/if}

  {#if config && has('languages')}
    <section>
      <h3>{t('menu.languages')}</h3>
      <div class="pair">
        <label class="field">
          <span class="label">{t('menu.lang_me')}</span>
          <select
            value={config.language_me}
            onchange={(e) => updateConfig({ language_me: e.currentTarget.value as SttLanguage })}>
            {#each languages as l (l)}<option value={l}>{t(`stt_lang.${l}`)}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span class="label">{t('menu.lang_them')}</span>
          <select
            value={config.language_them}
            onchange={(e) =>
              updateConfig({ language_them: e.currentTarget.value as SttLanguage })}>
            {#each languages as l (l)}<option value={l}>{t(`stt_lang.${l}`)}</option>{/each}
          </select>
        </label>
      </div>
    </section>
  {/if}

  {#if answer && has('answers')}
    <section>
      <h3>{t('menu.answers')}</h3>
      <label class="row">
        <input type="checkbox" checked={answer.auto} onchange={(e) => updateAnswer({ auto: e.currentTarget.checked })} />
        <span>{t('menu.auto_answer')}</span>
      </label>
      <div class="pair">
        <label class="field">
          <span class="label">{t('menu.react_to')}</span>
          <select
            value={answer.sensitivity}
            disabled={!answer.auto}
            onchange={(e) => updateAnswer({ sensitivity: e.currentTarget.value as AnswerSettings['sensitivity'] })}>
            <option value="questions">{t('menu.react_questions')}</option>
            <option value="any">{t('menu.react_any')}</option>
          </select>
        </label>
        <label class="field">
          <span class="label">{t('menu.manual_window')}</span>
          <input
            type="number"
            min="10"
            max="600"
            step="10"
            value={answer.manual_window_secs}
            onchange={(e) => updateAnswer({ manual_window_secs: Number(e.currentTarget.value) })} />
        </label>
      </div>
    </section>
  {/if}

  {#if has('text')}
    <section>
      <h3>{t('menu.text_size')}</h3>
      <div class="row">
        <span class="what">{t('menu.text_ui')}</span>
        <button
          class="step"
          aria-label={t('action.text_smaller')}
          title={withKey(t('action.text_smaller'), 'text_smaller')}
          disabled={overlay.text_scale <= 0.8}
          onclick={() => run(() => stepTextScale(-1))}>A−</button>
        <span class="value scale">{Math.round(overlay.text_scale * 100)}%</span>
        <button
          class="step"
          aria-label={t('action.text_bigger')}
          title={withKey(t('action.text_bigger'), 'text_bigger')}
          disabled={overlay.text_scale >= 1.6}
          onclick={() => run(() => stepTextScale(1))}>A+</button>
      </div>
      <div class="row">
        <span class="what">{t('menu.text_answer')}</span>
        <button
          class="step"
          aria-label={t('menu.answer_smaller')}
          title={t('menu.answer_smaller')}
          disabled={overlay.answer_scale <= 0.8}
          onclick={() => run(() => stepAnswerScale(-1))}>A−</button>
        <span class="value scale">{Math.round(overlay.answer_scale * 100)}%</span>
        <button
          class="step"
          aria-label={t('menu.answer_bigger')}
          title={t('menu.answer_bigger')}
          disabled={overlay.answer_scale >= 2}
          onclick={() => run(() => stepAnswerScale(1))}>A+</button>
      </div>
    </section>
  {/if}

  {#if shotMode && has('shots')}
    <section>
      <h3>{t('menu.screenshots')}</h3>
      <label class="field">
        <span class="label">{t('menu.shot_hint', { shot: hk('screenshot') || '—', region: hk('screenshot_region') || '—' })}</span>
        <select
          value={shotMode}
          onchange={(e) => {
            const mode = e.currentTarget.value as CaptureMode
            shotMode = mode
            run(() => setScreenshotMode(mode))
          }}>
          <option value="monitor">{t('shot_mode.monitor')}</option>
          <option value="window">{t('shot_mode.window')}</option>
          <option value="region">{t('shot_mode.region')}</option>
        </select>
      </label>
    </section>
  {/if}

  {#if answer && has('budget')}
    <section>
      <h3>{t('cost.budget')}</h3>
      <label class="field">
        <input
          type="number"
          min="0"
          max="1000"
          step="0.5"
          value={answer.session_budget_usd}
          onchange={(e) => updateAnswer({ session_budget_usd: Math.max(0, Number(e.currentTarget.value) || 0) })} />
      </label>
      <p class="hint">{t('cost.budget_tip')}</p>
    </section>
  {/if}

  {#if has('keys')}
  <section>
    <h3>{t('menu.keys')}</h3>
    {#each [['deepgram', 'Deepgram'], ['anthropic', 'Anthropic']] as [name, label] (name)}
      {@const key = name as SecretName}
      <div class="key">
        <span class="label">{label}</span>
        {#if keys[key]}
          <span class="ok">{t('common.saved')}</span>
          <span class="key-actions">
            <button onclick={() => check(key)} disabled={checks[key] === 'checking'}>{checks[key] === 'checking' ? t('keys.checking') : t('keys.check')}</button>
            <button class="link" onclick={() => removeKey(key)}>{t('menu.key_delete')}</button>
          </span>
        {:else}
          <input
            type="password"
            autocomplete="off"
            spellcheck="false"
            placeholder={t('menu.key_placeholder')}
            bind:value={keyDraft[key]}
            onkeydown={(e) => e.key === 'Enter' && saveKey(key)} />
          <button onclick={() => saveKey(key)} disabled={!keyDraft[key].trim()}>{t('common.save')}</button>
        {/if}
      </div>
      {@const result = checks[key]}
      <div class="key-foot">
        {#if result && result !== 'checking'}
          <span class:ok={result.status === 'ok'} class:bad={result.status !== 'ok'}>
            {result.status === 'ok' ? t('keys.ok') : result.status === 'invalid' ? t('keys.invalid') : result.status === 'missing' ? t('keys.missing') : result.message}
          </span>
        {/if}
        <span class="spacer"></span>
        <button class="link" onclick={() => run(() => openKeyConsole(key))}>{t('keys.where')}</button>
      </div>
    {/each}
    <p class="hint">{t('menu.keys_hint')}</p>
  </section>
  {/if}
</div>

<style>
  .sections {
    display: flex;
    flex-direction: column;
    gap: 14px;
    font-size: 12px;
  }
  .step {
    min-width: 36px;
    font-family: var(--font-mono);
  }
  .what {
    width: 76px;
    color: var(--muted);
    font-size: 12px;
  }
  .scale {
    width: 48px;
    text-align: center;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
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
  .row input[type='range'] {
    flex: 1;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .label {
    color: var(--muted);
  }
  .value {
    width: 36px;
    text-align: right;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  select,
  input[type='password'],
  input[type='number'] {
    width: 100%;
    min-width: 0;
    padding: 4px 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
  }
  .key-actions {
    display: flex;
    gap: 6px;
  }
  .key-foot {
    display: flex;
    gap: 8px;
    margin: -6px 0 4px 76px;
    font-size: 11.5px;
  }
  .key-foot .bad {
    color: var(--danger-text);
  }
  .spacer {
    flex: 1;
  }
  .key {
    display: grid;
    grid-template-columns: 70px 1fr auto;
    align-items: center;
    gap: 6px;
  }
  button {
    padding: 4px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .link {
    border: none;
    background: none;
    color: var(--muted);
    text-decoration: underline;
  }
  .ok {
    color: var(--them);
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 11px;
  }
  .hint.ok {
    color: var(--them);
  }
  .segmented {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }
  .segmented button {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    padding: 6px 8px;
    text-align: left;
  }
  .segmented button small {
    color: var(--muted);
    font-size: 10px;
  }
  .segmented button.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
  }
  .themes button.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }
  .progress {
    height: 4px;
    border-radius: 2px;
    background: var(--hover);
    overflow: hidden;
  }
  .progress > span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
</style>
