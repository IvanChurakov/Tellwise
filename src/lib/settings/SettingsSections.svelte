<script lang="ts" module>
  /** Building blocks shared by the quick menu (⚙) and the settings window tabs. */
  export type SectionId =
    | 'budget'
    | 'window'
    | 'appearance' | 'stt' | 'devices' | 'languages' | 'answers' | 'reading' | 'speed' | 'text' | 'shots'
</script>

<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { currentLang, t, type MsgKey } from '../i18n/index.svelte'
  import { onMount } from 'svelte'
  import {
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
    setAudioConfig,
    setCaptureProtection,
    setOpacity,
    stepTextScale,
    stepAnswerScale,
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
    type OverlayState,
    STT_LANGUAGES,
    type SttLanguage,
    type SttProviderKind,
    type WhisperModelInfo,
  } from '../ipc'

  let {
    overlay,
    onError,
    sections,
    onModels,
  }: {
    overlay: OverlayState
    onError: (msg: string) => void
    sections: SectionId[]
    /** Opens "Models & voice". */
    onModels?: () => void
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
  let answer = $state<AnswerSettings | null>(null)
  let shotMode = $state<CaptureMode | null>(null)
  let models = $state<WhisperModelInfo[]>([])
  let progress = $state<DownloadProgress | null>(null)
  const selectedModel = $derived(models.find((m) => m.id === config?.whisper_model))

  const formatMb = (bytes: number) => t('units.mb', { n: Math.round(bytes / 1_000_000) })

  function updateAnswer(patch: Partial<AnswerSettings>) {
    if (!answer) return
    answer = { ...answer, ...patch }
    const next = answer
    run(() => setAnswerSettings(next))
  }

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    run(async () => {
      ;[devices, config, answer, models] = await Promise.all([
        listAudioDevices(),
        getAudioConfig(),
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

  const SPOKEN = STT_LANGUAGES.filter((l) => l !== 'auto')
  /** "Auto (uk/en/it)": the codes it picks among. */
  function langName(l: SttLanguage): string {
    if (l !== 'auto' || !config) return t(`stt_lang.${l}`)
    return t('stt_lang.auto', { langs: SPOKEN.filter((x) => config!.auto_languages.includes(x)).join('/') })
  }

  function updateConfig(patch: Partial<AudioConfig>) {
    if (!config) return
    config = { ...config, ...patch }
    const next = config
    run(() => setAudioConfig(next))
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
      <p class="hint">
        {t('menu.engine_moved')}
        {#if onModels}<button class="link" onclick={onModels}>{t('menu.engine_open')}</button>{/if}
      </p>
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
            {#each STT_LANGUAGES as l (l)}<option value={l}>{langName(l)}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span class="label">{t('menu.lang_them')}</span>
          <select
            value={config.language_them}
            onchange={(e) =>
              updateConfig({ language_them: e.currentTarget.value as SttLanguage })}>
            {#each STT_LANGUAGES as l (l)}<option value={l}>{langName(l)}</option>{/each}
          </select>
        </label>
      </div>
      <div class="lab">{t('menu.auto_from')}</div>
      <div class="chips" role="group" aria-label={t('menu.auto_from')}>
        {#each SPOKEN as l (l)}
          {@const on = config.auto_languages.includes(l)}
          <button
            class="chip"
            class:on
            aria-pressed={on}
            disabled={on && config.auto_languages.length === 1}
            onclick={() => updateConfig({ auto_languages: on ? config!.auto_languages.filter((x) => x !== l) : [...config!.auto_languages, l] })}>{t(`stt_lang.${l}`)}</button>
        {/each}
      </div>
      <p class="hint">{t('menu.auto_hint')}</p>
    </section>
  {/if}

  {#if answer && has('answers')}
    <section>
      <h3>{t('menu.answers')}</h3>
      <label class="row">
        <input type="checkbox" checked={answer.auto} onchange={(e) => updateAnswer({ auto: e.currentTarget.checked })} />
        <span>{t('menu.auto_answer')}</span>
      </label>
      <label class="row" title={t('menu.hold_tip')}>
        <input type="checkbox" checked={answer.hold_reading} disabled={!answer.auto} onchange={(e) => updateAnswer({ hold_reading: e.currentTarget.checked })} />
        <span>{t('menu.hold_reading')}</span>
      </label>
      <label class="row">
        <input type="checkbox" checked={answer.key_banner} onchange={(e) => updateAnswer({ key_banner: e.currentTarget.checked })} />
        <span>{t('menu.key_banner')}</span>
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

  {#if answer && has('reading')}
    <section>
      <h3>{t('reading.title')}</h3>
      <label class="row top">
        <input type="checkbox" checked={answer.follow_voice} onchange={(e) => updateAnswer({ follow_voice: e.currentTarget.checked })} />
        <span>{t('reading.follow')}<small class="sub">{t('reading.follow_hint')}</small></span>
      </label>
      <label class="row top">
        <input type="checkbox" checked={answer.theses} onchange={(e) => updateAnswer({ theses: e.currentTarget.checked })} />
        <span>{t('reading.theses')}<small class="sub">{t('reading.theses_hint')}</small></span>
      </label>
      <label class="row top">
        <input type="checkbox" checked={answer.pace_hint} onchange={(e) => updateAnswer({ pace_hint: e.currentTarget.checked })} />
        <span>{t('reading.pace')}<small class="sub">{t('reading.pace_hint')}</small></span>
      </label>
      <label class="row indent">
        <span class="label">{t('reading.pace_after')}</span>
        <select
          class="narrow"
          value={answer.pace_after_secs}
          disabled={!answer.pace_hint}
          onchange={(e) => updateAnswer({ pace_after_secs: Number(e.currentTarget.value) })}>
          {#each [60, 90, 120, 180, 240, 300] as secs (secs)}
            <option value={secs}>{t('reading.minutes', { n: new Intl.NumberFormat(currentLang()).format(secs / 60) })}</option>
          {/each}
        </select>
        <span class="label">{t('reading.pace_after_tail')}</span>
      </label>
      <p class="row indent">
        <span class="label">{t('reading.camera')}</span>
        <kbd>{hk('camera_line') || t('reading.camera_none')}</kbd>
        <span class="label">— {t('reading.camera_hint')}</span>
      </p>
    </section>
  {/if}

  {#if answer && has('speed')}
    <section>
      <h3>{t('speed.title')}</h3>
      <label class="row top">
        <input type="checkbox" checked={answer.opener} onchange={(e) => updateAnswer({ opener: e.currentTarget.checked })} />
        <span>{t('speed.opener')}<small class="sub">{t('speed.opener_hint')}</small></span>
      </label>
      <label class="row top">
        <input type="checkbox" checked={answer.ahead} onchange={(e) => updateAnswer({ ahead: e.currentTarget.checked })} />
        <span>{t('speed.ahead')}<small class="sub">{t('speed.ahead_hint')}</small></span>
      </label>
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
          aria-label={t('cost.budget')}
          value={answer.session_budget_usd}
          onchange={(e) => updateAnswer({ session_budget_usd: Math.max(0, Number(e.currentTarget.value) || 0) })} />
      </label>
      <p class="hint">{t('cost.budget_tip')}</p>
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
    font-size: 12px;
  }
  .hint.ok {
    color: var(--them);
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
  .lab {
    margin-top: 4px;
    color: var(--muted);
    font-size: 12px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    padding: 3px 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }
  .chip:disabled {
    cursor: default;
  }
  .row.top {
    align-items: flex-start;
  }
  .row.top input {
    margin-top: 2px;
  }
  .sub {
    display: block;
    margin-top: 2px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.4;
  }
  .row.indent {
    flex-wrap: wrap;
    margin: 0;
    padding-left: 22px;
  }
  select.narrow {
    width: auto;
  }
  kbd {
    padding: 2px 7px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    font: 12px var(--font-mono);
  }
</style>
