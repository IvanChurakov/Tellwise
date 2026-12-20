<script lang="ts" module>
  import type { SecretName } from '../ipc'
  import type { CheckResult } from './preflight'

  // Key checks last as long as the window (one tiny request per key), not per card or tab.
  const checks = $state<Partial<Record<SecretName, CheckResult>>>({})
</script>

<script lang="ts">
  // "Start" tab: is everything ready, what Claude knows, and the button that begins.
  import { onMount } from 'svelte'
  import { t, type MsgKey } from '../i18n/index.svelte'
  import {
    checkApiKey,
    getAudioConfig,
    getProfile,
    getReadiness,
    getSessionState,
    getTranscript,
    listAudioDevices,
    onAudioDevices,
    onLevel,
    onReadiness,
    onSessionState,
    playTestTone,
    setActiveInterview,
    setCaptureProtection,
    getCall,
    onCallEnded,
    returnToCall,
    startInterview,
    startPreflightAudio,
    stopAudioTest,
    type AudioConfig,
    type AudioDeviceInfo,
    type AudioDevices,
    type Interview,
    type OverlayState,
    type PresetsSnapshot,
    type Profile,
    type Readiness,
    type SessionState,
    type SttLanguage,
  } from '../ipc'
  import Icon from '../Icon.svelte'
  import { answerState, audioState, canStart, engineKey, recognitionState } from './preflight'

  let {
    interview,
    overlay,
    presets,
    visible,
    activeId,
    storyCount,
    onError,
    onSection,
    onEdit,
  }: {
    /** null: start without a card. */
    interview: Interview | null
    overlay: OverlayState | null
    presets: PresetsSnapshot | null
    visible: boolean
    activeId: string | null
    storyCount: number
    onError: (msg: string) => void
    onSection: (section: 'models' | 'audio' | 'profile') => void
    onEdit?: () => void
  } = $props()

  let readiness = $state<Readiness | null>(null)
  let session = $state<SessionState | null>(null)
  let config = $state<AudioConfig | null>(null)
  let devices = $state<AudioDevices>({ inputs: [], outputs: [] })
  let profile = $state<Profile | null>(null)
  let levels = $state({ me: 0, them: 0 })
  let peak = $state({ me: 0, them: 0 })
  let audioError = $state<string | null>(null)
  let starting = $state(false)
  /** The overlay still holds a conversation: ask whether to keep it. */
  let leftover = $state(false)
  /** A call runs (paused or not): this card offers to go back to it, never a second start. */
  let inCall = $state(false)

  const SEGMENTS = 14
  const lit = (level: number) => Math.round(Math.min(1, level) * SEGMENTS)

  const engine = $derived(readiness ? engineKey(readiness.provider) : null)
  const recognition = $derived(readiness ? recognitionState(readiness, engine ? checks[engine] : undefined) : 'checking')
  const claude = $derived(readiness ? answerState(readiness, readiness.answer_key ? checks[readiness.answer_key] : undefined) : 'checking')
  const engineName = $derived(readiness?.provider === 'gemini' ? 'Gemini Transcribe' : 'Deepgram')
  const mic = $derived(audioState(peak.me, audioError))
  const call = $derived(audioState(peak.them, audioError))
  const listening = $derived(session?.listening ?? false)
  const preset = $derived(
    presets?.presets.find((p) => p.id === interview?.preset_id) ??
      presets?.presets.find((p) => p.id === presets?.active_id),
  )
  const questions = $derived(interview?.questions.split('\n').filter((q) => q.trim()).length ?? 0)
  const prepared = $derived(interview?.prep.filter((q) => q.answer.trim()).length ?? 0)
  const about = $derived(
    profile
      ? [profile.about.trim() || profile.notes.trim() ? t('preflight.about_text') : '', ...profile.files.map((f) => f.name)]
          .filter(Boolean)
          .join(', ')
      : '',
  )

  function langLabel(l: SttLanguage): string {
    if (l !== 'auto') return t(`interview.lang_${l}`)
    return t('interview.lang_auto', { langs: (config?.auto_languages ?? ['uk', 'en', 'no']).join('/') })
  }

  function deviceName(list: AudioDeviceInfo[], id: string | null) {
    const found = list.find((d) => d.id === id) ?? list.find((d) => d.is_default)
    return found?.name ?? t('preflight.default_device')
  }

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  async function check(name: SecretName) {
    if (checks[name]) return
    checks[name] = 'checking'
    try {
      checks[name] = await checkApiKey(name)
    } catch (e) {
      checks[name] = { status: 'error', message: String(e) }
    }
  }

  function accept(r: Readiness) {
    readiness = r
    const key = engineKey(r.provider)
    if (key && r[`${key}_key`]) check(key)
    if (r.answer_key) check(r.answer_key)
  }

  // Levels only: nothing is recorded or recognised. Never while a session listens (its own
  // levels arrive by the same event) or the window is hidden.
  $effect(() => {
    if (!visible || !config || session === null || listening) return
    const { mic_device, output_device } = config
    // Plugging a device in or out may change which one is heard.
    void devices
    peak = { me: 0, them: 0 }
    audioError = null
    startPreflightAudio(mic_device, output_device).catch((e) => (audioError = String(e)))
    return () => {
      stopAudioTest().catch(() => {})
    }
  })

  // The question about the old conversation belongs to the card it was asked for.
  $effect(() => {
    void interview?.id
    leftover = false
  })

  async function start() {
    if (starting) return
    await run(async () => {
      const transcript = await getTranscript()
      if (transcript.some((s) => (s.final_text + s.interim_text).trim())) leftover = true
      else await begin(false)
    })
  }

  async function begin(fresh: boolean) {
    leftover = false
    starting = true
    // On success the backend closes this window.
    await run(() => startInterview(interview?.id ?? null, fresh))
    starting = false
  }

  onMount(() => {
    run(async () => {
      let r: Readiness
      ;[r, session, config, devices, profile, inCall] = await Promise.all([
        getReadiness(),
        getSessionState(),
        getAudioConfig(),
        listAudioDevices(),
        getProfile(),
        getCall(),
      ])
      accept(r)
    })
    const unlisten = [
      onReadiness((r) => {
        // A key was added, changed or removed: check it again.
        for (const name of ['deepgram', 'anthropic', 'google'] as const) checks[name] = undefined
        accept(r)
      }),
      onSessionState((s) => (session = s)),
      onCallEnded(() => (inCall = false)),
      onAudioDevices((d) => (devices = d)),
      onLevel((speaker, level) => {
        levels[speaker] = level
        peak[speaker] = Math.max(peak[speaker], level)
      }),
    ]
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

{#snippet row(kind: 'ok' | 'wait' | 'warn' | 'block', title: string, detail: string, meter?: 'me' | 'them', action?: { label: string; run: () => void })}
  <li class={kind}>
    <span class="mark">
      {#if kind === 'ok'}<Icon name="check" size={16} />{:else if kind === 'wait'}<i class="ring"></i>{:else}<Icon name="warn" size={16} />{/if}
    </span>
    <span class="what">{title}<small>{detail}</small></span>
    {#if action}<button class="small" onclick={action.run}>{action.label}</button>{/if}
    {#if meter}
      <span class="meter {meter}" aria-hidden="true">
        {#each { length: SEGMENTS } as _, n (n)}<i class:on={n < lit(levels[meter])}></i>{/each}
      </span>
    {/if}
  </li>
{/snippet}

{#snippet fact(title: string, value: string)}
  <div><dt>{title}</dt><dd class:none={!value}>{value || t('preflight.not_added')}</dd></div>
{/snippet}

<section>
  <h2>{t('preflight.title')}</h2>
  <ul>
    {@render row(
      recognition === 'ok' ? 'ok' : recognition === 'checking' ? 'wait' : recognition === 'unchecked' ? 'warn' : 'block',
      t('preflight.recognition'),
      recognition === 'ok' && readiness?.provider === 'whisper' ? t('preflight.whisper_ok') : t(`preflight.deepgram_${recognition}` as MsgKey, { service: engineName }),
      undefined,
      recognition === 'no_key' || recognition === 'bad_key'
        ? { label: t('preflight.fix_key'), run: () => onSection('models') }
        : recognition === 'no_model'
          ? { label: t('preflight.fix_model'), run: () => onSection('audio') }
          : undefined,
    )}
    {@render row(
      mic === 'error' ? 'warn' : mic === 'heard' ? 'ok' : 'wait',
      t('preflight.mic'),
      mic === 'error' ? audioError! : mic === 'heard' ? deviceName(devices.inputs, config?.mic_device ?? null) : t('preflight.mic_silent', { device: deviceName(devices.inputs, config?.mic_device ?? null) }),
      'me',
      mic === 'error' ? { label: t('preflight.fix_audio'), run: () => onSection('audio') } : undefined,
    )}
    {@render row(
      call === 'error' ? 'warn' : call === 'heard' ? 'ok' : 'wait',
      t('preflight.call'),
      call === 'error' ? audioError! : call === 'heard' ? deviceName(devices.outputs, config?.output_device ?? null) : t('preflight.call_silent', { device: deviceName(devices.outputs, config?.output_device ?? null) }),
      'them',
      call === 'silent' && !listening ? { label: t('preflight.tone'), run: () => run(() => playTestTone(config?.output_device ?? null)) } : undefined,
    )}
    {@render row(
      claude === 'ok' ? 'ok' : claude === 'checking' ? 'wait' : 'warn',
      t('preflight.claude'),
      t(`preflight.claude_${claude}`, { service: readiness?.answer_model ?? '' }),
      undefined,
      claude === 'no_key' || claude === 'bad_key' ? { label: t('preflight.fix_key'), run: () => onSection('models') } : undefined,
    )}
    {#if overlay}
      {@render row(
        overlay.capture_protection ? 'ok' : 'warn',
        t('preflight.capture'),
        overlay.capture_protection ? t('preflight.capture_on') : t('preflight.capture_off'),
        undefined,
        overlay.capture_protection ? undefined : { label: t('preflight.capture_enable'), run: () => run(() => setCaptureProtection(true)) },
      )}
    {/if}
  </ul>
</section>

{#if inCall}
  <div class="go">
    <button class="primary" onclick={() => run(returnToCall)}><Icon name="play" size={16} />{t('home.return')}</button>
    {#if (interview?.id ?? null) !== activeId}
      <button class="small" onclick={() => run(() => setActiveInterview(interview?.id ?? null))}>{t('preflight.switch')}</button>
    {/if}
    <span class="note">{(interview?.id ?? null) !== activeId ? t('preflight.running_other') : t('preflight.running')}</span>
  </div>
{:else if leftover}
  <div class="go" role="alert">
    <span class="note full">{t('preflight.leftover')}</span>
    <button class="primary" onclick={() => begin(true)}>{t('preflight.fresh')}</button>
    <button class="small" onclick={() => begin(false)}>{t('preflight.continue')}</button>
    <button class="small quiet" onclick={() => (leftover = false)}>{t('common.cancel')}</button>
  </div>
{:else}
  <div class="go">
    <button class="primary" disabled={!canStart(recognition) || starting} onclick={start}>
      <Icon name="play" size={16} />{starting ? t('preflight.starting') : t('preflight.start')}
    </button>
    <span class="note">{canStart(recognition) ? t('preflight.start_hint') : t('preflight.start_blocked')}</span>
  </div>
{/if}

<section>
  <div class="head">
    <h2>{t('preflight.knows')}</h2>
    {#if onEdit}<button class="small quiet" onclick={onEdit}>{t('preflight.edit')}</button>{/if}
  </div>
  {#if preset && !preset.use_profile}
    <p class="note">{t('preflight.preset_blind', { preset: preset.name })}</p>
  {/if}
  <dl>
    {@render fact(t('settings.profile'), about)}
    {@render fact(t('settings.stories'), storyCount ? String(storyCount) : '')}
    {#if interview}
      {@render fact(t('interview.job'), interview.job.trim() && t('preflight.added'))}
      {@render fact(t('interview.notes'), interview.notes.trim() && t('preflight.added'))}
      {@render fact(t('interview.questions'), questions ? String(questions) : '')}
      {@render fact(t('preflight.prepared'), prepared ? String(prepared) : '')}
    {/if}
    {@render fact(t('interview.preset'), preset?.name ?? '')}
    {@render fact(t('interview.language'), langLabel(interview?.language_them ?? config?.language_them ?? 'auto'))}
  </dl>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  ul,
  dl {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  ul {
    border-top: 1px solid var(--divider);
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 46px;
    padding: 4px 0;
    border-bottom: 1px solid var(--divider);
  }
  .mark {
    display: grid;
    flex: none;
    place-items: center;
    width: 18px;
    color: var(--accent);
  }
  .ring {
    width: 9px;
    height: 9px;
    border: 1.5px solid var(--faint);
    border-radius: 50%;
  }
  .what {
    flex: 1;
    min-width: 0;
    line-height: 1.4;
  }
  small {
    display: block;
    color: var(--muted);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .warn .mark,
  .warn small {
    color: var(--warn);
  }
  .block .mark,
  .block small {
    color: var(--danger-text);
  }
  .meter {
    display: flex;
    flex: none;
    gap: 2px;
  }
  .meter i {
    width: 4px;
    height: 13px;
    background: var(--scroll);
  }
  .meter.me i.on {
    background: var(--me);
  }
  .meter.them i.on {
    background: var(--them);
  }
  .go {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 14px;
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  .note.full {
    flex-basis: 100%;
    color: var(--text);
    font-size: 13px;
  }
  .primary,
  .small {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 7px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    cursor: pointer;
  }
  .primary {
    padding: 10px 20px;
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 14px;
    font-weight: 600;
  }
  .primary:hover:not(:disabled) {
    filter: brightness(1.08);
  }
  .primary:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .small {
    padding: 5px 11px;
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
  }
  .small:hover {
    border-color: var(--accent);
  }
  .small.quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  dl div {
    display: flex;
    justify-content: space-between;
    gap: 14px;
    padding: 6px 0;
    border-bottom: 1px solid var(--divider);
    font-size: 12.5px;
  }
  dt {
    flex: none;
  }
  dd {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    text-align: right;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  dd.none {
    color: var(--faint);
  }
</style>
