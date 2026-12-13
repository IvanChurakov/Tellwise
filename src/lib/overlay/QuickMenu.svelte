<script lang="ts">
  import { onMount } from 'svelte'
  import {
    apiKeyStatus,
    deleteApiKey,
    downloadWhisperModel,
    getAnswerSettings,
    getScreenshotMode,
    getAudioConfig,
    listAudioDevices,
    listWhisperModels,
    openSettings,
    quitApp,
    onModelDownload,
    setAnswerSettings,
    setScreenshotMode,
    setApiKey,
    setAudioConfig,
    setCaptureProtection,
    setOpacity,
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
    page = false,
  }: { overlay: OverlayState; onError: (msg: string) => void; page?: boolean } = $props()

  const percent = $derived(Math.round(overlay.opacity * 100))
  let devices = $state<AudioDevices>({ inputs: [], outputs: [] })
  let config = $state<AudioConfig | null>(null)
  let keys = $state<KeyStatus>({ anthropic: false, deepgram: false })
  let keyDraft = $state<Record<SecretName, string>>({ anthropic: '', deepgram: '' })
  let answer = $state<AnswerSettings | null>(null)
  let shotMode = $state<CaptureMode | null>(null)
  let models = $state<WhisperModelInfo[]>([])
  let progress = $state<DownloadProgress | null>(null)
  const selectedModel = $derived(models.find((m) => m.id === config?.whisper_model))

  const engines: { value: SttProviderKind; label: string; hint: string }[] = [
    { value: 'deepgram', label: 'Deepgram', hint: 'хмара, потрібен ключ' },
    { value: 'whisper', label: 'Whisper', hint: 'локально, безкоштовно' },
  ]

  const formatMb = (bytes: number) => `${Math.round(bytes / 1_000_000)} МБ`

  function updateAnswer(patch: Partial<AnswerSettings>) {
    if (!answer) return
    answer = { ...answer, ...patch }
    const next = answer
    run(() => setAnswerSettings(next))
  }

  const languages: { value: SttLanguage; label: string }[] = [
    { value: 'auto', label: 'Авто (uk/en)' },
    { value: 'uk', label: 'Українська' },
    { value: 'en', label: 'English' },
  ]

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
    const unlisten = onModelDownload((p) => (progress = p))
    return () => {
      unlisten.then((f) => f())
    }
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

  async function saveKey(name: SecretName) {
    const value = keyDraft[name].trim()
    if (!value) return
    await run(async () => {
      await setApiKey(name, value)
      keyDraft[name] = ''
      keys = await apiKeyStatus()
    })
  }

  async function removeKey(name: SecretName) {
    await run(async () => {
      await deleteApiKey(name)
      keys = await apiKeyStatus()
    })
  }
</script>

