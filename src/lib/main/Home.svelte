<script lang="ts">
  // Home: where the app opens. A quick start, today's and upcoming cards, recent
  // conversations, and what to do with a call that has just ended or is about to start.
  import { onMount } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import PageHead from './PageHead.svelte'
  import {
    discardLastCall,
    dismissLastCall,
    exportCurrentSession,
    getInterviews,
    getLastCall,
    getReadiness,
    getTranscript,
    keepSession,
    listAudioDevices,
    listSessions,
    onCallEnded,
    onInterviews,
    onReadiness,
    onReminder,
    onSessions,
    openCallLink,
    startInterview,
    takeReminder,
    type CallSummary,
    type Interview,
    type Readiness,
    type ReminderDue,
    type SessionSummary,
  } from '../ipc'
  import { formatWhen, groupInterviews } from './interviews'
  import { localStamp } from './history'
  import { span, title } from './sessionText'

  let {
    onCard,
    onSession,
    onSection,
    onError,
    onInfo,
  }: {
    /** Opens a card to prepare. */
    onCard: (id: string) => void
    /** Opens a saved conversation. */
    onSession: (id: string) => void
    onSection: (section: 'models' | 'audio' | 'interviews' | 'history') => void
    onError: (msg: string) => void
    onInfo: (msg: string) => void
  } = $props()

  let readiness = $state<Readiness | null>(null)
  let devices = $state<{ mic: boolean; call: boolean } | null>(null)
  let cards = $state<Interview[]>([])
  let sessions = $state<SessionSummary[]>([])
  let last = $state<CallSummary | null>(null)
  let reminder = $state<ReminderDue | null>(null)
  let busy = $state(false)

  const now = $derived(new Date())
  const words = $derived({ yesterday: t('interview.yesterday'), today: t('interview.today'), tomorrow: t('interview.tomorrow') })
  const soon = $derived(
    groupInterviews(cards, now)
      .filter((g) => g.group === 'today' || g.group === 'upcoming')
      .flatMap((g) => g.items.map((i) => ({ card: i, today: g.group === 'today' })))
      .slice(0, 5),
  )
  const recent = $derived(sessions.slice(0, 3))
  const engine = $derived(
    readiness ? (readiness.provider === 'whisper' ? 'Whisper' : readiness.provider === 'gemini' ? 'Gemini Transcribe' : 'Deepgram') : '',
  )
  const dateLine = $derived(now.toLocaleDateString(currentLang(), { weekday: 'long', day: 'numeric', month: 'long' }))

  async function run(action: () => Promise<unknown>) {
    if (busy) return
    busy = true
    try {
      await action()
    } catch (e) {
      onError(String(e))
    } finally {
      busy = false
    }
  }

  /** Starts a call (the backend hides this window and shows the overlay). */
  const start = (id: string | null) => run(() => startInterview(id, true))

  function cardName(i: Interview): string {
    return i.kind === 'meeting' ? i.company : [i.company, t(`stage.${i.stage}`)].filter(Boolean).join(', ')
  }

  function cardLine(i: Interview): string {
    return i.kind === 'meeting' ? [t('home.meeting'), i.role].filter(Boolean).join(' · ') : i.role
  }

  async function copyTranscript() {
    const lines = (await getTranscript())
      .map((s) => ({ s, text: `${s.final_text} ${s.interim_text}`.trim() }))
      .filter((x) => x.text)
      .map(({ s, text }) => {
        const time = new Date(s.at_ms).toLocaleTimeString([], { hour12: false })
        return `[${time}] ${s.speaker === 'me' ? t('speaker.me') : t('speaker.them')}: ${text}`
      })
    await navigator.clipboard.writeText(lines.join('\n'))
    onInfo(t('after.copied'))
  }

  async function refreshSessions() {
    sessions = await listSessions()
  }

  onMount(() => {
    Promise.all([getReadiness(), getInterviews(), listSessions(), getLastCall(), takeReminder(), listAudioDevices()])
      .then(([r, i, s, l, due, d]) => {
        readiness = r
        cards = i.interviews
        sessions = s
        last = l
        reminder = due
        devices = { mic: d.inputs.length > 0, call: d.outputs.length > 0 }
      })
      .catch((e) => onError(String(e)))
    const off = [
      onReadiness((r) => (readiness = r)),
      onInterviews((i) => (cards = i.interviews)),
      onSessions(() => refreshSessions().catch(() => {})),
      onCallEnded((s) => (last = s)),
      onReminder((d) => (reminder = d)),
    ]
    return () => off.forEach((p) => p.then((f) => f()))
  })
