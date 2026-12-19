<script lang="ts" module>
  import type { Interview, PracticeItem } from '../ipc'

  export interface PracticePlan {
    interview: Interview
    items: PracticeItem[]
    voice: boolean
    hasKey: boolean
  }

  const VOICE_KEY = 'practice.voice'
  // Writing the questions outlives the tab: coming back must not offer a second run.
  const preparing = $state<Record<string, boolean>>({})
</script>

<script lang="ts">
  // "Practice" tab of a card: which questions to answer, and the button that begins.
  import { onMount } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import { getReadiness, onReadiness, onSessions, practiceQuestions, practiceSources, type PracticeSources, type Readiness } from '../ipc'
  import Icon from '../Icon.svelte'
  import { COUNTS, languageOf, localVoice, toItem, USD_PER_ANSWER, VOICE_LANGUAGES, weakItems } from './practice'

  let {
    interview,
    onError,
    onSection,
    onPractice,
  }: {
    interview: Interview
    onError: (msg: string) => void
    onSection: (section: 'models' | 'audio') => void
    onPractice: (plan: PracticePlan) => void
  } = $props()

  type Kind = 'weak' | 'all' | 'pick'
  let chosen = $state<Kind | null>(null)
  let count = $state<number>(COUNTS[0])
  let picked = $state<string[]>([])
  let sources = $state<PracticeSources | null>(null)
  let readiness = $state<Readiness | null>(null)
  let voices = $state<SpeechSynthesisVoice[]>([])
  let voice = $state(localStorage.getItem(VOICE_KEY) !== 'off')
  let mounted = true

  const hasKey = $derived(readiness?.prep_ready ?? false)
  const busy = $derived(preparing[interview.id] ?? false)
  const listed = $derived(interview.prep.filter((q) => q.question.trim()))
  const weak = $derived(sources ? weakItems(sources, count) : [])
  const can = $derived({ weak: weak.length > 0, all: hasKey, pick: listed.length > 0 })
  /** The user's choice, or the first one that has something to ask. */
  const kind = $derived<Kind | null>(chosen && can[chosen] ? chosen : can.weak ? 'weak' : can.all ? 'all' : can.pick ? 'pick' : null)
  const picks = $derived(listed.filter((q) => picked.includes(q.id)))
  const total = $derived(kind === 'weak' ? weak.length : kind === 'pick' ? picks.length : kind ? count : 0)
  const details = $derived<Record<Kind, string>>({
    weak: !sources
      ? ''
      : sources.weak.length && sources.undrafted.length
        ? t('practice.weak_both', { weak: sources.weak.length, undrafted: sources.undrafted.length })
        : sources.weak.length
          ? t('practice.weak_debrief', { weak: sources.weak.length })
          : sources.undrafted.length
            ? t('practice.weak_undrafted', { undrafted: sources.undrafted.length })
            : t('practice.weak_none'),
    all: hasKey ? t('practice.all_text') : t('practice.all_no_key'),
    pick: listed.length ? t('practice.pick_text') : t('practice.pick_none'),
  })
  /** Says which questions will stay silent: the ones whose language has no voice here. */
  const voiceNote = $derived.by(() => {
    const silent = VOICE_LANGUAGES.filter((l) => !localVoice(voices, l))
    if (silent.length === VOICE_LANGUAGES.length) return t('practice.voice_none')
    const needs = new Set(listed.map((q) => languageOf(q.question)))
    if (interview.language_them !== 'auto') needs.add(interview.language_them)
    const missing = silent.find((l) => needs.has(l))
    return [t('practice.voice_note'), missing ? t(`practice.voice_no_${missing}`) : ''].filter(Boolean).join(' ')
  })

  async function refresh() {
    try {
      sources = await practiceSources(interview.id)
    } catch (e) {
      onError(String(e))
    }
  }

  async function start() {
    const card = $state.snapshot(interview)
    const begin = (items: PracticeItem[]) => onPractice({ interview: card, items, voice, hasKey })
    if (kind === 'weak') return begin($state.snapshot(weak))
    if (kind === 'pick') return begin($state.snapshot(picks).map(toItem))
    preparing[card.id] = true
    try {
      const items = await practiceQuestions(card.id, count, [])
      // Left the tab meanwhile: do not turn the microphone on behind their back.
      if (mounted) begin(items)
    } catch (e) {
      onError(String(e))
    }
    preparing[card.id] = false
  }

  onMount(() => {
    refresh()
    getReadiness()
      .then((r) => (readiness = r))
      .catch((e) => onError(String(e)))
    const speech = window.speechSynthesis as SpeechSynthesis | undefined
    const load = () => (voices = speech?.getVoices() ?? [])
    load()
    speech?.addEventListener('voiceschanged', load)
    const unlisten = [onReadiness((r) => (readiness = r)), onSessions(refresh)]
    return () => {
      mounted = false
      speech?.removeEventListener('voiceschanged', load)
      unlisten.forEach((p) => p.then((f) => f()))
    }
  })