<div class="menu" class:page role="dialog" aria-label="Швидкі налаштування">
  <section>
    <h3>Вікно</h3>
    <label class="row">
      <span class="label">Прозорість</span>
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
      <span>Приховати від захоплення екрана</span>
    </label>
  </section>

  {#if config}
    <section>
      <h3>Розпізнавання мови</h3>
      <div class="segmented" role="radiogroup" aria-label="Рушій розпізнавання">
        {#each engines as e (e.value)}
          <button
            role="radio"
            aria-checked={config.provider === e.value}
            class:selected={config.provider === e.value}
            onclick={() => updateConfig({ provider: e.value })}>
            <span>{e.label}</span><small>{e.hint}</small>
          </button>
        {/each}
      </div>
      {#if config.provider === 'whisper'}
        <label class="field">
          <span class="label">Модель Whisper</span>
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
            <div class="progress" aria-label="Завантаження моделі">
              <span style:width="{progress.total ? (progress.received / progress.total) * 100 : 0}%"></span>
            </div>
            <p class="hint">Завантаження… {formatMb(progress.received)} з {formatMb(progress.total)}</p>
          {:else}
            <button onclick={() => download(selectedModel.id)} disabled={progress !== null}>
              Завантажити модель ({formatMb(selectedModel.size_bytes)})
            </button>
            <p class="hint">Модель завантажується з huggingface.co один раз і працює офлайн.</p>
          {/if}
        {:else if selectedModel}
          <p class="hint ok">Модель завантажена. Під час прослуховування Whisper займає ~2,6 ГБ пам'яті; через хвилину паузи вона звільняється.</p>
        {/if}
      {/if}
    </section>

    <section>
      <h3>Аудіо</h3>
      <label class="field">
        <span class="label">Мікрофон («Я»)</span>
        <select
          value={config.mic_device ?? ''}
          onchange={(e) => updateConfig({ mic_device: e.currentTarget.value || null })}>
          <option value="">Системний за замовчуванням</option>
          {#each devices.inputs as d (d.id)}
            <option value={d.id}>{d.name}{d.is_default ? ' •' : ''}</option>
          {/each}
        </select>
      </label>
      <label class="field">
        <span class="label">Звук дзвінка («Співрозмовник»)</span>
        <select
          value={config.output_device ?? ''}
          onchange={(e) => updateConfig({ output_device: e.currentTarget.value || null })}>
          <option value="">Системний за замовчуванням</option>
          {#each devices.outputs as d (d.id)}
            <option value={d.id}>{d.name}{d.is_default ? ' •' : ''}</option>
          {/each}
        </select>
      </label>
      <div class="pair">
        <label class="field">
          <span class="label">Мова «Я»</span>
          <select
            value={config.language_me}
            onchange={(e) => updateConfig({ language_me: e.currentTarget.value as SttLanguage })}>
            {#each languages as l (l.value)}<option value={l.value}>{l.label}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span class="label">Мова співрозмовника</span>
          <select
            value={config.language_them}
            onchange={(e) =>
              updateConfig({ language_them: e.currentTarget.value as SttLanguage })}>
            {#each languages as l (l.value)}<option value={l.value}>{l.label}</option>{/each}
          </select>
        </label>
      </div>
    </section>
  {/if}

  {#if answer}
    <section>
      <h3>Відповіді</h3>
      <label class="row">
        <input type="checkbox" checked={answer.auto} onchange={(e) => updateAnswer({ auto: e.currentTarget.checked })} />
        <span>Автоматично, коли співрозмовник закінчив</span>
      </label>
      <div class="pair">
        <label class="field">
          <span class="label">Реагувати на</span>
          <select
            value={answer.sensitivity}
            disabled={!answer.auto}
            onchange={(e) => updateAnswer({ sensitivity: e.currentTarget.value as AnswerSettings['sensitivity'] })}>
            <option value="questions">лише питання</option>
            <option value="any">будь-яку фразу</option>
          </select>
        </label>
        <label class="field">
          <span class="label">Вручну: останні, с</span>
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

  {#if shotMode}
    <section>
      <h3>Скріншоти</h3>
      <label class="field">
        <span class="label">Ctrl+Alt+S знімає (Ctrl+Alt+A — завжди область)</span>
        <select
          value={shotMode}
          onchange={(e) => {
            const mode = e.currentTarget.value as CaptureMode
            shotMode = mode
            run(() => setScreenshotMode(mode))
          }}>
          <option value="monitor">Монітор під курсором</option>
          <option value="window">Активне вікно</option>
          <option value="region">Виділену область</option>
        </select>
      </label>
    </section>
  {/if}

  <section>
    <h3>Ключі API</h3>
    {#each [['deepgram', 'Deepgram'], ['anthropic', 'Anthropic']] as [name, label] (name)}
      {@const key = name as SecretName}
      <div class="key">
        <span class="label">{label}</span>
        {#if keys[key]}
          <span class="ok">збережено ✓</span>
          <button class="link" onclick={() => removeKey(key)}>видалити</button>
        {:else}
          <input
            type="password"
            autocomplete="off"
            spellcheck="false"
            placeholder="вставте ключ"
            bind:value={keyDraft[key]}
            onkeydown={(e) => e.key === 'Enter' && saveKey(key)} />
          <button onclick={() => saveKey(key)} disabled={!keyDraft[key].trim()}>Зберегти</button>
        {/if}
      </div>
    {/each}
    <p class="hint">Ключі зберігаються в Диспетчері облікових даних Windows.</p>
  </section>

  {#if !page}
    <div class="menu-foot">
      <button onclick={() => run(openSettings)}>Усі налаштування…</button>
      <button class="link" onclick={() => run(quitApp)}>Вийти з програми</button>
    </div>
  {/if}
</div>

<style>
  .menu.page {
    position: static;
    width: auto;
    max-height: none;
    overflow: visible;
    padding: 0;
    border: none;
    background: none;
  }
  .menu-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
  .menu {
    position: absolute;
    top: 34px;
    right: 6px;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 320px;
    max-height: calc(100vh - 70px);
    overflow-y: auto;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--panel-solid);
    cursor: default;
    font-size: 12px;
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
    border-radius: 5px;
    background: var(--hover);
    color: var(--text);
    font: inherit;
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
    border-radius: 5px;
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
    background: rgba(110, 168, 254, 0.14);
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