</script>

<div class="home">
  <PageHead title={t('settings.home')} lede={dateLine} />

  {#if reminder}
    <section class="remind" role="status">
      <Icon name="cal" size={15} />
      <div class="grow">
        <b>{reminder.minutes > 0 ? t('reminder.in', { n: reminder.minutes, title: reminder.title }) : t('reminder.now', { title: reminder.title })}</b>
        <small>{reminder.time}{#if reminder.link} · {reminder.link}{/if}</small>
      </div>
      {#if reminder.link}
        <button onclick={() => run(() => openCallLink(reminder!.link!))}><Icon name="link" size={12} />{t('home.open_call')}</button>
      {/if}
      <button class="primary" disabled={busy} onclick={() => start(reminder!.id)}><Icon name="play" size={12} />{t('home.start')}</button>
      <button class="x" title={t('common.close')} aria-label={t('common.close')} onclick={() => (reminder = null)}><Icon name="close" size={12} /></button>
    </section>
  {/if}

  {#if last}
    <section class="done">
      <div class="row">
        <Icon name="check" size={14} />
        <b>{t('home.ended')}</b>
        <span class="muted">
          {[title({ card: last.card, practice: false } as SessionSummary), span(last.ended_ms - last.started_ms), t('home.lines', { n: last.lines }), last.usd > 0 ? `≈ $${last.usd.toFixed(2)}` : '']
            .filter(Boolean)
            .join(' · ')}
        </span>
        <span class="grow"></span>
        <button class="x" title={t('common.close')} aria-label={t('common.close')} onclick={() => run(async () => { await dismissLastCall(); last = null })}><Icon name="close" size={12} /></button>
      </div>
      <p class="muted">{t('home.ended_hint')}</p>
      <div class="acts">
        <button class="primary" disabled={busy} title={t('after.debrief_tip')} onclick={() => run(keepSession)}><Icon name="doc" size={13} />{t('after.debrief')}</button>
        <button disabled={busy} title={t('after.export_tip')} onclick={() => run(async () => onInfo(t('export.saved', { path: await exportCurrentSession() })))}><Icon name="down" size={13} />{t('home.export')}</button>
        <button class="quiet" disabled={busy} onclick={() => run(copyTranscript)}>{t('home.copy')}</button>
        <span class="grow"></span>
        <button class="quiet danger" disabled={busy} onclick={() => run(async () => { await discardLastCall(); last = null })}>{t('home.discard')}</button>
      </div>
    </section>
  {/if}

  {#if readiness}
    <div class="ready">
      <span class:ok={readiness.listen_ready} class:bad={!readiness.listen_ready}>
        <Icon name={readiness.listen_ready ? 'check' : 'warn'} size={12} />{t('home.ready_stt', { engine })}
      </span>
      {#if devices}
        <span class:ok={devices.mic} class:bad={!devices.mic}><Icon name={devices.mic ? 'check' : 'warn'} size={12} />{t('preflight.mic')}</span>
        <span class:ok={devices.call} class:bad={!devices.call}><Icon name={devices.call ? 'check' : 'warn'} size={12} />{t('preflight.call')}</span>
      {/if}
      <span class:ok={!!readiness.answer_model} class:bad={!readiness.answer_model}>
        <Icon name={readiness.answer_model ? 'check' : 'warn'} size={12} />{readiness.answer_model ? t('home.ready_answers', { model: readiness.answer_model }) : t('home.no_answers')}
      </span>
      <span class="grow"></span>
      <button class="link" onclick={() => onSection(readiness?.listen_ready && readiness.answer_model ? 'audio' : 'models')}>{t('home.setup')}</button>
    </div>
  {/if}

  <section class="quick">
    <div>
      <h2>{t('home.quick')}</h2>
      <p class="muted">{t('home.quick_hint')}</p>
    </div>
    <div class="go">
      <button class="primary big" disabled={busy || readiness?.listen_ready === false} onclick={() => start(null)}><Icon name="play" size={14} />{t('home.start_call')}</button>
      <kbd>Ctrl+Alt+Shift+V</kbd>
    </div>
  </section>

  <section>
    <div class="head">
      <h3>{t('home.soon')}</h3>
      <span class="grow"></span>
      <button class="link" onclick={() => onSection('interviews')}>{t('home.all_interviews')}<Icon name="chevronRight" size={11} /></button>
    </div>
    {#each soon as { card, today } (card.id)}
      <div class="item">
        {#if card.kind === 'meeting'}<span class="meet"><Icon name="users" size={13} /></span>{/if}
        <button class="what" onclick={() => onCard(card.id)}>
          <b>{cardName(card)}</b>
          {#if cardLine(card)}<small>{cardLine(card)}</small>{/if}
        </button>
        <span class="when">{formatWhen(card.at, now, currentLang(), words)}</span>
        {#if today}
          <button class:primary={card.kind !== 'meeting'} disabled={busy} onclick={() => start(card.id)}><Icon name="play" size={12} />{t('home.start')}</button>
        {:else}
          <button class="quiet" onclick={() => onCard(card.id)}>{t('home.prepare')}</button>
        {/if}
      </div>
    {:else}
      <div class="empty">
        <p class="muted">{t('home.none_soon')}</p>
        <button onclick={() => onSection('interviews')}>+ {t('interview.new')}</button>
      </div>
    {/each}
  </section>

  {#if recent.length}
    <section>
      <div class="head">
        <h3>{t('home.recent')}</h3>
        <span class="grow"></span>
        <button class="link" onclick={() => onSection('history')}>{t('home.all_sessions')}<Icon name="chevronRight" size={11} /></button>
      </div>
      {#each recent as s (s.id)}
        <button class="item conv" onclick={() => onSession(s.id)}>
          <b>{title(s)}</b>
          <span class="muted">{[formatWhen(localStamp(s.started_ms), now, currentLang(), words), span(s.ended_ms - s.started_ms)].join(' · ')}</span>
          <span class="grow"></span>
          <span class="pill">{s.conclusion ? t('home.debriefed') : t('hist.not_debriefed')}</span>
        </button>
      {/each}
    </section>
  {/if}
</div>

<style>
  .home {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .grow {
    flex: 1;
  }
  .muted {
    color: var(--muted);
  }
  h2 {
    margin: 0 0 4px;
    font-size: 17px;
  }
  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  p {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.5;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
    white-space: nowrap;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  button.quiet,
  button.link,
  button.x {
    border-color: transparent;
    background: none;
  }
  button.link {
    padding: 2px 4px;
    color: var(--accent);
  }
  button.x {
    padding: 4px;
    color: var(--faint);
  }
  button.danger {
    color: var(--danger-text);
  }
  button.big {
    padding: 9px 18px;
    font-size: 14px;
  }
  .ready {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    font-size: 12.5px;
    color: var(--muted);
  }
  .ready > span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .ready .ok :global(svg) {
    color: var(--them);
  }
  .ready .bad {
    color: var(--warn);
  }
  .quick {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 18px 20px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent-soft);
  }
  .quick > div:first-child {
    flex: 1;
  }
  .go {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  kbd {
    font: 11px var(--font-mono);
    color: var(--faint);
  }
  .head {
    display: flex;
    align-items: center;
    margin-bottom: 4px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 0;
    border: 0;
    border-bottom: 1px solid var(--divider);
    border-radius: 0;
    background: none;
    text-align: left;
  }
  .item .what {
    flex: 1;
    min-width: 0;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    padding: 0;
    border: 0;
    background: none;
  }
  .item .what small,
  .remind small {
    color: var(--muted);
    font-size: 12px;
  }
  .meet {
    display: flex;
    color: var(--them);
  }
  .when {
    font: 12px var(--font-mono);
    color: var(--muted);
  }
  .conv:hover b {
    color: var(--accent);
  }
  .pill {
    padding: 2px 8px;
    border-radius: 99px;
    background: var(--hover);
    color: var(--muted);
    font-size: 11.5px;
  }
  .empty {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
  }
  .done {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
  }
  .done .row {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }
  .done .row > :global(svg) {
    color: var(--them);
  }
  .done .row .muted {
    font-size: 12.5px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .remind {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--warn);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--warn) 12%, transparent);
  }
  .remind > :global(svg) {
    color: var(--warn);
  }
  .remind b {
    display: block;
  }
</style>