</script>

{#if sources && readiness}
  <fieldset>
    <legend>{t('practice.what')}</legend>
    {#each ['weak', 'all', 'pick'] as const as id (id)}
      <label class="opt" class:on={kind === id} class:off={!can[id]}>
        <input type="radio" name="practice-kind" checked={kind === id} disabled={!can[id]} onchange={() => (chosen = id)} />
        <span><b>{t(`practice.${id}`)}</b><small>{details[id]}</small></span>
      </label>
    {/each}
  </fieldset>

  {#if kind === 'pick'}
    <div class="picks">
      {#each listed as q (q.id)}
        <label><input type="checkbox" value={q.id} bind:group={picked} /><span>{q.question}</span></label>
      {/each}
    </div>
  {/if}

  <div class="line">
    {#if kind === 'weak' || kind === 'all'}
      <label>{t('practice.count')}
        <select bind:value={count}>{#each COUNTS as n (n)}<option value={n}>{n}</option>{/each}</select>
      </label>
    {/if}
    <label>
      <input type="checkbox" bind:checked={voice} onchange={() => localStorage.setItem(VOICE_KEY, voice ? 'on' : 'off')} />
      {t('practice.voice')}
    </label>
  </div>

  <div class="start">
    {#if readiness.listen_ready}
      <button class="primary" disabled={!total || busy} onclick={start}><Icon name="mic" size={16} />{busy ? t('practice.preparing') : t('practice.start')}</button>
      <span class="note">
        {#if !hasKey}
          {t('practice.hint_no_key')} <button class="link" onclick={() => onSection('models')}>{t('preflight.fix_key')}</button>
        {:else if total}
          {t('practice.hint', { n: total, usd: (total * USD_PER_ANSWER).toFixed(2) })}
        {/if}
      </span>
    {:else}
      <button class="btn" onclick={() => onSection('audio')}>{t('settings.audio')}</button>
      <span class="note">{t('preflight.start_blocked')}</span>
    {/if}
  </div>
  {#if voice}<p class="note">{voiceNote}</p>{/if}
{/if}

<style>
  fieldset {
    margin: 0;
    padding: 0;
    border: none;
  }
  legend {
    margin-bottom: 8px;
    padding: 0;
    font-weight: 600;
  }
  .opt {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 0;
    border-top: 1px solid var(--divider);
    cursor: pointer;
  }
  .opt:last-child {
    border-bottom: 1px solid var(--divider);
  }
  .opt input {
    margin-top: 4px;
  }
  .opt b {
    font-weight: 500;
  }
  .opt.on b {
    font-weight: 600;
  }
  .opt.off {
    color: var(--muted);
    cursor: default;
  }
  small {
    display: block;
    color: var(--muted);
    font-size: 12.5px;
  }
  input {
    accent-color: var(--accent);
  }
  .picks {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .picks label {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    cursor: pointer;
  }
  .picks input {
    margin-top: 4px;
  }
  .picks span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 24px;
  }
  .line label {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  select {
    padding: 5px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel-solid);
    color: var(--text);
  }
  .start {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font-size: inherit;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .btn,
  .primary {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 7px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    cursor: pointer;
  }
  .btn {
    padding: 5px 11px;
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
  }
  .btn:hover {
    border-color: var(--accent);
  }
  .primary {
    padding: 11px 22px;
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
    opacity: 0.5;
    cursor: default;
  }
</style>
